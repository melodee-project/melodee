#!/usr/bin/env python3
"""Generate a small synthetic music collection for local ingestion tests.

The fixtures are deterministic, synthetic tones with representative ID3 tags.
No real media, artist or album data is used. Files are written under the
volume's `inbound/` tree so the API ingest job can read them.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

ARTISTS = [
    {
        "artist": "Aurora Field",
        "albumartist": "Aurora Field",
        "album": "Northern Signals",
        "year": "2024",
        "genre": "Ambient",
        "tracks": [
            ("Polar Drift", 1, 220.0),
            ("Glass Horizon", 2, 261.63),
            ("Slow Meridian", 3, 329.63),
        ],
    },
    {
        "artist": "Kite Ensemble",
        "albumartist": "Kite Ensemble",
        "album": "Paper Engines",
        "year": "2023",
        "genre": "Post-Rock",
        "tracks": [
            ("Harbour Lights", 1, 196.0),
            ("Trestle", 2, 246.94),
            ("Long Way Down", 3, 293.66),
        ],
    },
]


def ffmpeg(*args: str) -> None:
    subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", *args], check=True)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, help="destination inside the volume inbound tree")
    parser.add_argument("--duration", type=int, default=6,
                        help="track duration in seconds (qualification uses a playable >30s fixture)")
    parser.add_argument("--extra", type=int, default=0,
                        help="additional unique synthetic albums (auto-ingest drop demonstrations)")
    args = parser.parse_args()
    root = Path(args.out)
    root.mkdir(parents=True, exist_ok=True)

    artists = list(ARTISTS)
    genres = ["Ambient", "Post-Rock", "Electronic", "Folk"]
    for index in range(1, max(args.extra, 0) + 1):
        artists.append({
            "artist": f"Demo Artist {index:02d}",
            "albumartist": f"Demo Artist {index:02d}",
            "album": f"Demo Volume {index:02d}",
            "year": f"{2020 + (index % 6)}",
            "genre": genres[index % len(genres)],
            "tracks": [
                (f"Demo Track {index:02d}-{letter}", number,
                 150.0 + 17.0 * index + 11.0 * number)
                for number, letter in ((1, "a"), (2, "b"), (3, "c"))
            ],
        })

    manifest = {"generatedAt": None, "albums": []}
    for artist in artists:
        album_dir = root / f"{artist['artist']} - {artist['album']}"
        album_dir.mkdir(parents=True, exist_ok=True)
        # A square folder cover in the album directory.
        ffmpeg("-f", "lavfi", "-i", "color=c=0x1f3a5f:s=600x600:d=1", "-frames:v", "1", str(album_dir / "cover.jpg"))
        tracks = []
        for title, number, frequency in artist["tracks"]:
            target = album_dir / f"{number:02d} - {title}.mp3"
            ffmpeg(
                "-f", "lavfi", "-i", f"sine=frequency={frequency}:duration={args.duration}",
                "-metadata", f"title={title}",
                "-metadata", f"artist={artist['artist']}",
                "-metadata", f"album_artist={artist['albumartist']}",
                "-metadata", f"album={artist['album']}",
                "-metadata", f"track={number}",
                "-metadata", f"date={artist['year']}",
                "-metadata", f"genre={artist['genre']}",
                "-c:a", "libmp3lame", "-b:a", "192k", "-ar", "44100",
                str(target),
            )
            tracks.append({"title": title, "file": str(target.relative_to(root)), "track": number})
        manifest["albums"].append({
            "artist": artist["artist"],
            "album": artist["album"],
            "year": artist["year"],
            "directory": str(album_dir.relative_to(root)),
            "tracks": tracks,
        })

    # A byte-identical copy of one album exercises duplicate detection on repeat
    # ingestion from a different source path.
    duplicate = root / "duplicates" / "Northern Signals copy"
    duplicate.mkdir(parents=True, exist_ok=True)
    source = root / "Aurora Field - Northern Signals"
    for item in source.iterdir():
        (duplicate / item.name).write_bytes(item.read_bytes())

    manifest_path = root / "fixtures-manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {sum(len(album['tracks']) for album in manifest['albums'])} synthetic tracks under {root}")
    print(f"manifest: {manifest_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
