#!/usr/bin/env python3
"""Split a single-file CUE + lossless image album into ingestible MP3 tracks.

This is an operator pre-processing tool. It is not part of Melodee ingestion:
the API deliberately does not split single-file CUE sheets. The tool plans and
verifies every segment before it removes the CUE, CUE-specific rip logs or the
source image. Dry-run is the default.

Only the Python standard library and ``ffmpeg``/``ffprobe`` are used.
"""

from __future__ import annotations

import argparse
import dataclasses
import html
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unicodedata
from fractions import Fraction
from pathlib import Path

MAX_SIDECAR_BYTES = 256 * 1024
MAX_LINE_CHARS = 4_096
MAX_CUE_TRACKS = 1_000
MAX_SOURCE_FILES = 2_000
MAX_SOURCE_DEPTH = 3
TARGET_BITRATE_BPS = 320_000
TARGET_SAMPLE_RATE_HZ = 48_000
DURATION_TOLERANCE_SECONDS = 1.0
MAX_ART_BYTES = 32 * 1024 * 1024
MAX_ID3_BYTES = 64 * 1024 * 1024
MAX_FILENAME_BYTES = 240
STAGING_PREFIX = ".melodee-cue-split-"
STOP_DIRECTORY_NAMES = frozenset({"complete", "incoming", "inbound", "media"})

AUDIO_EXTENSIONS = frozenset(
    {
        "aac",
        "aif",
        "aifc",
        "aiff",
        "alac",
        "ape",
        "dff",
        "dsf",
        "flac",
        "m4a",
        "mka",
        "mp3",
        "oga",
        "ogg",
        "opus",
        "wav",
        "wma",
        "wv",
    }
)
IMAGE_EXTENSIONS = frozenset({"jpg", "jpeg", "png", "webp", "gif"})
LOSSLESS_CODECS = frozenset(
    {
        "flac",
        "alac",
        "ape",
        "wavpack",
        "tta",
        "tak",
        "mlp",
        "truehd",
    }
)


class SplitFailure(Exception):
    """A candidate directory cannot be split without changing it."""


class UnsupportedDirectory(Exception):
    """The directory is outside the tool's target shape and is left alone."""


class PartialDeletionFailure(SplitFailure):
    """Deletion began, so the files already unlinked cannot be restored."""

    def __init__(self, message: str, deleted: list[str]) -> None:
        super().__init__(message)
        self.deleted = deleted


@dataclasses.dataclass(frozen=True)
class Tools:
    ffmpeg: str
    ffprobe: str


@dataclasses.dataclass(frozen=True)
class CueTrack:
    number: int
    title: str | None
    performer: str | None
    file_name: str
    index00: Fraction | None
    index01: Fraction


@dataclasses.dataclass(frozen=True)
class CueSheet:
    title: str | None
    performer: str | None
    year: int | None
    genre: str | None
    disc: str | None
    tracks: tuple[CueTrack, ...]


@dataclasses.dataclass(frozen=True)
class NfoInfo:
    title: str | None
    artist: str | None
    year: int | None


@dataclasses.dataclass
class _TrackBuilder:
    number: int
    file_name: str | None
    title: str | None = None
    performer: str | None = None
    index00: Fraction | None = None
    index01: Fraction | None = None


@dataclasses.dataclass(frozen=True)
class TrackPlan:
    number: int
    title: str
    performer: str
    album_performer: str
    album_title: str
    start: Fraction
    duration: Fraction
    output_name: str
    expected_tags: dict[str, str]
    apic_expected: bool
    tag_bytes: bytes


@dataclasses.dataclass(frozen=True)
class DeletionTarget:
    path: Path
    identity: tuple[int, int, int, int]


@dataclasses.dataclass
class SplitPlan:
    directory: Path
    cue_path: Path
    image_path: Path
    tracks: list[TrackPlan]
    year: int
    year_source: str
    disc: str | None
    genre: str | None
    deletion_targets: list[DeletionTarget]
    output_names: list[str]


@dataclasses.dataclass
class Outcome:
    status: str
    path: Path
    tracks: int = 0
    year: int | None = None
    year_source: str = "none"
    deleted: list[str] = dataclasses.field(default_factory=list)
    messages: list[str] = dataclasses.field(default_factory=list)


def _one_line(value: object) -> str:
    return str(value).replace("\r", "\\r").replace("\n", "\\n")


def _regular(path: Path) -> bool:
    try:
        return stat.S_ISREG(os.lstat(path).st_mode)
    except OSError:
        return False


def _identity(path: Path) -> tuple[int, int, int, int]:
    info = os.lstat(path)
    return (info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns)


def _read_bounded(path: Path, limit: int, label: str) -> bytes:
    try:
        with path.open("rb") as handle:
            data = handle.read(limit + 1)
    except OSError as exc:
        raise SplitFailure(f"cannot read {label} {path.name}: {exc}") from exc
    if len(data) > limit:
        raise SplitFailure(f"{label} {path.name} is larger than {limit} bytes")
    return data


def _parse_quoted(value: str, line_number: int, label: str) -> tuple[str, str]:
    text = value.lstrip()
    if not text.startswith('"'):
        raise SplitFailure(f"{label} line {line_number}: expected a quoted value")
    result: list[str] = []
    index = 1
    while index < len(text):
        character = text[index]
        if character == "\\" and index + 1 < len(text) and text[index + 1] in {'"', "\\"}:
            result.append(text[index + 1])
            index += 2
            continue
        if character == '"':
            if index + 1 < len(text) and text[index + 1] == '"':
                result.append('"')
                index += 2
                continue
            return "".join(result), text[index + 1 :].strip()
        result.append(character)
        index += 1
    raise SplitFailure(f"{label} line {line_number}: unterminated quoted value")


def _metadata_value(argument: str, line_number: int, label: str) -> str:
    if argument.lstrip().startswith('"'):
        value, tail = _parse_quoted(argument, line_number, label)
        if tail:
            raise SplitFailure(f"{label} line {line_number}: unexpected text after quoted value")
        return value
    return argument.strip()


def _parse_year(value: str) -> int | None:
    head = value.strip().replace("-", " ").replace("/", " ").replace("T", " ").split(" ", 1)[0]
    if len(head) != 4 or not head.isascii() or not head.isdigit():
        return None
    year = int(head)
    return year if 1877 <= year <= 2200 else None


