"""The whole way of an update on this computer (Windows), as a person has it, and nobody sees anything of it: a BoltText is
installed into a folder that stands for the computer, finds a newer one on a server of this script, fetches it, its button is
pressed, and the newer one takes its place with the text that was not saved.

    python tools/update_test.py [--keep] [--work <folder>]

It builds the program twice with a key made for this check (`BOLTTEXT_BUILD_CHECK_KEY`), the second time as 9.9.9. Such a build is
never for anybody: it listens to a server on this computer. Then it gives out a file that was changed on its way, which has to be
refused. The first time it takes some minutes, for the builds. Needs openssl, which comes with Git.

A release goes the same way with its own files, before anybody can see them (.github/workflows/release.yml):

    python tools/update_test.py --older older.exe                  an installer of the same program that says it is 0.0.1
    python tools/update_test.py --from older.exe --files <folder>  that one updates itself with bolttext-setup.exe and
                                                                   bolttext-update.json, signed with the real key
"""
import argparse
import base64
import functools
import hashlib
import http.server
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NEXT, OLDER = "9.9.9", "0.0.1"
QUIET = dict(creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))


def run(*words, **more):
    done = subprocess.run([str(word) for word in words], **QUIET, **more)
    if done.returncode:
        sys.exit(f"{Path(str(words[0])).name} ended with {done.returncode}")
    return done


def openssl():
    git = shutil.which("git")
    places = [shutil.which("openssl"), *(Path(git).parents[n] / "mingw64/bin/openssl.exe" for n in (0, 1) if git)]
    return next((str(place) for place in places if place and Path(place).is_file()), None) or sys.exit("openssl is missing")


def key(work):
    """The private key of this check, and the public half as the program has it."""
    file = work / "check.key"
    if not file.is_file():
        run(openssl(), "genpkey", "-algorithm", "ed25519", "-outform", "DER", "-out", file)
    public = run(openssl(), "pkey", "-inform", "DER", "-in", file, "-pubout", "-outform", "DER", stdout=subprocess.PIPE).stdout
    return file, base64.b64encode(public[-32:]).decode()


def build(work, public, version, target=None, profile="local"):
    """The installer of this version."""
    target = target or work / "target"
    env = dict(os.environ, BOLTTEXT_BUILD_CHECK_KEY=public, CARGO_TARGET_DIR=str(target))
    if version in (NEXT, OLDER):
        env["BOLTTEXT_BUILD_VERSION"] = version
    run("cargo", "build", "--locked", "--profile", profile, "-p", "bolttext", "-p", "bolttext-setup", "--bins", cwd=ROOT, env=env)
    made, files = target / ("debug" if profile == "dev" else profile), work / f"files-{version}"
    files.mkdir(exist_ok=True)
    shutil.copy(made / "bolttext.exe", files / "BoltText.exe")
    shutil.copy(ROOT / "packaging/windows/types.txt", files)
    shutil.copy(ROOT / "LICENSE", files / "LICENSE.txt")
    shutil.copy(ROOT / "THIRD-PARTY-NOTICES.md", files)
    setup = work / f"setup-{version}.exe"
    run(made / "bolttext-pack.exe", "--setup", made / "bolttext-setup.exe", "--out", setup, "--version", version, "--level", 3,
        *(files / name for name in ("BoltText.exe", "types.txt", "LICENSE.txt", "THIRD-PARTY-NOTICES.md")), stdout=subprocess.DEVNULL)
    return setup


