"""Explicit network smoke test using only the public LRCLIB documentation example.
No profile, song names from the machine, cache or persistent permissions involved.
"""

import argparse
import json
import os
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def call(exe, grants):
    request = {
        "source": (root / "sdk/lrclib/main.js").read_text(encoding="utf-8"),
        "grants": grants,
        "input": {
            "api": 2, "protocol": 2, "sourceId": "lrclib", "operation": "lyrics.fetch",
            "track": {
                "artist": "Borislav Slavov",
                "title": "I Want to Live",
                "album": "Baldur's Gate 3 (Original Game Soundtrack)",
                "seconds": 233,
            },
        },
    }
    raw = subprocess.check_output(
        [exe, "provider"], input=json.dumps(request).encode(), timeout=13
    )
    return json.loads(raw)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--online", action="store_true")
    parser.add_argument("--bin", type=Path, default=root / "target/release")
    args = parser.parse_args()
    exe = args.bin / ("sideb-javascript.exe" if os.name == "nt" else "sideb-javascript")
    assert "授权" in call(exe, [])["message"]
    print("No grant: blocked")
    if args.online:
        doc = call(exe, ["lrclib.net"])
        if "sheet" not in doc:
            raise RuntimeError(
                doc.get("message") or ("no record" if doc.get("missing") else "backoff")
            )
        assert not doc["sheet"]["plain"] and len(doc["sheet"]["cues"]) > 1
        print("Public documentation example, synced rows:", len(doc["sheet"]["cues"]))