def _parse_year_from_name(name: str) -> int | None:
    chars = list(name)
    best: tuple[int, int] | None = None
    index = 0
    while index < len(chars):
        if not chars[index].isascii() or not chars[index].isdigit():
            index += 1
            continue
        start = index
        while index < len(chars) and chars[index].isascii() and chars[index].isdigit():
            index += 1
        if index - start != 4:
            continue
        digits = "".join(chars[start:index])
        year = int(digits)
        previous = chars[start - 1] if start > 0 else None
        previous2 = chars[start - 2] if start > 1 else None
        following = chars[index] if index < len(chars) else None
        following2 = chars[index + 1] if index + 1 < len(chars) else None

        def date_like(separator: str | None, digit: str | None) -> bool:
            return (
                separator in {"-", ".", "/"}
                and digit is not None
                and digit.isascii()
                and digit.isdigit()
            )

        if date_like(following, following2) or date_like(previous, previous2):
            continue
        wrapped = (previous, following) in {("[", "]"), ("(", ")")}
        closed_after = following in {"]", ")"}
        separated = previous in {"-", "\u2013", "\u2014", "_"}
        whole_name = previous is None and following is None
        trailing = previous is not None and previous.isspace() and following is None
        if wrapped:
            score, allowed = 3, 1877 <= year <= 2200
        elif closed_after or separated or whole_name:
            score, allowed = 2, 1877 <= year <= 2200
        elif trailing:
            score, allowed = 1, 1900 <= year <= 2030
        else:
            continue
        if not allowed:
            continue
        if best is None or score > best[0]:
            best = (score, year)
    return best[1] if best else None


def _ancestor_directory_year(root: Path) -> int | None:
    current = root.parent
    for _ in range(2):
        if current == current.parent:
            return None
        name = current.name.strip()
        if name.casefold() in STOP_DIRECTORY_NAMES:
            return None
        year = _parse_year_from_name(name)
        if year is not None:
            return year
        current = current.parent
    return None


def _parse_index(value: str, label: str) -> Fraction:
    match = re.fullmatch(r"(\d{1,5}):([0-5]\d):([0-7]\d)", value)
    if not match:
        raise SplitFailure(f"{label}: invalid CUE index {value!r}")
    minutes, seconds, frames = (int(part) for part in match.groups())
    return Fraction(minutes * 60 + seconds, 1) + Fraction(frames, 75)


def _finish_track(current: _TrackBuilder, label: str) -> CueTrack:
    if current.file_name is None:
        raise SplitFailure(f"{label}: TRACK {current.number:02d} has no FILE sheet")
    if current.index01 is None:
        raise SplitFailure(f"{label}: TRACK {current.number:02d} has no INDEX 01")
    if current.index00 is not None and current.index00 >= current.index01:
        raise SplitFailure(f"{label}: TRACK {current.number:02d} INDEX 00 is not before INDEX 01")
    return CueTrack(
        number=current.number,
        title=current.title,
        performer=current.performer,
        file_name=current.file_name,
        index00=current.index00,
        index01=current.index01,
    )


def parse_cue(data: str) -> CueSheet:
    """Parse the bounded CUE subset this tool can split without guessing."""
    title: str | None = None
    performer: str | None = None
    year: int | None = None
    genre: str | None = None
    disc: str | None = None
    current_file: str | None = None
    current: _TrackBuilder | None = None
    tracks: list[CueTrack] = []

    for line_number, raw in enumerate(data.splitlines(), start=1):
        if len(raw) > MAX_LINE_CHARS:
            raise SplitFailure(f"cue line {line_number}: line too long")
        line = raw.strip().lstrip("\ufeff")
        if not line:
            continue
        parts = line.split(None, 1)
        command = parts[0].upper()
        argument = parts[1] if len(parts) > 1 else ""

        if command == "REM":
            metadata = argument.split(None, 1)
            if not metadata:
                continue
            key = metadata[0].upper()
            value = metadata[1] if len(metadata) > 1 else ""
            if key == "DATE":
                if year is None:
                    year = _parse_year(_metadata_value(value, line_number, "cue"))
            elif key == "GENRE":
                if genre is None:
                    genre = _metadata_value(value, line_number, "cue") or None
            elif key == "DISCNUMBER":
                if disc is None:
                    disc = _metadata_value(value, line_number, "cue") or None
            continue

        if command == "FILE":
            file_value, tail = _parse_quoted(argument, line_number, "cue")
            if tail and tail.upper() != "WAVE":
                raise SplitFailure(f"cue line {line_number}: unsupported FILE role {tail!r}")
            if not file_value:
                raise SplitFailure(f"cue line {line_number}: empty FILE name")
            current_file = file_value
            continue

        if command == "TRACK":
            if current is not None:
                tracks.append(_finish_track(current, "cue"))
                if len(tracks) > MAX_CUE_TRACKS:
                    raise SplitFailure(f"cue has more than {MAX_CUE_TRACKS} tracks")
                current = None
            track_parts = argument.split()
            if len(track_parts) < 2:
                raise SplitFailure(f"cue line {line_number}: malformed TRACK")
            try:
                number = int(track_parts[0])
            except ValueError as exc:
                raise SplitFailure(f"cue line {line_number}: invalid TRACK number") from exc
            if not 1 <= number <= 5_000:
                raise SplitFailure(f"cue line {line_number}: TRACK number out of range")
            if track_parts[1].upper() != "AUDIO":
                raise SplitFailure(f"cue line {line_number}: unsupported TRACK type")
            current = _TrackBuilder(number=number, file_name=current_file)
            continue

        if command in {"PREGAP", "POSTGAP"}:
            raise SplitFailure(f"cue line {line_number}: {command} is not supported")

        if command in {"TITLE", "PERFORMER"}:
            value, tail = _parse_quoted(argument, line_number, "cue")
            if tail:
                raise SplitFailure(f"cue line {line_number}: unexpected text after quoted value")
            if current is None:
                if command == "TITLE":
                    title = value
                else:
                    performer = value
            elif command == "TITLE":
                current.title = value
            else:
                current.performer = value
            continue

        if command == "INDEX":
            if current is None:
                raise SplitFailure(f"cue line {line_number}: INDEX before TRACK")
            index_parts = argument.split()
            if len(index_parts) != 2:
                raise SplitFailure(f"cue line {line_number}: malformed INDEX")
            try:
                index_number = int(index_parts[0])
            except ValueError as exc:
                raise SplitFailure(f"cue line {line_number}: invalid INDEX number") from exc
            if index_number not in {0, 1}:
                continue
            parsed = _parse_index(index_parts[1], f"cue line {line_number}")
            if index_number == 0:
                if current.index00 is not None:
                    raise SplitFailure(f"cue line {line_number}: duplicate INDEX 00")
                current.index00 = parsed
            else:
                if current.index01 is not None:
                    raise SplitFailure(f"cue line {line_number}: duplicate INDEX 01")
                current.index01 = parsed
            continue

    if current is not None:
        tracks.append(_finish_track(current, "cue"))
    if len(tracks) > MAX_CUE_TRACKS:
        raise SplitFailure(f"cue has more than {MAX_CUE_TRACKS} tracks")
    if not tracks:
        raise SplitFailure("cue has no TRACK entries")

    seen_numbers: set[int] = set()
    previous_start: Fraction | None = None
    for track in tracks:
        if track.number in seen_numbers:
            raise SplitFailure(f"cue has duplicate TRACK number {track.number}")
        seen_numbers.add(track.number)
        if previous_start is not None and track.index01 <= previous_start:
            raise SplitFailure("cue INDEX 01 values are not strictly increasing")
        previous_start = track.index01

    return CueSheet(
        title=title,
        performer=performer,
        year=year,
        genre=genre,
        disc=disc,
        tracks=tuple(tracks),
    )