def release(work, private, setup):
    """Lays the installer out as GitHub does, and signs it as the release workflow does."""
    pages, body = work / "pages", setup.read_bytes()
    pack = dict(file="bolttext-setup.exe", size=len(body), sha256=hashlib.sha256(body).hexdigest())
    files = {name: pack for name in ("windows-x64", "windows-arm64")}
    manifest = json.dumps(dict(product="bolttext", version=NEXT, published=1, files=files))
    (work / "text").write_bytes(b"bolttext-update-v1\n" + manifest.encode())
    run(openssl(), "pkeyutl", "-sign", "-inkey", private, "-keyform", "DER", "-rawin", "-in", work / "text", "-out", work / "signature")
    signature = base64.b64encode((work / "signature").read_bytes()).decode()
    latest, there = pages / "releases/latest/download", pages / f"releases/download/v{NEXT}"
    for folder in (latest, there):
        folder.mkdir(parents=True, exist_ok=True)
    (latest / "bolttext-update.json").write_text(json.dumps(dict(manifest=manifest, signature=signature)), encoding="utf-8")
    (there / "bolttext-setup.exe").write_bytes(body)
    return pages, there / "bolttext-setup.exe"


def serve(pages):
    asked = []

    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *words):
            asked.append(f"{self.path}  {self.headers.get('User-Agent')}")

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(pages)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_address[1]}", asked


def wait(what, done, longest=60):
    end = time.monotonic() + longest
    while time.monotonic() < end:
        if found := done():
            return found
        time.sleep(0.05)
    sys.exit(f"not in time: {what}")


def programs(exe):
    """The numbers of the processes of this very file."""
    script = f"Get-Process BoltText -ErrorAction SilentlyContinue | Where-Object Path -eq '{exe}' | ForEach-Object Id"
    return [int(n) for n in subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True, text=True, **QUIET).stdout.split()]


def install(work, setup, name):
    box = work / name
    shutil.rmtree(box, ignore_errors=True)
    run(setup, "--quiet", "--root", box, stdout=subprocess.DEVNULL)
    exe = next(box.rglob("BoltText.exe"), None) or sys.exit("it is not installed")
    data = box / "data"
    data.mkdir()
    return box, exe, data


def begin(base, box, exe, data, steps):
    (box / "steps.txt").write_text(steps, encoding="utf-8")
    env = dict(os.environ, BOLTTEXT_UPDATE_BASE=base, BOLTTEXT_UPDATE_ROOT=str(box))
    out = open(box / "said.txt", "w", encoding="utf-8")
    return subprocess.Popen([exe, "--offscreen", "--data", data, "--do", box / "steps.txt"], env=env, stdout=out, stderr=out, **QUIET)


STEPS = "size 912 760\nwait 500\ndo bolttext::New\nwait 300\ntype not saved yet\nwait 300\ndo bolttext::CheckForUpdates\n"


