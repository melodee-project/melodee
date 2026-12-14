"""Tests for the single-file CUE + image operator splitter.

The fixtures are synthetic albums created in temporary directories with
``ffmpeg``. Each test inspects the produced MP3s independently through
``ffprobe`` and a small ID3v2.4 frame reader instead of trusting the tool's own
verification path.
"""

from __future__ import annotations

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "ops" / "split-cue-albums.py"


def _load_tool():
    name = "melodee_ops_split_cue_albums"
    spec = importlib.util.spec_from_file_location(name, SCRIPT)
    if spec is None or spec.loader is None:
        raise AssertionError(f"no import spec for {SCRIPT}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


tool = _load_tool()


@dataclass(frozen=True)
class Album:
    directory: Path
    cue: Path
    image: Path
    cover: Path
    nfo: Path
    titles: tuple[str, ...]
    artist: str
    album: str


def _ffmpeg(*arguments: str) -> None:
    subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", *arguments],
        check=True,
        capture_output=True,
        text=True,
    )


def make_album(
    directory: Path,
    *,
    album: str = "Test Album",
    artist: str = "Test Artist",
    year: int | None = 2004,
    nfo_year: int | None | object = ...,
    titles: tuple[str, ...] = ("One", "Two", "Three"),
    performers: tuple[str | None, ...] | None = None,
    disc: str | None = None,
    with_nfo: bool = True,
) -> Album:
    directory.mkdir(parents=True, exist_ok=True)
    track_count = len(titles)
    image = directory / "image.flac"
    _ffmpeg(
        "-f",
        "lavfi",
        "-i",
        f"sine=frequency=440:sample_rate=48000:duration={track_count * 2}",
        "-c:a",
        "flac",
        str(image),
    )
    cover = directory / "cover.jpg"
    _ffmpeg(
        "-f",
        "lavfi",
        "-i",
        "color=c=red:s=64x64:d=1",
        "-frames:v",
        "1",
        "-update",
        "1",
        str(cover),
    )

    cue_lines = ['REM GENRE "Rock"']
    if year is not None:
        cue_lines.append(f"REM DATE {year}")
    if disc is not None:
        cue_lines.append(f"REM DISCNUMBER {disc}")
    cue_lines.extend([f'PERFORMER "{artist}"', f'TITLE "{album}"', 'FILE "image.flac" WAVE'])
    for index, title in enumerate(titles):
        cue_lines.append(f"  TRACK {index + 1:02d} AUDIO")
        cue_lines.append(f'    TITLE "{title}"')
        if performers is not None and performers[index]:
            cue_lines.append(f'    PERFORMER "{performers[index]}"')
        cue_lines.append(f"    INDEX 01 00:{index * 2:02d}:00")
    cue = directory / "album.cue"
    cue.write_text("\n".join(cue_lines) + "\n", encoding="utf-8")

    nfo = directory / "album.nfo"
    if with_nfo:
        resolved_nfo_year = year if nfo_year is ... else nfo_year
        nfo_lines = ["<musicbrainz>", f"<title>{album}</title>", f"<artist>{artist}</artist>"]
        if resolved_nfo_year is not None:
            nfo_lines.append(f"<year>{resolved_nfo_year}</year>")
        nfo_lines.append("</musicbrainz>")
        nfo.write_text("\n".join(nfo_lines) + "\n", encoding="utf-8")
    for name in ("album.log", "album.accurip", "album.cue.log"):
        (directory / name).write_text(f"sidecar {name}\n", encoding="utf-8")
    return Album(
        directory=directory,
        cue=cue,
        image=image,
        cover=cover,
        nfo=nfo,
        titles=titles,
        artist=artist,
        album=album,
    )


def run_splitter(*arguments: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT), *arguments],
        capture_output=True,
        text=True,
        check=False,
    )


def snapshot(root: Path) -> dict[str, tuple[str, bytes | str | None]]:
    result: dict[str, tuple[str, bytes | str | None]] = {}

    def walk(directory: Path, prefix: str) -> None:
        with os.scandir(directory) as iterator:
            entries = sorted(iterator, key=lambda entry: entry.name)
        for entry in entries:
            relative = f"{prefix}/{entry.name}" if prefix else entry.name
            path = Path(entry.path)
            if entry.is_symlink():
                result[relative] = ("symlink", os.readlink(path))
            elif entry.is_dir(follow_symlinks=False):
                result[relative] = ("dir", None)
                walk(path, relative)
            elif entry.is_file(follow_symlinks=False):
                result[relative] = ("file", path.read_bytes())

    walk(root, "")
    return result