def _simple_tag(line: str, tag: str) -> str | None:
    lower = line.lower()
    open_tag = f"<{tag}>"
    close_tag = f"</{tag}>"
    start = lower.find(open_tag)
    if start < 0:
        return None
    end = lower.find(close_tag, start + len(open_tag))
    if end < 0:
        return None
    body = line[start + len(open_tag) : end]
    if "<" in body:
        return None
    return html.unescape(body.strip())


def parse_nfo(data: str) -> NfoInfo:
    lower = data.lower()
    if "<!doctype" in lower or "<!entity" in lower:
        raise SplitFailure("NFO contains a DTD or entity declaration")
    title: str | None = None
    artist: str | None = None
    year: int | None = None
    for line_number, raw in enumerate(data.splitlines(), start=1):
        if len(raw) > MAX_LINE_CHARS:
            raise SplitFailure(f"NFO line {line_number}: line too long")
        for tag in ("title", "artist", "album", "year"):
            value = _simple_tag(raw, tag)
            if value is None:
                continue
            if tag in {"title", "album"}:
                if title is None:
                    title = value
            elif tag == "artist":
                if artist is None:
                    artist = value
            elif year is None:
                year = _parse_year(value)
    return NfoInfo(title=title, artist=artist, year=year)


def _parse_disc(value: str) -> str:
    match = re.fullmatch(r"(\d{1,4})(?:/(\d{1,4}))?", value.strip())
    if not match:
        raise SplitFailure(f"invalid disc number {value!r}")
    current = int(match.group(1))
    total = int(match.group(2)) if match.group(2) else None
    if not 1 <= current <= 5_000 or (total is not None and not 1 <= total <= 5_000):
        raise SplitFailure(f"disc number out of range: {value!r}")
    return f"{current}/{total}" if total is not None else str(current)


def _disc_from_directory(directory: Path) -> str | None:
    current = directory
    for _ in range(3):
        match = re.fullmatch(r"Disc\s+(\d{1,4})", current.name.strip(), flags=re.IGNORECASE)
        if match:
            value = int(match.group(1))
            if 1 <= value <= 5_000:
                return str(value)
        if current.parent == current:
            return None
        if current.name.strip().casefold() in STOP_DIRECTORY_NAMES:
            return None
        current = current.parent
    return None


def _load_nfo(directory: Path, entries: list[os.DirEntry[str]]) -> NfoInfo | None:
    nfo_entries = sorted(
        (
            entry
            for entry in entries
            if not entry.name.startswith(".")
            and entry.is_file(follow_symlinks=False)
            and entry.name.lower().endswith(".nfo")
        ),
        key=lambda entry: entry.name,
    )
    if not nfo_entries:
        return None
    path = Path(nfo_entries[0].path)
    data = _read_bounded(path, MAX_SIDECAR_BYTES, "NFO")
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("utf-8", errors="replace")
    return parse_nfo(text)


def _entries(directory: Path) -> list[os.DirEntry[str]]:
    try:
        with os.scandir(directory) as iterator:
            return sorted(list(iterator), key=lambda entry: entry.name)
    except OSError as exc:
        raise SplitFailure(f"cannot read directory: {exc}") from exc


def _file_entries(entries: list[os.DirEntry[str]]) -> list[os.DirEntry[str]]:
    return [entry for entry in entries if not entry.name.startswith(".")]


def _expected_names(sheet: CueSheet, image_name: str) -> list[tuple[CueTrack, str, str, str]]:
    image_stem = Path(image_name).stem or "image"
    result: list[tuple[CueTrack, str, str, str]] = []
    names: set[str] = set()
    for track in sheet.tracks:
        label = f"{track.number:02d}"
        if track.title and track.title.strip():
            display_title = track.title.strip()
            filename_title = _safe_title(display_title, label)
        else:
            display_title = f"{label} - {image_stem}"
            filename_title = _safe_title(image_stem, label)
        output_name = f"{label} - {filename_title}.mp3"
        if output_name in names:
            raise SplitFailure(f"two tracks would produce the same file name: {output_name}")
        names.add(output_name)
        result.append((track, display_title, output_name, filename_title))
    return result


def _safe_title(value: str, label: str) -> str:
    text = unicodedata.normalize("NFC", value)
    text = "".join("_" if ch in '/\\:*?"<>|' else ch for ch in text)
    text = "".join(" " if ord(ch) < 32 or ord(ch) == 127 else ch for ch in text)
    text = " ".join(text.split())
    text = text.strip(" .")
    if text.upper() in {"CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"}:
        text = "_" + text
    if not text:
        text = f"Track {label}"
    while len(text.encode("utf-8")) > 200:
        text = text[:-1]
    return text.rstrip(" .") or f"Track {label}"


