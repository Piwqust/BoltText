"""Starts Letterpin as people get it, on a computer that nobody looks at: opens a text, presses keys, takes pictures of the
window and ends it. It fails if the program does not start, does not end, or shows an empty window.

    python tools/smoke.py <letterpin> --out <folder>             the pictures and what the program said
    python tools/smoke.py <letterpin> --out <folder> --do <script>   other steps, see crates/app/src/drive.rs
    python tools/smoke.py <letterpin> --out <folder> --blind     without pictures: only starts and ends it

No window appears on any system. On Windows it is parked outside of the screen, on a Mac it is never shown (the program has to
be built with `--features pictures`), and on Linux it opens on a screen in memory: Xvfb, which has to be installed.
Only what comes with Python is needed.
"""
import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

TEXT = """# Letterpin on this computer

A **bold** word, an *italic* one, `code` and a [link](other.md). Кириллица, ελληνικά, 日本語 and 😀.

- [x] the window opens
- [ ] the window is empty

| System | Window |
| --- | :-: |
| Windows | yes |
| macOS | yes |
| Linux | yes |

```rust
fn main() {
    println!("{}", 6 * 7);
}
```

> A formula in the text: $e^{i\\pi} + 1 = 0$

```mermaid
graph LR
  A[Key] --> B{Letter?}
  B -->|yes| C[Text]
  B -->|no| D[Command]
```
"""

STEPS = """size 1180 760
wait 800
shot {out}/light.bmp
theme Midnight dark
wait 400
shot {out}/dark.bmp
key ctrl-e
wait 300
shot {out}/source.bmp
key ctrl-e
key ctrl-end
type Written by the check
wait 400
shot {out}/written.bmp
set russian on
do letterpin::ToggleSidebar
wait 700
shot {out}/panel.bmp
do letterpin::Preferences
wait 1200
window last
shot {out}/settings.bmp
"""


def read_bmp(file):
    """Width, height and the rows of a picture as `platform::write_bmp` writes it: 32 bits, blue first, the top row first."""
    data = file.read_bytes()
    start, = struct.unpack_from("<I", data, 10)
    width, height = struct.unpack_from("<ii", data, 18)
    row = width * 4
    rows = [data[start + y * row:start + (y + 1) * row] for y in range(abs(height))]
    return width, abs(height), rows if height < 0 else rows[::-1]


def write_png(file, width, height, rows):
    """The same picture, small enough to keep and known to every program."""
    lines = bytearray()
    for row in rows:
        line = bytearray(width * 3)
        line[0::3], line[1::3], line[2::3] = row[2::4], row[1::4], row[0::4]
        lines += b"\0" + line
    part = lambda kind, body: struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    file.write_bytes(b"\x89PNG\r\n\x1a\n" + part(b"IHDR", head) + part(b"IDAT", zlib.compress(bytes(lines), 6)) + part(b"IEND", b""))


def colours(rows):
    found = set()
    for row in rows[::3]:
        found.update(row[at:at + 3] for at in range(0, len(row), 12))
    return len(found)


def screen():
    """A screen in memory for Linux: its name, and the program that has to be ended."""
    if not shutil.which("Xvfb"):
        sys.exit("smoke.py needs Xvfb on Linux")
    hear, tell = os.pipe()
    server = subprocess.Popen(["Xvfb", "-displayfd", str(tell), "-screen", "0", "1920x1200x24", "-nolisten", "tcp"],
                              pass_fds=[tell], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.close(tell)
    with os.fdopen(hear) as said:
        number = said.readline().strip()
    if not number:
        sys.exit("Xvfb did not start")
    return f":{number}", server


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("program", type=Path)
    ask.add_argument("--out", type=Path, required=True)
    ask.add_argument("--do", type=Path, help="a script of other steps; {out} in it is the folder of the pictures")
    ask.add_argument("--blind", action="store_true", help="take no pictures")
    ask.add_argument("--timeout", type=float, default=180)
    given = ask.parse_args()
    out = given.out.resolve()
    out.mkdir(parents=True, exist_ok=True)

    steps = given.do.read_text(encoding="utf-8") if given.do else STEPS
    steps = steps.replace("{out}", out.as_posix())
    if given.blind:
        steps = "\n".join(line for line in steps.splitlines() if not line.startswith("shot "))
    env, server = dict(os.environ), None
    hidden = subprocess.CREATE_NO_WINDOW if os.name == "nt" else 0
    if sys.platform.startswith("linux") and not given.blind:
        env["DISPLAY"], server = screen()
        env.pop("WAYLAND_DISPLAY", None)
        env["LETTERPIN_PICTURES"] = "1"
    try:
        with tempfile.TemporaryDirectory(prefix="letterpin-smoke-", ignore_cleanup_errors=True) as work:
            work = Path(work)
            (work / "text.md").write_text(TEXT, encoding="utf-8")
            (work / "steps.txt").write_text(steps, encoding="utf-8")
            said = subprocess.run([given.program.resolve(), "--version"], capture_output=True, text=True, encoding="utf-8",
                                  timeout=60, env=env, creationflags=hidden)
            print(said.stdout.strip() or said.stderr.strip() or f"--version said nothing ({said.returncode})")
            command = [given.program.resolve(), "--offscreen", "--data", work / "data", "--do", work / "steps.txt", work / "text.md"]
            try:
                done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace",
                                      timeout=given.timeout, env=env, creationflags=hidden)
            except subprocess.TimeoutExpired as late:
                sys.exit(f"it did not end within {given.timeout:.0f} s\n{late.stdout}\n{late.stderr}")
    finally:
        if server:
            server.terminate()
            server.wait()
    (out / "said.txt").write_text(done.stdout + done.stderr, encoding="utf-8")
    print(done.stdout + done.stderr)
    if done.returncode:
        sys.exit(f"it ended with {done.returncode}")
    bad = [line for line in done.stdout.splitlines() if line.startswith("what is ") or line.startswith("shot ") and line.endswith(": false")]
    wanted = [line[len("shot "):].strip() for line in steps.splitlines() if line.startswith("shot ")]
    for name in wanted:
        file = Path(name)
        if not file.is_file():
            bad.append(f"no picture {file.name}")
            continue
        width, height, rows = read_bmp(file)
        many = colours(rows)
        print(f"{file.name}: {width} x {height}, {many} colours")
        # A window that shows nothing has one colour, one with only a title has a few.
        if many < 40:
            bad.append(f"{file.name} is as good as empty")
        write_png(file.with_suffix(".png"), width, height, rows)
        file.unlink()
    if bad:
        sys.exit("\n".join(bad))
    print("It starts, draws and ends.")


if __name__ == "__main__":
    main()
