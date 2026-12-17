"""Sign reviewed Windows Actions builds locally. No signing secret reaches CI."""
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import zipfile

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

REPO = "ZUENS2020/SideB-Official-Plugins"
TARGETS = {"windows-x86_64"}
NATIVE = set("ncm converter cloudmusic lyrics translation javascript".split())
SCRIPTS = set("local-karaoke find-artist lines-json aggregate-lyrics lrclib track-inspector iris".split())
PREFIX = b"SideB-SBP-1\0"


def check(ok, problem):
    if not ok:
        raise ValueError(problem)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def names(target, source=None):
    scripts = SCRIPTS - {"aggregate-lyrics"} if source == "4c3539bc01be749edf716767d1b05da9ee510873" else {"lrclib", "aggregate-lyrics"}
    return NATIVE | scripts | ({"effects"} if target.startswith("windows") else set())


def body(m):
    return json.dumps(m, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()


def process(data, name, target, source, signer=None):
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        check(sum(f.file_size for f in z.infolist()) <= 128 << 20, name)
        raw = z.read("plugin.json")
        m = json.loads(raw)
        check(m["id"] == name and m["api"] == 1, name)
        expected = {"worker.exe" if target.startswith("windows") else "worker"}
        if name == "effects":
            expected.add("side-b-fx.exe")
        if name in SCRIPTS:
            expected = set() if m["kind"] == "sidecar" else {"main.js"}
        check(sorted(z.namelist()) == sorted(["plugin.json", *expected]), name)
        files = {p: z.read(p) for p in sorted(expected)}
        check(m["files"] == {p: sha(v) for p, v in files.items()}, name)
        if name in SCRIPTS:
            return data
        check(m["platforms"] == [target], name)
        if signer is None:
            sig = m.pop("signature")
            check(m["source_commit"] == source and raw == signed(body(m), sig), name)
            key = Ed25519PublicKey.from_public_bytes(bytes.fromhex(Path("release.pub").read_text()))
            key.verify(bytes.fromhex(sig), PREFIX + body(m))
            return data
        check("signature" not in m and "source_commit" not in m, name)
        m["source_commit"] = source
        payload = body(m)
        manifest = signed(payload, signer.sign(PREFIX + payload).hex())
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as out:
            for path, content in {"plugin.json": manifest, **files}.items():
                info = zipfile.ZipInfo(path, (2026, 1, 1, 0, 0, 0))
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                out.writestr(info, content, compress_type=zipfile.ZIP_DEFLATED)
        return buf.getvalue()


def signed(payload, sig):
    return payload[:-1] + b',"signature":"' + sig.encode() + b'"}'


def publish(source, run):
    from key_store import load
    check(run.isdecimal(), run)
    fields = "headSha,event,headBranch,conclusion,workflowName"
    meta = json.loads(subprocess.check_output(["gh", "run", "view", run, "-R", REPO, "--json", fields]))
    check([meta[k] for k in fields.split(",")] ==
          [source, "push", "main", "success", "Build official plugins"], meta)
    folder = Path("out") / ("download-" + run)
    check(not folder.exists(), "Use a fresh download directory")
    subprocess.run(["gh", "run", "download", run, "-R", REPO, "-D", folder], check=True)
    signer = load()
    bundles, targets = {}, {}
    for path in folder.rglob("build.json"):
        build = json.loads(path.read_bytes())
        t = build["target"]
        check(t in TARGETS and t not in targets and build["source"] == source, path)
        check(set(build["packages"]) == {n+".sbp" for n in names(t)}, t)
        targets[t] = {}
        for filename, digest in build["packages"].items():
            name = filename[:-4]
            data = (path.parent / "Plugins" / filename).read_bytes()
            check(sha(data) == digest, filename)
            result = process(data, name, t, source, signer)
            package = ("portable" if name in SCRIPTS else t) + "/" + filename
            bundles[package] = result
            targets[t][name] = {"path": package, "sha256": sha(bundles[package])}
    check(set(targets) == TARGETS, "Incomplete builds")
    release = Path("releases") / source
    release.mkdir(parents=True)
    for path, data in bundles.items():
        (release/path).parent.mkdir(exist_ok=True)
        (release/path).write_bytes(data)
    receipt = {"source": source, "run": run, "targets": targets}
    (release/"release.json").write_bytes((json.dumps(receipt, sort_keys=True, indent=2)+"\n").encode())


def verify(source):
    root = Path("releases") / source
    r = json.loads((root/"release.json").read_bytes())
    check(r["source"] == source and set(r["targets"]) == TARGETS, source)
    for t, entries in r["targets"].items():
        check(set(entries) == names(t, source), t)
        for name, pin in entries.items():
            check(pin["path"] == ("portable" if name in SCRIPTS else t)+"/"+name+".sbp", name)
            data = (root/pin["path"]).read_bytes()
            check(sha(data) == pin["sha256"], name)
            process(data, name, t, source)
        print(t, len(entries), "verified")


if __name__ == "__main__":
    commit = sys.argv[1]
    check(re.fullmatch("[a-f0-9]{40}", commit), commit)
    if len(sys.argv) == 3:
        publish(commit, sys.argv[2])
    verify(commit)