def _has_nested_audio(directory: Path) -> bool:
    try:
        with os.scandir(directory) as iterator:
            immediate = list(iterator)
    except OSError as exc:
        raise SplitFailure(f"cannot read directory {directory}: {exc}") from exc
    stack: list[tuple[Path, int]] = [
        (Path(entry.path), 1)
        for entry in immediate
        if entry.name and not entry.name.startswith(".")
        and entry.is_dir(follow_symlinks=False)
    ]
    seen = 0
    while stack:
        current, depth = stack.pop()
        if depth > MAX_SOURCE_DEPTH:
            continue
        try:
            with os.scandir(current) as iterator:
                entries = list(iterator)
        except OSError as exc:
            raise SplitFailure(f"cannot read nested directory {current}: {exc}") from exc
        for entry in entries:
            if entry.name.startswith("."):
                continue
            seen += 1
            if seen > MAX_SOURCE_FILES:
                raise UnsupportedDirectory("directory tree has too many entries")
            if entry.is_symlink():
                continue
            if entry.is_dir(follow_symlinks=False):
                stack.append((Path(entry.path), depth + 1))
            elif entry.is_file(follow_symlinks=False):
                suffix = Path(entry.name).suffix.lower().lstrip(".")
                if suffix in AUDIO_EXTENSIONS or suffix == "cue":
                    return True
    return False


def _probe(path: Path, tools: Tools) -> dict:
    command = [
        tools.ffprobe,
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        str(path),
    ]
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "unknown ffprobe error").strip()
        raise SplitFailure(f"ffprobe failed for {path.name}: {detail[-500:]}")
    try:
        return json.loads(completed.stdout)
    except json.JSONDecodeError as exc:
        raise SplitFailure(f"ffprobe returned invalid JSON for {path.name}") from exc


def _audio_stream(probe: dict) -> dict:
    streams = [stream for stream in probe.get("streams", []) if stream.get("codec_type") == "audio"]
    if len(streams) != 1:
        raise UnsupportedDirectory("the image must contain exactly one audio stream")
    return streams[0]


def _duration_of(probe: dict, stream: dict) -> float:
    for value in (probe.get("format", {}).get("duration"), stream.get("duration")):
        try:
            duration = float(value)
        except (TypeError, ValueError):
            continue
        if duration > 0:
            return duration
    raise SplitFailure("the image has no usable duration")


def _lossless(codec: str) -> bool:
    return codec.startswith(("pcm_", "dsd_")) or codec in LOSSLESS_CODECS


def _image_info(path: Path, tools: Tools) -> tuple[float, dict]:
    probe = _probe(path, tools)
    stream = _audio_stream(probe)
    codec = str(stream.get("codec_name", "")).lower()
    if not _lossless(codec):
        raise UnsupportedDirectory(f"the CUE image codec {codec or 'unknown'} is not lossless")
    return _duration_of(probe, stream), probe


def _decode_check(path: Path, tools: Tools) -> None:
    command = [
        tools.ffmpeg,
        "-nostdin",
        "-v",
        "error",
        "-i",
        str(path),
        "-map",
        "0:a:0",
        "-f",
        "null",
        "-",
    ]
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "unknown ffmpeg error").strip()
        raise SplitFailure(f"decoded verification failed for {path.name}: {detail[-500:]}")


def _syncsafe(value: int) -> bytes:
    if value < 0 or value >= 1 << 28:
        raise SplitFailure("ID3 frame is too large")
    return bytes(((value >> 21) & 0x7F, (value >> 14) & 0x7F, (value >> 7) & 0x7F, value & 0x7F))


def _unsyncsafe(data: bytes) -> int:
    if len(data) != 4 or any(byte & 0x80 for byte in data):
        raise SplitFailure("invalid ID3 size")
    return (data[0] << 21) | (data[1] << 14) | (data[2] << 7) | data[3]


def _frame(frame_id: str, payload: bytes) -> bytes:
    if len(frame_id) != 4 or not frame_id.isascii():
        raise SplitFailure(f"invalid ID3 frame id {frame_id!r}")
    return frame_id.encode("ascii") + _syncsafe(len(payload)) + b"\x00\x00" + payload


def _text_frame(frame_id: str, value: str) -> bytes:
    if "\x00" in value:
        raise SplitFailure(f"{frame_id} contains a NUL character")
    payload = b"\x03" + value.encode("utf-8") + b"\x00"
    return _frame(frame_id, payload)


def _apic_frame(image: bytes, mime: str) -> bytes:
    payload = b"\x03" + mime.encode("ascii") + b"\x00\x03\x00" + image
    return _frame("APIC", payload)


def _build_id3(tags: dict[str, str], art: tuple[bytes, str] | None) -> bytes:
    frames = [
        _text_frame("TIT2", tags["TIT2"]),
        _text_frame("TPE1", tags["TPE1"]),
        _text_frame("TPE2", tags["TPE2"]),
        _text_frame("TALB", tags["TALB"]),
        _text_frame("TRCK", tags["TRCK"]),
    ]
    if tags.get("TPOS"):
        frames.append(_text_frame("TPOS", tags["TPOS"]))
    frames.append(_text_frame("TYER", tags["TYER"]))
    frames.append(_text_frame("TDRC", tags["TDRC"]))
    if tags.get("TCON"):
        frames.append(_text_frame("TCON", tags["TCON"]))
    if art is not None:
        frames.append(_apic_frame(art[0], art[1]))
    body = b"".join(frames)
    if len(body) >= 1 << 28:
        raise SplitFailure("ID3 tag is too large")
    return b"ID3\x04\x00\x00" + _syncsafe(len(body)) + body


def _parse_text_payload(payload: bytes) -> str:
    if not payload:
        raise SplitFailure("empty ID3 text frame")
    encoding = payload[0]
    data = payload[1:]
    if encoding == 0:
        data = data.rstrip(b"\x00")
        return data.decode("latin-1")
    if encoding == 3:
        data = data.rstrip(b"\x00")
        return data.decode("utf-8")
    if encoding == 1:
        while data.endswith(b"\x00\x00"):
            data = data[:-2]
        return data.decode("utf-16")
    if encoding == 2:
        while data.endswith(b"\x00\x00"):
            data = data[:-2]
        return data.decode("utf-16-be")
    raise SplitFailure(f"unsupported ID3 text encoding {encoding}")


