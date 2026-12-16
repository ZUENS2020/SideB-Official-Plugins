"""Build optional .sbp packages and a separate, offline release catalog."""

import argparse
import hashlib
import json
import platform
import shutil
import stat
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
NATIVE = {
    "ncm": "sideb-ncm",
    "converter": "sideb-converter",
    "lyrics": "sideb-lyrics",
    "cloudmusic": "sideb-cloudmusic",
    "translation": "sideb-translation",
    "javascript": "sideb-javascript",
}


def host_target():
    os_name = {"Darwin": "macos", "Linux": "linux", "Windows": "windows"}[
        platform.system()
    ]
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(
        platform.machine().lower(), platform.machine().lower()
    )
    return f"{os_name}-{arch}"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def entry(z, name, data):
    info = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
    info.external_attr = (stat.S_IFREG | 0o644) << 16
    z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=5)


def packages(release, root, target, sandbox=True):
    win = target.startswith("windows-")
    suffix = ".exe" if win else ""
    worker = "worker" + suffix
    out = root / "Plugins"
    out.mkdir(parents=True, exist_ok=True)
    catalog = []
    files = []

    def add(folder, data):
        manifest = json.loads(
            (HERE / folder / "plugin.json").read_text(encoding="utf-8")
        )
        if data:
            manifest.update(
                platforms=[target],
                files={name: sha(file.read_bytes()) for name, file in data.items()},
            )
        raw = json.dumps(
            manifest, sort_keys=True, ensure_ascii=False, separators=(",", ":")
        ).encode()
        if data:
            catalog.append(sha(raw))
        path = out / (manifest["id"] + ".sbp")
        with zipfile.ZipFile(path, "w") as z:
            entry(z, "plugin.json", raw)
            for name, file in sorted(data.items()):
                entry(z, name, file.read_bytes())
        with zipfile.ZipFile(path) as z:
            assert not z.testzip()
        files.append(path)

    for addon, binary in NATIVE.items():
        add("native/" + addon, {worker: release / (binary + suffix)})
    if target == "windows-x86_64" and sandbox:
        helper = release / "side-b-worker.exe"
        add(
            "sandbox/effects",
            {worker: helper, "side-b-fx.exe": release / "side-b-fx.exe"},
        )
    import sys

    import subprocess
    meta=json.loads(subprocess.check_output(["cargo","metadata","--format-version","1","--locked","--filter-platform",subprocess.check_output(["rustc","-vV"],text=True).split("host: ")[1].splitlines()[0]]))
    api=next(p for p in meta["packages"] if p["name"]=="lyric-api")
    sys.path.insert(0, str(Path(api["manifest_path"]).parents[2] / "sdk"))
    from pack import package

    for project in ("sidecar", "artist", "lined", "lrclib", "track-inspector", "iris"):
        folder = HERE / "sdk" / project
        meta = json.loads((folder / "plugin.json").read_text(encoding="utf-8"))
        files.append(package(folder, out / (meta["id"] + ".sbp")))
    (root / "sideb.catalog.json").write_text(
        json.dumps(sorted(catalog)) + "\n", encoding="utf-8"
    )
    return files



if __name__ == "__main__":
    import subprocess
    target = host_target()
    release = HERE / "target/release"
    root = HERE / "out" / target
    if target.startswith("macos-"):
        for binary in NATIVE.values():
            subprocess.run(["codesign", "-f", "-s", "-", str(release/binary)], check=True)
    files = packages(release, root, target)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    receipt = {"source": commit, "target": target, "packages": {p.name: sha(p.read_bytes()) for p in files}}
    (root/"build.json").write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf8")
    print(target, len(files), "packages", commit)
