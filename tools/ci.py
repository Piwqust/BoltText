"""What GitHub's computers keep between two builds, so that only what has changed is compiled.

    python tools/ci.py key <name>       the name of the cache, for the steps after it
    python tools/ci.py before [target]  after the cache is there: files that have not changed get an old date
    python tools/ci.py after [target]   before the cache is written: which files it was built of

Cargo tells by its date whether a file has changed, and in a fresh checkout every date is of today. So the cache remembers the
content of each file it was built of (git knows it already), and a file with the same content gets a date older than the cache.
Whatever is different, new or gone is compiled again, as at home. The name of the cache says which crates of others are in it and with
which compiler; the version of BoltText itself does not count.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OLD = 1_577_836_800  # the first of January 2020
NOTE = "built-of.json"
# So often a cache may grow out of the one before it. Then it is made anew, without what nobody needs any more.
ROUNDS = 4


def said(*words):
    return subprocess.run(words, cwd=ROOT, capture_output=True, check=True).stdout.decode("utf-8")


def files():
    """Every file git has, with the sum of its content."""
    rows = [row.split("\t", 1) for row in said("git", "-c", "core.quotepath=off", "ls-files", "-s", "-z").split("\0") if row]
    return {path: head.split()[1] for head, path in rows}


def folders(all_):
    """Every folder, with a sum of all that lies in it: a build script may ask for a whole one."""
    inside = {}
    for path, content in sorted(all_.items()):
        for folder in Path(path).parents:
            inside.setdefault(folder.as_posix(), hashlib.sha256()).update(f"{path} {content}\n".encode())
    return {folder: total.hexdigest() for folder, total in inside.items()}


def key(name):
    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    others = [part for part in lock.split("[[package]]") if 'name = "bolttext' not in part]
    vendored = [f"{path} {content}" for path, content in files().items() if path.startswith("vendor/") or path == "Cargo.toml"]
    # The profiles stand in Cargo.toml, beside the version.
    settings = re.sub(r'(?m)^version = .*$', "", (ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    vendored = [row for row in vendored if not row.startswith("Cargo.toml ")]
    total = hashlib.sha256("\n".join([*others, *vendored, settings]).encode()).hexdigest()[:16]
    compiler = hashlib.sha256(said("rustc", "-vV").encode()).hexdigest()[:8]
    start = f"{name}-{compiler}-"
    with open(os.environ.get("GITHUB_OUTPUT", os.devnull), "a", encoding="utf-8") as out:
        out.write(f"start={start}\nkey={start}{total}\n")
    print(f"{start}{total}")


def before(target):
    note = target / NOTE
    if not note.is_file():
        return print("nothing is kept yet")
    kept = json.loads(note.read_text(encoding="utf-8"))
    if kept["rounds"] >= ROUNDS and os.environ.get("EXACT") != "true":
        shutil.rmtree(target)
        return print("the cache has grown for long enough: all of it is compiled anew")
    now = files()
    then = kept["files"]
    same = [path for path, content in now.items() if then.get(path) == content and (ROOT / path).is_file()]
    were = folders(then)
    same += [folder for folder, content in folders(now).items() if were.get(folder) == content]
    for path in same:
        os.utime(ROOT / path, (OLD, OLD))
    print(f"{len(same)} files and folders are as they were, {len(now) - sum(then.get(p) == c for p, c in now.items())} files are not")


def after(target):
    note = target / NOTE
    rounds = json.loads(note.read_text(encoding="utf-8"))["rounds"] if note.is_file() else 0
    for folder in target.rglob("incremental"):
        shutil.rmtree(folder, ignore_errors=True)
    note.write_text(json.dumps({"rounds": rounds + 1, "files": files()}), encoding="utf-8")
    size = sum(file.stat().st_size for file in target.rglob("*") if file.is_file())
    print(f"{size >> 20} MB, round {rounds + 1}")


if __name__ == "__main__":
    what, *more = sys.argv[1:] or [""]
    if what == "key" and more:
        key(more[0])
    elif what in ("before", "after"):
        {"before": before, "after": after}[what](Path(more[0] if more else ROOT / "target").resolve())
    else:
        sys.exit(__doc__)
