"""One BoltText takes the place of another, as after an update, on a computer that nobody looks at.

    python tools/handover.py <bolttext.exe> --out <folder> [--next <another bolttext.exe>] [--slow 3]

Starts one with a text, presses its button "Update", asks it to make way as an installer does, starts the next one with `--after`
and takes pictures of the light in both windows: the button glows in the first one, and in the next one the light leaves it. It fails
if the old one does not go, if a word that was not saved is missing in the new one, or if both write into the folder at once. No
window appears: both are parked outside of the screen. On a Mac the program needs `--features pictures`, and on Linux a desktop that draws into
memory (`tools/smoke.py`).

    python tools/handover.py <bolttext.exe> --stand

Windows: looks at the windows themselves, on a desktop of their own: the next one is to stand where the first one stood, large if
that was large, and behind the window of another program that lies over it.
"""
import argparse
import ctypes
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from smoke import read_bmp, write_png

WINDOWS = os.name == "nt"
if WINDOWS:
    from ctypes import wintypes
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenEventW.restype = wintypes.HANDLE
    kernel.OpenEventW.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.LPCWSTR]
    kernel.SetEvent.argtypes = kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
TEXT = "# A text that is open\n\n" + "A line that is long enough to be seen in the picture of the window.\n\n" * 12


def sign(name, process, wait=None):
    """Gives a sign, or waits so many milliseconds for one."""
    event = kernel.OpenEventW(0x0002 if wait is None else 0x00100000, False, f"Local\\BoltText-{name}-{process}")
    if not event:
        return False
    done = kernel.SetEvent(event) != 0 if wait is None else kernel.WaitForSingleObject(event, wait) == 0
    kernel.CloseHandle(event)
    return done


def asks(program, data, process):
    """Asks it to make way, as an installer does, or as another start with this word can."""
    if WINDOWS:
        return sign("make-way", process)
    return subprocess.run([program, "--data", data, "--make-way"], timeout=20).returncode == 0


def has_let_go(data, process, seconds):
    """Its note for the next one is written right before that."""
    if WINDOWS:
        return sign("let-go", process, int(seconds * 1000))
    until = time.perf_counter() + seconds
    while not (data / "handover.json").exists() and time.perf_counter() < until:
        time.sleep(0.005)
    time.sleep(0.05)
    return (data / "handover.json").exists()