def _read_id3(path: Path) -> tuple[int, dict[str, list[bytes]], bytes]:
    try:
        with path.open("rb") as handle:
            header = handle.read(10)
            if len(header) != 10 or header[:3] != b"ID3":
                raise SplitFailure("MP3 has no ID3v2 header")
            version = header[3]
            if version not in {3, 4} or header[5] != 0:
                raise SplitFailure("unsupported ID3v2 header")
            size = _unsyncsafe(header[6:10])
            if size > MAX_ID3_BYTES:
                raise SplitFailure("ID3v2 tag is too large")
            body = handle.read(size)
    except OSError as exc:
        raise SplitFailure(f"cannot read ID3 tag: {exc}") from exc
    if len(body) != size:
        raise SplitFailure("truncated ID3v2 tag")

    frames: dict[str, list[bytes]] = {}
    offset = 0
    while offset + 10 <= len(body):
        frame_header = body[offset : offset + 10]
        frame_id = frame_header[:4]
        if frame_id == b"\x00\x00\x00\x00":
            break
        if not frame_id.isascii() or any(byte == 0 for byte in frame_id):
            break
        frame_size = _unsyncsafe(frame_header[4:8]) if version == 4 else int.from_bytes(frame_header[4:8], "big")
        flags = int.from_bytes(frame_header[8:10], "big")
        if flags != 0:
            raise SplitFailure("unsupported ID3 frame flags")
        start = offset + 10
        end = start + frame_size
        if end > len(body):
            raise SplitFailure("truncated ID3 frame")
        frames.setdefault(frame_id.decode("ascii"), []).append(body[start:end])
        offset = end
    return version, frames, body


def _apic_type(payload: bytes) -> tuple[str, int]:
    if not payload:
        raise SplitFailure("empty APIC frame")
    rest = payload[1:]
    mime_end = rest.find(b"\x00")
    if mime_end < 0 or mime_end + 1 >= len(rest):
        raise SplitFailure("malformed APIC frame")
    mime = rest[:mime_end].decode("ascii", errors="replace")
    picture_type = rest[mime_end + 1]
    return mime, picture_type


def _image_mime(data: bytes) -> str:
    if data.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "image/webp"
    if data.startswith((b"GIF87a", b"GIF89a")):
        return "image/gif"
    raise SplitFailure("cover image is not a recognized JPEG, PNG, WEBP or GIF")


def _select_art(directory: Path, entries: list[os.DirEntry[str]], image_name: str) -> tuple[bytes, str] | None:
    names = [entry.name for entry in _file_entries(entries) if entry.is_file(follow_symlinks=False)]
    preferred = [
        "cover.jpg",
        "folder.jpg",
        "cover.jpeg",
        "folder.jpeg",
        "cover.png",
        "folder.png",
    ]
    ordered: list[str] = []
    lower_to_name = {name.lower(): name for name in names}
    for wanted in preferred:
        actual = lower_to_name.get(wanted)
        if actual and actual not in ordered:
            ordered.append(actual)
    for name in sorted(names, key=str.casefold):
        if name == image_name or name in ordered:
            continue
        if Path(name).suffix.lower().lstrip(".") in IMAGE_EXTENSIONS:
            ordered.append(name)
    for name in ordered:
        path = directory / name
        data = _read_bounded(path, MAX_ART_BYTES, "cover image")
        try:
            mime = _image_mime(data)
        except SplitFailure as exc:
            raise SplitFailure(f"invalid cover image {name}: {exc}") from exc
        return data, mime
    return None


def _deletion_targets(
    directory: Path,
    entries: list[os.DirEntry[str]],
    cue_name: str,
    image_name: str,
) -> list[DeletionTarget]:
    names = {cue_name, image_name}
    for entry in entries:
        lower = entry.name.lower()
        if not (lower.endswith(".log") or lower.endswith(".accurip")):
            continue
        if entry.is_symlink():
            raise SplitFailure(f"refusing to delete symlinked sidecar {entry.name}")
        if entry.is_file(follow_symlinks=False):
            names.add(entry.name)
    targets: list[DeletionTarget] = []
    for name in sorted(names, key=str.casefold):
        path = directory / name
        if path.is_symlink() or not _regular(path):
            raise SplitFailure(f"refusing to delete non-regular file {name}")
        try:
            targets.append(DeletionTarget(path=path, identity=_identity(path)))
        except OSError as exc:
            raise SplitFailure(f"cannot inspect {name}: {exc}") from exc
    return targets


def _validate_deletion_targets(targets: list[DeletionTarget]) -> None:
    for target in targets:
        try:
            current = _identity(target.path)
        except OSError as exc:
            raise SplitFailure(f"deletion target changed: {target.path.name}") from exc
        if current != target.identity or not _regular(target.path):
            raise SplitFailure(f"deletion target changed: {target.path.name}")
        if not os.access(target.path.parent, os.W_OK | os.X_OK):
            raise SplitFailure(f"cannot unlink files in {target.path.parent}")
    if targets and not os.access(targets[0].path.parent, os.W_OK | os.X_OK):
        raise SplitFailure(f"cannot unlink files in {targets[0].path.parent}")


def _encode_segment(
    image: Path,
    output: Path,
    start: Fraction,
    duration: Fraction,
    tools: Tools,
) -> None:
    command = [
        tools.ffmpeg,
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-ss",
        f"{float(start):.6f}",
        "-t",
        f"{float(duration):.6f}",
        "-i",
        str(image),
        "-map",
        "0:a:0",
        "-vn",
        "-map_metadata",
        "-1",
        "-c:a",
        "libmp3lame",
        "-b:a",
        "320k",
        "-ar",
        str(TARGET_SAMPLE_RATE_HZ),
        "-ac",
        "2",
        "-id3v2_version",
        "0",
        "-write_id3v1",
        "0",
        "-f",
        "mp3",
        str(output),
    ]
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "unknown ffmpeg error").strip()
        raise SplitFailure(f"ffmpeg encode failed: {detail[-500:]}")


def _tagged_file(raw: Path, output: Path, tag: bytes) -> None:
    try:
        with raw.open("rb") as source:
            prefix = source.read(3)
            if not prefix:
                raise SplitFailure("ffmpeg produced an empty audio stream")
            if prefix == b"ID3":
                raise SplitFailure("ffmpeg unexpectedly wrote its own ID3 tag")
            source.seek(0)
            with output.open("wb") as destination:
                destination.write(tag)
                shutil.copyfileobj(source, destination, length=1024 * 1024)
    except OSError as exc:
        raise SplitFailure(f"cannot write tagged MP3: {exc}") from exc