def _unsyncsafe(data: bytes) -> int:
    assert len(data) == 4 and not any(byte & 0x80 for byte in data)
    return (data[0] << 21) | (data[1] << 14) | (data[2] << 7) | data[3]


def _id3_text(payload: bytes) -> str:
    encoding = payload[0]
    data = payload[1:]
    if encoding == 0:
        return data.rstrip(b"\x00").decode("latin-1")
    if encoding == 3:
        return data.rstrip(b"\x00").decode("utf-8")
    if encoding == 1:
        while data.endswith(b"\x00\x00"):
            data = data[:-2]
        return data.decode("utf-16")
    if encoding == 2:
        while data.endswith(b"\x00\x00"):
            data = data[:-2]
        return data.decode("utf-16-be")
    raise AssertionError(f"unexpected ID3 text encoding {encoding}")


def read_id3(path: Path) -> tuple[int, dict[str, list[bytes]], bytes]:
    data = path.read_bytes()
    assert data[:3] == b"ID3", "MP3 is missing its ID3v2 header"
    version = data[3]
    assert data[5] == 0, "test reader only expects an uncomplicated ID3 header"
    size = _unsyncsafe(data[6:10])
    body = data[10 : 10 + size]
    assert len(body) == size
    frames: dict[str, list[bytes]] = {}
    offset = 0
    while offset + 10 <= len(body):
        frame_id = body[offset : offset + 4]
        if frame_id == b"\x00\x00\x00\x00":
            break
        frame_size = _unsyncsafe(body[offset + 4 : offset + 8]) if version == 4 else int.from_bytes(
            body[offset + 4 : offset + 8], "big"
        )
        flags = int.from_bytes(body[offset + 8 : offset + 10], "big")
        assert flags == 0
        payload = body[offset + 10 : offset + 10 + frame_size]
        frames.setdefault(frame_id.decode("ascii"), []).append(payload)
        offset += 10 + frame_size
    return version, frames, data[10 + size :]


def text_tag(frames: dict[str, list[bytes]], frame_id: str) -> str:
    values = frames[frame_id]
    assert len(values) == 1, f"{frame_id} should appear exactly once"
    return _id3_text(values[0])


