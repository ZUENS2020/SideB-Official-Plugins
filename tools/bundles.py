"""Build optional .sbp packages and a separate, offline release catalog."""

import argparse
import hashlib
import json
import platform
import shutil
import stat
import subprocess
import sys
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
MOUNTS = {"folder-mount", "favorites-first"}
UI = {"night-mode", "quick-controls"}
SCRIPTS = {"lrclib", "netease-lyrics"}
PORTABLE = MOUNTS | UI | SCRIPTS


def portable_packages(out, sdk):
    """One allowlist for builders and reviewers. Examples belong in the SDK."""
    sys.path.insert(0, str(sdk))
    from pack import package
    from protocol_v2 import validate
    projects = {p.parent.name for p in (HERE / "sdk").glob("*/plugin.json")}
    if projects != PORTABLE:
        raise ValueError(f"Unregistered or missing projects: {projects ^ PORTABLE}")
    for project in sorted(PORTABLE):
        folder = HERE / "sdk" / project
        meta = json.loads((folder / "plugin.json").read_bytes())
        if meta["id"] != project or (folder / "main.js").exists() != (project in SCRIPTS):
            raise ValueError(f"Invalid portable project: {project}")
        path = out / (project + ".sbp")
        if project in SCRIPTS:
            yield package(folder, path)
            continue
        if not meta.get("declarative"):
            raise ValueError(f"Expected a declaration: {project}")
        validate(meta, packed=False)
        # Preserve identical content hashes for existing data-only packages.
        meta["files"] = {}
        raw = json.dumps(meta, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()
        with zipfile.ZipFile(path, "w") as z:
            entry(z, "plugin.json", raw)
        yield path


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


def sdk_source():
    """Resolve the exact SDK pinned by the native workspace."""
    toolchain = subprocess.check_output(["rustc", "-vV"], text=True)
    host = next(line.removeprefix("host: ") for line in toolchain.splitlines() if line.startswith("host: "))
    meta = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host],
        cwd=HERE,
    )
    api = next(p for p in json.loads(meta)["packages"] if p["name"] == "lyric-api")
    return Path(api["manifest_path"]).parents[2] / "sdk"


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
        if manifest["id"] != Path(folder).name or not data:
            raise ValueError(f"Invalid native project: {folder}")
        manifest.update(
            platforms=[target],
            files={name: sha(file.read_bytes()) for name, file in data.items()},
        )
        raw = json.dumps(
            manifest, sort_keys=True, ensure_ascii=False, separators=(",", ":")
        ).encode()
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
    files.extend(portable_packages(out, sdk_source()))
    (root / "sideb.catalog.json").write_text(
        json.dumps(sorted(catalog)) + "\n", encoding="utf-8"
    )
    return files



if __name__ == "__main__":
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
