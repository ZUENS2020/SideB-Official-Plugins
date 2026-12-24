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
from bundles import MOUNTS, NATIVE, PORTABLE, SCRIPTS, UI

REPO = "ZUENS2020/SideB-Official-Plugins"
TARGETS = {"windows-x86_64"}
ARCHIVED = {"aggregate-lyrics"}
PREFIX = b"SideB-SBP-2\0"


def check(ok, problem):
    if not ok:
        raise ValueError(problem)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def names(target):
    return set(NATIVE) | PORTABLE | ({"effects"} if target.startswith("windows") else set())


def body(m):
    return json.dumps(m, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()


def process(data, name, target, source, signer=None):
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        check(sum(f.file_size for f in z.infolist()) <= 128 << 20, name)
        raw = z.read("plugin.json")
        m = json.loads(raw)
        check(m["id"] == name and m["api"] == 2, name)
        expected = {"worker.exe" if target.startswith("windows") else "worker"}
        if name == "effects":
            expected.add("side-b-fx.exe")
        if name in PORTABLE | ARCHIVED:
            expected = set() if m["kind"] == "sidecar" or m.get("declarative") else {"main.js"}
        check(sorted(z.namelist()) == sorted(["plugin.json", *expected]), name)
        files = {p: z.read(p) for p in sorted(expected)}
        check(m["files"] == {p: sha(v) for p, v in files.items()}, name)
        if name in PORTABLE | ARCHIVED:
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


def candidates(source, run):
    check(run.isdecimal(), run)
    fields = "headSha,event,headBranch,conclusion,workflowName"
    meta = json.loads(subprocess.check_output(["gh", "run", "view", run, "-R", REPO, "--json", fields]))
    check([meta[k] for k in fields.split(",")] ==
          [source, "push", "main", "success", "Build official plugins"], meta)
    folder = Path("out") / ("download-" + run)
    check(not folder.exists(), "Use a fresh download directory")
    subprocess.run(["gh", "run", "download", run, "-R", REPO, "-D", folder], check=True)
    targets = {}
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
            targets[t][name] = data
    check(set(targets) == TARGETS, "Incomplete builds")
    return targets


def publish_scripts(source, run, *, include_engine=False, engine_revision=None):
    """Release both scripts, optionally with the engine, or a fixed engine revision."""
    builds = candidates(source, run)
    results = {}
    target = "windows-x86_64"
    if engine_revision is not None:
        check(not include_engine and 1 < engine_revision < 2**32, "Invalid engine revision")
        selected = {"javascript"}
    else:
        selected = SCRIPTS | ({"javascript"} if include_engine else set())
    for name in sorted(selected):
        data = builds[target][name]
        native = name == "javascript"
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            def reviewed(path):
                folder = "native" if native else "sdk"
                return subprocess.check_output(["git", "show", f"{source}:{folder}/{name}/{path}"])
            m = json.loads(z.read("plugin.json"))
            expected = json.loads(reviewed("plugin.json"))
            if native:
                expected["platforms"] = [target]
            else:
                check(z.read("main.js") == reviewed("main.js"), name)
            check({k: v for k, v in m.items() if k != "files"} == expected, name)
        check(re.fullmatch(r"\d+\.\d+\.\d+", m["version"]), name)
        suffix = f"-r{engine_revision}" if engine_revision else ""
        dest = Path("plugins") / name / (m["version"] + suffix)
        if engine_revision:
            previous = "" if engine_revision == 2 else f"-r{engine_revision - 1}"
            check((dest.parent / (m["version"] + previous) / "build.json").is_file(),
                  "Missing previous engine receipt")
        check(not dest.exists(), f"Already published: {dest}")
        if native:
            from key_store import load
            data = process(data, name, target, source, load())
        process(data, name, target, source)
        results[dest] = (name, data)
    for dest, (name, data) in results.items():
        dest.mkdir(parents=True)
        (dest / (name + ".sbp")).write_bytes(data)
        receipt = {"source": source, "run": run, "sha256": sha(data)}
        (dest / "build.json").write_bytes((json.dumps(receipt, indent=2)+"\n").encode())
        print(dest, receipt["sha256"])


def publish(source, run):
    from key_store import load
    builds = candidates(source, run)
    signer = load()
    bundles, targets = {}, {}
    for t, files in builds.items():
        targets[t] = {}
        for name, data in files.items():
            filename = name + ".sbp"
            result = process(data, name, t, source, signer)
            package = ("portable" if name in PORTABLE else t) + "/" + filename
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
        archive = names(t) - {"netease-lyrics"} | ARCHIVED
        check(set(entries) in (names(t), archive, archive - UI, archive - UI - MOUNTS), t)
        for name, pin in entries.items():
            check(pin["path"] == ("portable" if name in PORTABLE | ARCHIVED else t)+"/"+name+".sbp", name)
            data = (root/pin["path"]).read_bytes()
            check(sha(data) == pin["sha256"], name)
            process(data, name, t, source)
        print(t, len(entries), "verified")


if __name__ == "__main__":
    commit = sys.argv[1]
    check(re.fullmatch("[a-f0-9]{40}", commit), commit)
    if len(sys.argv) == 4 and sys.argv[3] in ("--scripts", "--lyrics"):
        publish_scripts(commit, sys.argv[2], include_engine=sys.argv[3] == "--lyrics")
        sys.exit(0)
    if len(sys.argv) == 5 and sys.argv[3] == "--engine-revision":
        publish_scripts(commit, sys.argv[2], engine_revision=int(sys.argv[4]))
        sys.exit(0)
    check(len(sys.argv) in (2, 3), "Usage: publish.py COMMIT [RUN [--scripts|--lyrics|--engine-revision N]]")
    if len(sys.argv) == 3:
        publish(commit, sys.argv[2])
    verify(commit)