def probe(path: Path) -> dict:
    result = subprocess.run(
        [
            "ffprobe",
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(result.stdout)


def audio_stream(media: dict) -> dict:
    streams = [stream for stream in media["streams"] if stream.get("codec_type") == "audio"]
    assert len(streams) == 1
    return streams[0]


def _case_dry_run_prints_the_plan_and_changes_nothing(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album")
    before = snapshot(album.directory)

    result = run_splitter(str(album.directory))

    assert result.returncode == 0, result.stdout + result.stderr
    assert snapshot(album.directory) == before
    output = result.stdout + result.stderr
    assert "mode: DRY-RUN" in output
    assert "split plan: tracks=3 year=2004 (cue)" in output
    assert "01: 'One' start=0.000s duration=2.000s -> 01 - One.mp3" in output
    assert "would delete:" in output
    for name in ("album.cue", "album.log", "album.cue.log", "album.accurip", "image.flac"):
        assert name in output
    assert "split " in output and "tracks=3 year=2004 (cue)" in output


def _case_apply_writes_three_correct_mp3s_and_removes_only_cue_files(tmp_path: Path) -> None:
    album = make_album(
        tmp_path / "album",
        performers=("Guest One", None, None),
        disc="2",
    )

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode == 0, result.stdout + result.stderr
    assert sorted(path.name for path in album.directory.glob("*.mp3")) == [
        "01 - One.mp3",
        "02 - Two.mp3",
        "03 - Three.mp3",
    ]
    for index, name in enumerate(["01 - One.mp3", "02 - Two.mp3", "03 - Three.mp3"]):
        path = album.directory / name
        assert path.is_file()
        media = probe(path)
        assert media["format"]["format_name"] == "mp3"
        stream = audio_stream(media)
        assert stream["codec_name"] == "mp3"
        assert int(stream["bit_rate"]) == 320_000
        assert int(stream["sample_rate"]) == 48_000
        assert int(stream["channels"]) == 2
        assert abs(float(media["format"]["duration"]) - 2.0) <= 1.0

        version, frames, after_tag = read_id3(path)
        assert version == 4
        assert after_tag[:2] and after_tag[0] == 0xFF and after_tag[1] & 0xE0 == 0xE0
        title = album.titles[index]
        performer = "Guest One" if index == 0 else album.artist
        assert text_tag(frames, "TIT2") == title
        assert text_tag(frames, "TPE1") == performer
        assert text_tag(frames, "TPE2") == album.artist
        assert text_tag(frames, "TALB") == album.album
        assert text_tag(frames, "TRCK") == f"{index + 1:02d}/03"
        assert text_tag(frames, "TYER") == "2004"
        assert text_tag(frames, "TDRC") == "2004"
        assert text_tag(frames, "TCON") == "Rock"
        assert text_tag(frames, "TPOS") == "2"
        apic = frames["APIC"]
        assert len(apic) == 1
        assert apic[0][1:].split(b"\x00", 1)[0] == b"image/jpeg"
        assert apic[0][1:].split(b"\x00", 1)[1][0] == 3

    assert not album.cue.exists()
    assert not album.image.exists()
    assert not (album.directory / "album.log").exists()
    assert not (album.directory / "album.accurip").exists()
    assert not (album.directory / "album.cue.log").exists()
    assert album.cover.exists()
    assert album.nfo.exists()


def _case_failures_leave_the_directory_byte_identical(tmp_path: Path, failure: str) -> None:
    if failure == "no-year":
        album = make_album(tmp_path / "album", year=None)
    else:
        album = make_album(tmp_path / "album")
    if failure == "malformed-cue":
        album.cue.write_text('TITLE "unterminated\n', encoding="utf-8")
    elif failure == "missing-image":
        album.image.unlink()
    before = snapshot(album.directory)

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode != 0
    assert snapshot(album.directory) == before
    assert "failed " in result.stdout + result.stderr
    if failure == "no-year":
        assert "no release year" in result.stdout + result.stderr


def _case_rerun_is_a_noop_and_existing_outputs_are_already_split(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album")
    first = run_splitter("--apply", str(album.directory))
    assert first.returncode == 0, first.stdout + first.stderr
    after_split = snapshot(album.directory)

    second = run_splitter("--apply", str(album.directory))
    assert second.returncode == 0, second.stdout + second.stderr
    assert snapshot(album.directory) == after_split
    assert "skipped " in second.stdout

    second_album = make_album(tmp_path / "other")
    for name in ("01 - One.mp3", "02 - Two.mp3", "03 - Three.mp3"):
        (second_album.directory / name).write_bytes(b"already present")
    before = snapshot(second_album.directory)

    third = run_splitter("--apply", str(second_album.directory))
    assert third.returncode == 0, third.stdout + third.stderr
    assert "already split" in third.stdout
    assert snapshot(second_album.directory) == before


def _case_recursive_finds_nested_albums_and_does_not_cross_symlinks(tmp_path: Path) -> None:
    root = tmp_path / "inbound"
    first = make_album(root / "album-one", album="First Album")
    nested = make_album(root / "nested" / "album-two", album="Second Album")
    outside = make_album(tmp_path / "outside" / "album-three", album="Outside Album")
    link = root / "linked-outside"
    link.symlink_to(outside.directory, target_is_directory=True)
    outside_before = snapshot(outside.directory)

    result = run_splitter("--apply", "--recursive", "--root", str(root), str(root))

    assert result.returncode == 0, result.stdout + result.stderr
    assert not first.cue.exists() and not first.image.exists()
    assert not nested.cue.exists() and not nested.image.exists()
    assert snapshot(outside.directory) == outside_before
    assert link.is_symlink()
    assert outside.cue.exists() and outside.image.exists()
    assert (first.directory / "01 - One.mp3").is_file()
    assert (nested.directory / "01 - One.mp3").is_file()


def _case_symlink_targets_and_paths_outside_root_are_refused(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album")
    before = snapshot(album.directory)
    link = tmp_path / "album-link"
    link.symlink_to(album.directory, target_is_directory=True)

    result = run_splitter("--apply", str(link))
    assert result.returncode != 0
    assert snapshot(album.directory) == before

    root = tmp_path / "allowed"
    root.mkdir()
    result = run_splitter("--apply", "--root", str(root), str(album.directory))
    assert result.returncode != 0
    assert snapshot(album.directory) == before


def _case_nfo_year_is_used_when_the_cue_has_no_date(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album", year=None, nfo_year=1998)

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode == 0, result.stdout + result.stderr
    _version, frames, _after = read_id3(album.directory / "01 - One.mp3")
    assert text_tag(frames, "TYER") == "1998"
    assert text_tag(frames, "TDRC") == "1998"


def _case_year_name_shapes_match_ingestion() -> None:
    cases = {
        "[2004] Title": 2004,
        "(2024) Title": 2024,
        "Title (1998)": 1998,
        "Title - 1990": 1990,
        "Title_1995": 1995,
        "2004": 2004,
        "Artist [17422]": None,
        "[2023-05-01]": None,
        "(2026.11.13)": None,
        "Blade Runner 2049": None,
        "No year here": None,
    }
    for name, expected in cases.items():
        assert tool._parse_year_from_name(name) == expected, name


def _case_year_shapes_that_are_not_years_do_not_create_one(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album", year=None)
    (album.directory / "album.nfo").write_text(
        "<musicbrainz><title>Test Album</title><artist>Test Artist</artist>"
        "<year>[2023-05-01]</year></musicbrainz>\n",
        encoding="utf-8",
    )
    before = snapshot(album.directory)

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode != 0
    assert snapshot(album.directory) == before


def _case_missing_track_title_uses_the_documented_fallback(tmp_path: Path) -> None:
    album = make_album(tmp_path / "album", titles=("One", "", "Three"))

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode == 0, result.stdout + result.stderr
    assert (album.directory / "02 - image.mp3").is_file()
    _version, frames, _after = read_id3(album.directory / "02 - image.mp3")
    assert text_tag(frames, "TIT2") == "02 - image"
    assert text_tag(frames, "TRCK") == "02/03"


def _case_year_can_come_from_the_directory_or_a_parent_when_sidecars_have_none(
    tmp_path: Path,
) -> None:
    directory_album = make_album(tmp_path / "dir" / "[1999] Album", year=None)
    parent_album = make_album(tmp_path / "parent" / "[1998] Artist" / "album", year=None)

    for album, expected in ((directory_album, "1999"), (parent_album, "1998")):
        result = run_splitter("--apply", str(album.directory))
        assert result.returncode == 0, result.stdout + result.stderr
        _version, frames, _after = read_id3(album.directory / "01 - One.mp3")
        assert text_tag(frames, "TYER") == expected
        assert text_tag(frames, "TDRC") == expected


def _case_disc_number_can_come_from_a_disc_directory(tmp_path: Path) -> None:
    album = make_album(tmp_path / "Disc 2", disc=None)

    result = run_splitter("--apply", str(album.directory))

    assert result.returncode == 0, result.stdout + result.stderr
    _version, frames, _after = read_id3(album.directory / "01 - One.mp3")
    assert text_tag(frames, "TPOS") == "2"


class SplitCueAlbumsTest(unittest.TestCase):
    """Run the cases under both ``make test`` (unittest) and pytest."""

    def setUp(self) -> None:
        self._temporary = tempfile.TemporaryDirectory(prefix="melodee-split-cue-")
        self.addCleanup(self._temporary.cleanup)
        self.tmp_path = Path(self._temporary.name)
        missing = [name for name in ("ffmpeg", "ffprobe") if shutil.which(name) is None]
        if missing:
            self.fail("this suite requires " + ", ".join(missing) + " on PATH")

    def test_dry_run_prints_the_plan_and_changes_nothing(self) -> None:
        _case_dry_run_prints_the_plan_and_changes_nothing(self.tmp_path)

    def test_apply_writes_three_correct_mp3s_and_removes_only_cue_files(self) -> None:
        _case_apply_writes_three_correct_mp3s_and_removes_only_cue_files(self.tmp_path)

    def test_failures_leave_the_directory_byte_identical(self) -> None:
        for failure in ("malformed-cue", "missing-image", "no-year"):
            with self.subTest(failure=failure):
                _case_failures_leave_the_directory_byte_identical(self.tmp_path, failure)

    def test_rerun_is_a_noop_and_existing_outputs_are_already_split(self) -> None:
        _case_rerun_is_a_noop_and_existing_outputs_are_already_split(self.tmp_path)

    def test_recursive_finds_nested_albums_and_does_not_cross_symlinks(self) -> None:
        _case_recursive_finds_nested_albums_and_does_not_cross_symlinks(self.tmp_path)

    def test_symlink_targets_and_paths_outside_root_are_refused(self) -> None:
        _case_symlink_targets_and_paths_outside_root_are_refused(self.tmp_path)

    def test_nfo_year_is_used_when_the_cue_has_no_date(self) -> None:
        _case_nfo_year_is_used_when_the_cue_has_no_date(self.tmp_path)

    def test_year_name_shapes_match_ingestion(self) -> None:
        _case_year_name_shapes_match_ingestion()

    def test_year_shapes_that_are_not_years_do_not_create_one(self) -> None:
        _case_year_shapes_that_are_not_years_do_not_create_one(self.tmp_path)

    def test_missing_track_title_uses_the_documented_fallback(self) -> None:
        _case_missing_track_title_uses_the_documented_fallback(self.tmp_path)

    def test_year_can_come_from_the_directory_or_a_parent_when_sidecars_have_none(self) -> None:
        _case_year_can_come_from_the_directory_or_a_parent_when_sidecars_have_none(
            self.tmp_path
        )

    def test_disc_number_can_come_from_a_disc_directory(self) -> None:
        _case_disc_number_can_come_from_a_disc_directory(self.tmp_path)