def _verify_mp3(
    path: Path,
    expected_duration: float,
    expected_tags: dict[str, str],
    expect_apic: bool,
    tools: Tools,
) -> None:
    probe = _probe(path, tools)
    streams = [stream for stream in probe.get("streams", []) if stream.get("codec_type") == "audio"]
    if len(streams) != 1:
        raise SplitFailure(f"{path.name} does not have exactly one audio stream")
    stream = streams[0]
    if stream.get("codec_name") != "mp3":
        raise SplitFailure(f"{path.name} is not MP3")
    if int(stream.get("sample_rate", "0")) != TARGET_SAMPLE_RATE_HZ:
        raise SplitFailure(f"{path.name} is not {TARGET_SAMPLE_RATE_HZ} Hz")
    if int(stream.get("channels", "0")) != 2:
        raise SplitFailure(f"{path.name} is not stereo")
    bit_rate = stream.get("bit_rate") or probe.get("format", {}).get("bit_rate")
    if int(bit_rate or 0) != TARGET_BITRATE_BPS:
        raise SplitFailure(f"{path.name} is not 320 kbps CBR")
    duration = _duration_of(probe, stream)
    if abs(duration - expected_duration) > DURATION_TOLERANCE_SECONDS + 1e-6:
        raise SplitFailure(
            f"{path.name} duration {duration:.3f}s is outside one second of {expected_duration:.3f}s"
        )
    _decode_check(path, tools)

    version, frames, _body = _read_id3(path)
    if version != 4:
        raise SplitFailure(f"{path.name} does not carry ID3v2.4")
    for frame_id, expected in expected_tags.items():
        values = frames.get(frame_id, [])
        if len(values) != 1:
            raise SplitFailure(f"{path.name} has no single {frame_id} tag")
        try:
            actual = _parse_text_payload(values[0]).rstrip("\x00")
        except (UnicodeDecodeError, SplitFailure) as exc:
            raise SplitFailure(f"{path.name} has an unreadable {frame_id} tag") from exc
        if actual != expected:
            raise SplitFailure(f"{path.name} {frame_id} is {actual!r}, expected {expected!r}")
    apic = frames.get("APIC", [])
    if expect_apic:
        if len(apic) != 1:
            raise SplitFailure(f"{path.name} has no single APIC tag")
        _mime, picture_type = _apic_type(apic[0])
        if picture_type != 3:
            raise SplitFailure(f"{path.name} APIC is not a front cover")
    elif apic:
        raise SplitFailure(f"{path.name} has an unexpected APIC tag")


def _cleanup_staging(staging: Path) -> None:
    try:
        entries = list(os.scandir(staging))
    except OSError:
        return
    for entry in entries:
        if entry.is_file(follow_symlinks=False) or entry.is_symlink():
            try:
                os.unlink(entry.path)
            except OSError:
                pass
    try:
        os.rmdir(staging)
    except OSError:
        pass


def _build_plan(
    directory: Path,
    entries: list[os.DirEntry[str]],
    cue_path: Path,
    sheet: CueSheet,
    image_name: str,
    image_path: Path,
    tools: Tools,
) -> SplitPlan:
    if not sheet.title or not sheet.title.strip():
        raise SplitFailure("the CUE has no album TITLE")
    if not sheet.performer or not sheet.performer.strip():
        raise SplitFailure("the CUE has no album PERFORMER")
    album_title = sheet.title.strip()
    album_performer = sheet.performer.strip()
    for value, label in ((album_title, "album title"), (album_performer, "album performer")):
        if "\x00" in value:
            raise SplitFailure(f"the {label} contains a NUL character")

    image_duration, _probe_data = _image_info(image_path, tools)
    stubs = _expected_names(sheet, image_name)
    track_plans: list[TrackPlan] = []

    nfo = _load_nfo(directory, entries)
    if nfo is not None:
        if nfo.title and nfo.title != album_title:
            raise SplitFailure(
                f"NFO title {nfo.title!r} conflicts with CUE album title {album_title!r}"
            )
        if nfo.artist and nfo.artist != album_performer:
            raise SplitFailure(
                f"NFO artist {nfo.artist!r} conflicts with CUE album performer {album_performer!r}"
            )

    if sheet.year is not None:
        year, year_source = sheet.year, "cue"
    elif nfo is not None and nfo.year is not None:
        year, year_source = nfo.year, "nfo"
    else:
        directory_year = _parse_year_from_name(directory.name)
        if directory_year is not None:
            year, year_source = directory_year, "directory"
        else:
            ancestor_year = _ancestor_directory_year(directory)
            if ancestor_year is not None:
                year, year_source = ancestor_year, "parent directory"
            else:
                raise SplitFailure("no release year could be resolved without inventing one")
    if nfo is not None and nfo.year is not None and nfo.year != year:
        raise SplitFailure(f"NFO year {nfo.year} conflicts with resolved year {year}")

    disc = _parse_disc(sheet.disc) if sheet.disc else _disc_from_directory(directory)
    art = _select_art(directory, entries, image_name)

    for track, display_title, output_name, _filename_title in stubs:
        if track.performer and track.performer.strip():
            performer = track.performer.strip()
        else:
            performer = album_performer
        for value, label in ((display_title, "track title"), (performer, "track performer")):
            if "\x00" in value:
                raise SplitFailure(f"{label} contains a NUL character")
        tags: dict[str, str] = {
            "TIT2": display_title,
            "TPE1": performer,
            "TPE2": album_performer,
            "TALB": album_title,
            "TRCK": f"{track.number:02d}/{len(sheet.tracks):02d}",
            "TYER": f"{year:04d}",
            "TDRC": f"{year:04d}",
        }
        if disc:
            tags["TPOS"] = disc
        if sheet.genre and sheet.genre.strip():
            tags["TCON"] = sheet.genre.strip()
        tag_bytes = _build_id3(tags, art)
        next_start = (
            sheet.tracks[len(track_plans) + 1].index01
            if len(track_plans) + 1 < len(sheet.tracks)
            else None
        )
        if next_start is not None:
            if next_start <= track.index01:
                raise SplitFailure("cue INDEX 01 values are not strictly increasing")
            duration = next_start - track.index01
        else:
            if track.index01 >= Fraction(str(image_duration)):
                raise SplitFailure("the last track starts beyond the image duration")
            duration = Fraction(str(image_duration)) - track.index01
        if duration <= 0:
            raise SplitFailure(f"track {track.number:02d} has no audio duration")
        track_plans.append(
            TrackPlan(
                number=track.number,
                title=display_title,
                performer=performer,
                album_performer=album_performer,
                album_title=album_title,
                start=track.index01,
                duration=duration,
                output_name=output_name,
                expected_tags=tags,
                apic_expected=art is not None,
                tag_bytes=tag_bytes,
            )
        )

    targets = _deletion_targets(directory, entries, cue_path.name, image_name)
    return SplitPlan(
        directory=directory,
        cue_path=cue_path,
        image_path=image_path,
        tracks=track_plans,
        year=year,
        year_source=year_source,
        disc=disc,
        genre=sheet.genre.strip() if sheet.genre and sheet.genre.strip() else None,
        deletion_targets=targets,
        output_names=[track.output_name for track in track_plans],
    )