def real(work, older, files):
    """An installed copy takes the files of a release as they are."""
    signed = json.loads((files / "bolttext-update.json").read_text(encoding="utf-8"))
    version = json.loads(signed["manifest"])["version"]
    pages = work / "real-pages"
    shutil.rmtree(pages, ignore_errors=True)
    latest, there = pages / "releases/latest/download", pages / f"releases/download/v{version}"
    for folder, name in ((latest, "bolttext-update.json"), (there, "bolttext-setup.exe")):
        folder.mkdir(parents=True)
        shutil.copy(files / name, folder)
    base, asked = serve(pages)
    box, exe, data = install(work, older, "real")
    try:
        old = begin(base, box, exe, data, STEPS + "wait 15000\noffer press\nwait 60000\n")
        wait("it has fetched the new version", lambda: (data / "updates/bolttext-update.json").is_file())
        print("found and fetched:", *asked, sep="\n  ")
        old.wait(90)
        print("the old one has made way")
        [new] = wait("one program runs", lambda: found if len(found := programs(exe)) == 1 else None)
        said = subprocess.run([exe, "--version"], capture_output=True, text=True, **QUIET).stdout.split("\n")[0].strip()
        time.sleep(3)
        drafts = [file.read_text(encoding="utf-8") for file in (data / "drafts").glob("*.txt")]
        print(f"{said}, process {new}, drafts {drafts}")
        if new not in programs(exe):
            sys.exit("the new one has not stayed")
        subprocess.run([exe, "--data", data, "--quit"], **QUIET)
        wait("it has ended", lambda: not programs(exe))
        if said != f"BoltText {version}" or drafts != ["not saved yet"]:
            sys.exit("that is not what was there before")
    finally:
        for running in programs(exe):
            subprocess.run(["taskkill", "/F", "/PID", str(running)], capture_output=True, **QUIET)
    print(f"An installed copy takes {version}.")


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--work", type=Path, default=ROOT / "target/update-test")
    ask.add_argument("--keep", action="store_true", help="the installers of the last time are taken as they are")
    ask.add_argument("--older", type=Path, help="only makes this installer, for --from")
    ask.add_argument("--from", type=Path, dest="older_one", help="the installer that --older has made")
    ask.add_argument("--files", type=Path, help="the folder with the files of a release")
    given = ask.parse_args()
    work = given.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    if given.older:
        public = (ROOT / "crates/update/public.key").read_text(encoding="utf-8").strip()
        target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
        return shutil.copy(build(work, public, OLDER, target, "dev"), given.older)
    if given.older_one:
        return real(work, given.older_one.resolve(), given.files.resolve())
    private, public = key(work)
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
    setups = [work / f"setup-{v}.exe" for v in (version, NEXT)]
    if not (given.keep and all(setup.is_file() for setup in setups)):
        setups = [build(work, public, v) for v in (version, NEXT)]
    pages, lies_there = release(work, private, setups[1])
    base, asked = serve(pages)
    whole = lies_there.read_bytes()
    try:
        box, exe, data = install(work, setups[0], "good")
        updates = data / "updates"
        old = begin(base, box, exe, data, STEPS + "wait 6000\noffer press\nwait 60000\n")
        wait("it has fetched the new version", lambda: (updates / "bolttext-update.json").is_file())
        print("found and fetched:", *asked, sep="\n  ")
        old.wait(60)
        print("the old one has made way")
        [new] = wait("one program runs", lambda: programs(exe) if len(programs(exe)) == 1 else None)
        said = subprocess.run([exe, "--version"], capture_output=True, text=True, **QUIET).stdout.strip()
        drafts = [file.read_text(encoding="utf-8") for file in (data / "drafts").glob("*.txt")]
        wait("it has read what became of it", lambda: not (updates / "result").exists())
        state = wait("nothing is pending", lambda: (s := json.loads((updates / "state.json").read_text())) and not s["pending"] and s)
        print(f"{said}, process {new}, drafts {drafts}, state {state}")
        subprocess.run([exe, "--data", data, "--quit"], **QUIET)
        wait("it has ended", lambda: not programs(exe))
        if NEXT not in said or drafts != ["not saved yet"]:
            sys.exit("that is not what was there before")

        # One byte is another one.
        lies_there.write_bytes(whole[:-9] + bytes([whole[-9] ^ 1]) + whole[-8:])
        box, exe, data = install(work, setups[0], "forged")
        updates, before = data / "updates", len(asked)
        old = begin(base, box, exe, data, "size 912 760\nwait 500\ndo bolttext::CheckForUpdates\nwait 60000\n")
        wait("it has asked for the changed file", lambda: len(asked) >= before + 2)
        wait("it has thrown it away", lambda: not list(updates.glob("*setup*")))
        time.sleep(1)
        if (updates / "bolttext-update.json").exists() or list(updates.glob("*setup*")):
            sys.exit("a changed file was taken")
        old.kill()
        print("a file that was changed on its way was refused")
    finally:
        lies_there.write_bytes(whole)
        for running in {n for name in ("good", "forged") for left in (work / name).rglob("BoltText.exe") for n in programs(left)}:
            subprocess.run(["taskkill", "/F", "/PID", str(running)], capture_output=True, **QUIET)
    print("The whole way works.")


if __name__ == "__main__":
    main()