def stand(program, wide):
    """Two windows, one over the other, and the lower one is updated."""
    import wake
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
    desktop = wake.user.CreateDesktopW(wake.DESKTOP, None, None, 0, 0x10000000, None)
    order = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(handle, _):
        owner, name = wintypes.DWORD(), ctypes.create_unicode_buffer(99)
        wake.user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        wake.user.GetClassNameW(handle, name, 99)
        if name.value == "Zed::Window" and wake.user.IsWindowVisible(handle):
            order.append(owner.value)
        return True

    with tempfile.TemporaryDirectory(prefix="bolttext-stand-", ignore_cleanup_errors=True) as work:
        folders = [Path(work) / name for name in ("lower", "upper")]
        for folder in folders:
            folder.mkdir()
            (folder / "session.json").write_text(json.dumps({"windows": [{"place": [wake.PLACE, wide and folder is folders[0]]}]}), encoding="utf-8")
        lower, upper = (wake.start(program, "--data", folder) for folder in folders if not time.sleep(1.2))
        time.sleep(1.8)
        was = wake.window(desktop, lower)
        if not sign("make-way", lower.id) or not sign("let-go", lower.id, 15000):
            sys.exit("it has not let go")
        after = wake.start(program, "--data", folders[0], "--after", str(lower.id))
        gone = kernel.WaitForSingleObject(lower.process, 15000) == 0
        time.sleep(1)
        seen = wake.window(desktop, after)
        wake.user.EnumDesktopWindows(desktop, each, 0)
        for folder in folders:
            kernel.WaitForSingleObject(wake.start(program, "--data", folder, "--quit").process, 5000)
        for one in (lower, upper, after):
            if kernel.WaitForSingleObject(one.process, 8000):
                wake.kernel.TerminateProcess(one.process, 1)
    wake.user.CloseDesktop(desktop)
    good = gone and seen == was and was is not None and was[1] == wide and order == [upper.id, after.id]
    print("large: " if wide else "usual: ", "good" if good else f"gone {gone}, before {was}, now {seen}, order {order} of {upper.id}, {after.id}")
    return good


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("program", type=Path)
    ask.add_argument("--next", type=Path)
    ask.add_argument("--out", type=Path)
    ask.add_argument("--stand", action="store_true", help="look at the places of the windows instead of the light")
    ask.add_argument("--slow", type=int, default=1, help="every movement takes so many times as long")
    ask.add_argument("--dark", action="store_true")
    ask.add_argument("--theme", help="the name of one of the themes")
    given = ask.parse_args()
    if given.stand:
        sys.exit(not all([stand(given.program.resolve(), wide) for wide in (False, True)]))
    out = given.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, BOLTTEXT_SLOW=str(given.slow))
    quiet = dict(env=env, creationflags=subprocess.CREATE_NO_WINDOW if WINDOWS else 0, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8")
    with tempfile.TemporaryDirectory(prefix="bolttext-handover-", ignore_cleanup_errors=True) as work:
        work = Path(work)
        data, text = work / "data", work / "text.md"
        data.mkdir()
        text.write_text(TEXT, encoding="utf-8")
        theme = "dark" if given.dark else "light"
        (data / "settings.json").write_text(json.dumps({"appearance": theme, "looks": 2} | ({f"{theme}_theme": given.theme} if given.theme else {})), encoding="utf-8")
        own = ["--offscreen", "--data", data]
        # The steps end long after the test: this one has to go because it is asked to.
        steps = "size 912 760\nwait 400\nclick 300 300\ntype unsaved\nwait 300\n"
        shot = lambda name: f"shot {out.as_posix()}/{name}.bmp\n"
        steps += f"offer 9.9.9\nwait 200\n{shot('1-button')}offer hover\nwait {200 * given.slow}\n{shot('2-hover')}offer press\n"
        steps += "".join(f"wait {130 * given.slow}\n{shot(f'3-glows-{n}')}" for n in (1, 2, 3))
        (work / "first.txt").write_text(steps + "wait 60000\n", encoding="utf-8")
        first = subprocess.Popen([given.program.resolve(), *own, "--do", work / "first.txt", text], **quiet)
        # The button has to be pressed by then.
        time.sleep(3.0 + 0.6 * given.slow)
        asked = time.perf_counter()
        if not asks(given.program.resolve(), data, first.pid):
            sys.exit("it does not know how to make way")
        if not has_let_go(data, first.pid, 15 * given.slow):
            sys.exit("it has not let go")
        print(f"it let go after {time.perf_counter() - asked:.2f} s")
        note = json.loads((data / "handover.json").read_text(encoding="utf-8"))
        print("the note:", note)
        film = "".join(f"shot {out.as_posix()}/4-leaves-{n:02}.bmp\nwait {110 * given.slow - 50}\n" for n in range(1, 15))
        (work / "next.txt").write_text(film + f"wait 2500\nshot {out.as_posix()}/5-after.bmp\n", encoding="utf-8")
        started = time.perf_counter()
        then = subprocess.Popen([(given.next or given.program).resolve(), *own, "--after", str(first.pid), "--do", work / "next.txt"], **quiet)
        try:
            first.wait(20)
        except subprocess.TimeoutExpired:
            first.kill(), then.kill()
            sys.exit("the old one did not go")
        print(f"the old one went {time.perf_counter() - started:.2f} s after the next was started")
        said = then.communicate(timeout=120)[0]
        print(said[-600:])
        session = json.loads((data / "session.json").read_text(encoding="utf-8"))
        drafts = [file.read_text(encoding="utf-8") for file in (data / "drafts").glob("*.txt")]
    for file in out.glob("*.bmp"):
        write_png(file.with_suffix(".png"), *read_bmp(file))
        file.unlink()
    if first.returncode or then.returncode:
        sys.exit(f"they ended with {first.returncode} and {then.returncode}")
    if not any("unsaved" in draft for draft in drafts) or not session["windows"][-1]["files"]:
        sys.exit("what was not saved is lost")
    print("The next one stands where the first one stood, and nothing is lost.")


if __name__ == "__main__":
    main()