def _plan_output(track: TrackPlan) -> str:
    return (
        f"  {track.number:02d}: {_one_line(track.title)!r} "
        f"start={float(track.start):.3f}s duration={float(track.duration):.3f}s "
        f"-> {_one_line(track.output_name)}"
    )


def _apply_plan(plan: SplitPlan, tools: Tools, messages: list[str]) -> list[str]:
    staging = Path(tempfile.mkdtemp(prefix=STAGING_PREFIX, dir=plan.directory))
    published: list[Path] = []
    deleted: list[str] = []
    deletion_started = False
    try:
        staged: list[tuple[Path, TrackPlan]] = []
        for index, track in enumerate(plan.tracks):
            raw = staging / f"{index:03d}.audio"
            tagged = staging / f"{index:03d}.mp3.part"
            _encode_segment(plan.image_path, raw, track.start, track.duration, tools)
            _tagged_file(raw, tagged, track.tag_bytes)
            staged.append((tagged, track))
        for tagged, track in staged:
            expected = float(track.duration)
            _verify_mp3(
                tagged,
                expected,
                track.expected_tags,
                track.apic_expected,
                tools,
            )
        for name in plan.output_names:
            destination = plan.directory / name
            if destination.exists() or destination.is_symlink():
                raise SplitFailure(f"refusing to overwrite existing output {name}")
        _validate_deletion_targets(plan.deletion_targets)

        for tagged, track in staged:
            destination = plan.directory / track.output_name
            try:
                os.link(tagged, destination, follow_symlinks=False)
            except FileExistsError as exc:
                raise SplitFailure(f"refusing to overwrite existing output {track.output_name}") from exc
            published.append(destination)
        _validate_deletion_targets(plan.deletion_targets)

        for target in plan.deletion_targets:
            if not _regular(target.path) or _identity(target.path) != target.identity:
                raise PartialDeletionFailure(
                    f"deletion target changed: {target.path.name}", deleted
                )
            try:
                os.remove(target.path)
            except OSError as exc:
                raise PartialDeletionFailure(
                    f"could not delete {target.path.name}: {exc}", deleted
                ) from exc
            deleted.append(target.path.name)
            deletion_started = True
        messages.append(
            f"deleted: {', '.join(deleted) if deleted else '(nothing)'}"
        )
        return deleted
    except Exception:
        if not deletion_started:
            for path in reversed(published):
                try:
                    os.unlink(path)
                except OSError:
                    messages.append(f"could not roll back {path.name}")
        raise
    finally:
        _cleanup_staging(staging)


def _plan_messages(plan: SplitPlan, apply: bool) -> list[str]:
    prefix = "split plan" if not apply else "split"
    messages = [
        f"{prefix}: tracks={len(plan.tracks)} year={plan.year} ({plan.year_source})",
    ]
    messages.extend(_plan_output(track) for track in plan.tracks)
    if apply:
        messages.append(
            "delete after verification: "
            + ", ".join(target.path.name for target in plan.deletion_targets)
        )
    else:
        messages.append(
            "would delete: " + ", ".join(target.path.name for target in plan.deletion_targets)
        )
    return messages


def process_directory(directory: Path, apply: bool, tools: Tools) -> Outcome:
    entries: list[os.DirEntry[str]] = []
    try:
        entries = _entries(directory)
        cue_entries = [
            entry
            for entry in _file_entries(entries)
            if entry.name.lower().endswith(".cue") and (entry.is_file(follow_symlinks=False) or entry.is_symlink())
        ]
        if not cue_entries:
            return Outcome(
                status="skipped",
                path=directory,
                messages=["no CUE sheet in directory"],
            )
        if len(cue_entries) > 1:
            return Outcome(
                status="skipped",
                path=directory,
                messages=[f"expected one CUE sheet, found {len(cue_entries)}"],
            )
        cue_entry = cue_entries[0]
        if cue_entry.is_symlink():
            raise SplitFailure("the CUE sheet is a symlink")
        if not cue_entry.is_file(follow_symlinks=False):
            raise SplitFailure("the CUE sheet is not a regular file")
        cue_path = Path(cue_entry.path)
        cue_data = _read_bounded(cue_path, MAX_SIDECAR_BYTES, "CUE")
        try:
            cue_text = cue_data.decode("utf-8-sig")
        except UnicodeDecodeError:
            cue_text = cue_data.decode("cp1252", errors="replace")
        sheet = parse_cue(cue_text)

        referenced = sorted({track.file_name for track in sheet.tracks})
        if len(referenced) > 1:
            return Outcome(
                status="skipped",
                path=directory,
                tracks=len(sheet.tracks),
                messages=[
                    "single CUE references more than one audio file; it is not a single-file CUE"
                ],
            )
        if not referenced:
            raise SplitFailure("the CUE references no audio file")
        image_name = referenced[0]
        _validate_image_name(image_name)
        stubs = _expected_names(sheet, image_name)
        existing: list[str] = []
        invalid_existing: list[str] = []
        for _track, _title, output_name, _filename_title in stubs:
            output_path = directory / output_name
            if output_path.is_symlink():
                invalid_existing.append(output_name)
            elif output_path.exists():
                if _regular(output_path):
                    existing.append(output_name)
                else:
                    invalid_existing.append(output_name)
        if invalid_existing:
            raise SplitFailure(f"existing output is not a regular file: {invalid_existing[0]}")
        if len(existing) == len(stubs):
            return Outcome(
                status="skipped",
                path=directory,
                tracks=len(sheet.tracks),
                messages=["already split: every expected track MP3 already exists"],
            )
        if existing:
            raise SplitFailure("some expected track MP3s already exist; refusing a partial overwrite")

        image_path = directory / image_name
        if image_path.is_symlink():
            raise SplitFailure("the CUE image is a symlink")
        if not image_path.exists():
            raise SplitFailure(f"the CUE image {image_name} is missing")
        if not _regular(image_path):
            raise SplitFailure(f"the CUE image {image_name} is not a regular file")

        for entry in _file_entries(entries):
            suffix = Path(entry.name).suffix.lower().lstrip(".")
            if suffix not in AUDIO_EXTENSIONS or entry.name == image_name:
                continue
            if entry.is_file(follow_symlinks=False):
                raise UnsupportedDirectory(f"additional audio file in directory: {entry.name}")
            if entry.is_symlink():
                continue
        if _has_nested_audio(directory):
            raise UnsupportedDirectory("audio or a CUE sheet exists below this directory")

        plan = _build_plan(
            directory=directory,
            entries=entries,
            cue_path=cue_path,
            sheet=sheet,
            image_name=image_name,
            image_path=image_path,
            tools=tools,
        )
        messages = _plan_messages(plan, apply)
        if not apply:
            return Outcome(
                status="split",
                path=directory,
                tracks=len(plan.tracks),
                year=plan.year,
                year_source=plan.year_source,
                deleted=[target.path.name for target in plan.deletion_targets],
                messages=messages,
            )
        deleted = _apply_plan(plan, tools, messages)
        return Outcome(
            status="split",
            path=directory,
            tracks=len(plan.tracks),
            year=plan.year,
            year_source=plan.year_source,
            deleted=deleted,
            messages=messages,
        )
    except UnsupportedDirectory as exc:
        return Outcome(status="skipped", path=directory, messages=[str(exc)])
    except PartialDeletionFailure as exc:
        messages = [str(exc)]
        if exc.deleted:
            messages.append("some CUE-related files were already deleted")
        return Outcome(
            status="failed",
            path=directory,
            deleted=exc.deleted,
            messages=messages,
        )
    except SplitFailure as exc:
        return Outcome(status="failed", path=directory, messages=[str(exc)])
    except OSError as exc:
        return Outcome(status="failed", path=directory, messages=[f"filesystem error: {exc}"])


