"""Whether the window comes up where it was, also when BoltText has only waited until then (`--ready`). Windows only.

    python tools/wake.py <BoltText.exe>

The program runs on a desktop of Windows of its own, so its window is really shown and still nobody sees it.
"""
import ctypes
import json
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes as w
from pathlib import Path

DESKTOP = "bolttext-check"
PLACE = [120.0, 90.0, 700.0, 500.0]

user = ctypes.WinDLL("user32", use_last_error=True)
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user.CreateDesktopW.restype = w.HANDLE
user.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, w.LPVOID, w.DWORD, w.DWORD, w.LPVOID]
user.EnumDesktopWindows.argtypes = [w.HANDLE, w.LPVOID, w.LPARAM]
user.CloseDesktop.argtypes = [w.HANDLE]


class Startup(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR)]
    _fields_ += [(name, w.DWORD) for name in ("x", "y", "width", "height", "columns", "rows", "fill", "flags")]
    _fields_ += [("show", w.WORD), ("more", w.WORD), ("data", w.LPVOID), ("input", w.HANDLE), ("output", w.HANDLE), ("error", w.HANDLE)]


class Process(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("id", w.DWORD), ("thread_id", w.DWORD)]


def start(*words):
    """Starts a program on that desktop, without a console window."""
    startup, process = Startup(desktop=DESKTOP), Process()
    startup.size = ctypes.sizeof(Startup)
    line = ctypes.create_unicode_buffer(subprocess.list2cmdline(map(str, words)))
    if not kernel.CreateProcessW(None, line, None, None, False, 0x08000000, None, None, ctypes.byref(startup), ctypes.byref(process)):
        raise ctypes.WinError(ctypes.get_last_error())
    return process


def window(desktop, process):
    """Whether the window is seen, whether it fills the screen, and its rectangle."""
    found = []

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(handle, _):
        owner, name, rect = w.DWORD(), ctypes.create_unicode_buffer(99), w.RECT()
        user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        user.GetClassNameW(handle, name, 99)
        if owner.value == process.id and name.value == "Zed::Window":
            user.GetWindowRect(handle, ctypes.byref(rect))
            found.append((bool(user.IsWindowVisible(handle)), bool(user.IsZoomed(handle)), (rect.left, rect.top, rect.right, rect.bottom)))
        return True

    user.EnumDesktopWindows(desktop, each, 0)
    return found[0] if found else None


def run(program, desktop, wide, ready):
    """The window once somebody has asked for it, and the place the program has kept."""
    with tempfile.TemporaryDirectory(prefix="bt-wake-", ignore_cleanup_errors=True) as folder:
        data = Path(folder) / "data"
        data.mkdir()
        (data / "session.json").write_text(json.dumps({"windows": [{"place": [PLACE, wide]}]}), encoding="utf-8")
        first = start(program, "--data", data, *(["--ready"] if ready else []))
        try:
            time.sleep(2.5)
            if ready:
                kernel.WaitForSingleObject(start(program, "--data", data).process, 5000)
                time.sleep(1.5)
            seen = window(desktop, first)
            kernel.WaitForSingleObject(start(program, "--data", data, "--quit").process, 5000)
        finally:
            if kernel.WaitForSingleObject(first.process, 8000):
                kernel.TerminateProcess(first.process, 1)
        return seen, json.loads((data / "session.json").read_text(encoding="utf-8"))["windows"][-1]["place"]


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
    desktop = user.CreateDesktopW(DESKTOP, None, None, 0, 0x10000000, None)
    if not desktop:
        raise ctypes.WinError(ctypes.get_last_error())
    failed = False
    for wide in (False, True):
        plain, waited = (run(Path(sys.argv[1]).resolve(), desktop, wide, ready) for ready in (False, True))
        good = plain == waited and plain[0] is not None and plain[0][:2] == (True, wide)
        failed |= not good
        print("fills the screen:" if wide else "a usual window:  ", "good" if good else f"started {plain}, waited {waited}")
    user.CloseDesktop(desktop)
    raise SystemExit(failed)


if __name__ == "__main__":
    main()