def _validate_image_name(name: str) -> None:
    if not name or "\x00" in name:
        raise SplitFailure("the CUE FILE name is empty or invalid")
    if name in {".", ".."} or os.path.isabs(name):
        raise SplitFailure(f"the CUE FILE name {name!r} is not a same-directory file")
    if "/" in name or "\\" in name:
        raise SplitFailure(f"the CUE FILE name {name!r} contains a path separator")
    if Path(name).name != name:
        raise SplitFailure(f"the CUE FILE name {name!r} is not a same-directory file")


def _summary(outcome: Outcome) -> str:
    year = str(outcome.year) if outcome.year is not None else "none"
    deleted = json.dumps(outcome.deleted, ensure_ascii=False)
    return (
        f"{outcome.status} {_one_line(outcome.path)} tracks={outcome.tracks} "
        f"year={year} ({outcome.year_source}) deleted={deleted}"
    )


def _print_outcome(outcome: Outcome) -> None:
    for message in outcome.messages:
        print(message)
    print(_summary(outcome), flush=True)


def _walk_directories(start: Path) -> list[Path]:
    result: list[Path] = []
    stack = [start]
    while stack:
        directory = stack.pop()
        result.append(directory)
        try:
            with os.scandir(directory) as iterator:
                children = [
                    Path(entry.path)
                    for entry in iterator
                    if not entry.name.startswith(".")
                    and entry.is_dir(follow_symlinks=False)
                ]
        except OSError as exc:
            raise SplitFailure(f"cannot read directory {directory}: {exc}") from exc
        stack.extend(sorted(children, key=lambda path: str(path), reverse=True))
    return result


def _resolve_root(raw: str) -> Path:
    root = Path(os.path.abspath(os.path.expanduser(raw)))
    if root.is_symlink():
        raise SplitFailure("--root must not be a symlink")
    try:
        resolved = root.resolve(strict=True)
    except OSError as exc:
        raise SplitFailure(f"--root does not exist: {root}") from exc
    if not resolved.is_dir():
        raise SplitFailure(f"--root is not a directory: {root}")
    return resolved


def _resolve_target(raw: str, root: Path | None, root_abs: Path | None) -> Path:
    target = Path(os.path.abspath(os.path.expanduser(raw)))
    if target.is_symlink():
        raise SplitFailure(f"refusing symlink target: {raw}")
    try:
        resolved = target.resolve(strict=True)
    except OSError as exc:
        raise SplitFailure(f"target does not exist: {raw}") from exc
    if not resolved.is_dir():
        raise SplitFailure(f"target is not a directory: {raw}")
    if root is not None and root_abs is not None:
        try:
            relative = target.relative_to(root_abs)
        except ValueError as exc:
            raise SplitFailure(f"target is outside --root: {raw}") from exc
        current = root_abs
        for part in relative.parts:
            current = current / part
            if current.is_symlink():
                raise SplitFailure(f"target path contains a symlink: {raw}")
        if not resolved.is_relative_to(root):
            raise SplitFailure(f"target resolves outside --root: {raw}")
    return resolved


def _targets(paths: list[str], recursive: bool, root_arg: str | None) -> list[Path]:
    root: Path | None = None
    root_abs: Path | None = None
    if root_arg is not None:
        root = _resolve_root(root_arg)
        root_abs = Path(os.path.abspath(os.path.expanduser(root_arg)))
    directories: list[Path] = []
    seen: set[Path] = set()
    for raw in paths:
        target = _resolve_target(raw, root, root_abs)
        candidates = _walk_directories(target) if recursive else [target]
        for directory in candidates:
            if directory not in seen:
                seen.add(directory)
                directories.append(directory)
    return directories


def _tools() -> Tools:
    ffmpeg = shutil.which("ffmpeg")
    ffprobe = shutil.which("ffprobe")
    if not ffmpeg or not ffprobe:
        raise SplitFailure("ffmpeg and ffprobe are required on PATH")
    return Tools(ffmpeg=ffmpeg, ffprobe=ffprobe)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Split single-file CUE + lossless image albums into 320 kbps MP3 tracks. "
            "Dry-run by default; --apply verifies every output before deleting the "
            "CUE, CUE rip logs and source image."
        )
    )
    parser.add_argument("--apply", action="store_true", help="write and delete; default is a dry run")
    parser.add_argument("--recursive", action="store_true", help="walk subdirectories")
    parser.add_argument("--root", metavar="PATH", help="refuse targets outside this directory")
    parser.add_argument("paths", nargs="+", metavar="PATH", help="release directories to inspect")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        tools = _tools()
        targets = _targets(args.paths, args.recursive, args.root)
    except SplitFailure as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    print("mode: APPLY" if args.apply else "mode: DRY-RUN (no files will be written or deleted)")
    failed = False
    try:
        for directory in targets:
            outcome = process_directory(directory, args.apply, tools)
            _print_outcome(outcome)
            if outcome.status == "failed":
                failed = True
    except KeyboardInterrupt:
        print("interrupted", file=sys.stderr)
        return 130
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
