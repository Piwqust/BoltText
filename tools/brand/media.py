"""Takes the pictures of the README from the real program, in a window nobody sees.

    python tools/brand/media.py target/release/bolttext.exe [name ...]

Writes docs/media/{window,themes,marks,update}-{light,dark}.{png,webp}. Needs Pillow. Without names it makes all of them. They come
out twice as sharp as they are shown, whatever the screen of this computer is like. `update` plays a whole update with two programs
one after the other, and works on Windows alone.
"""
import functools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/media"
SAMPLES = ROOT / "samples"
HIDDEN = 0x08000000 if sys.platform == "win32" else 0
LIGHT, DARK = "BoltText Light", "BoltText Dark"
# The text an update goes through in the film.
NOTE = """# Notes from the lighthouse

The storm came in at **four in the morning**. The lamp held, the window did not, and the logbook got wet up to the *second of March*.

## To do before the boat comes

- [x] Dry the logbook, page by page
- [x] Write to Ann about the glass
- [ ] Count the oil: 214 litres on Monday
- [ ] Paint the railing, if the wind lets me

> A light nobody sees is still a light. Somebody is only late.

By noon the sea was flat again, as if nothing had happened. I put the kettle on and wrote it all down.
"""
# What lies beside Welcome.md in its folder, so that the icons of files are seen.
BESIDE = {
    "atlas.json": '{"lighthouses": 214}', "episode 4.srt": "1", "feed.xml": "<rss/>", "forecast.py": "print()", "letter to Ann.txt": "Dear Ann,",
    "map.pdf": "%PDF-1.7", "page.html": "<p>", "poems.tex": "x", "server.log": "ready", "settings.toml": "x = 1", "style.css": "a {}",
    "tides.csv": "a,b", "trip.yml": "a: 1", "walk.rs": "fn main() {}",
}


def run(exe, steps, **settings):
    """Runs the steps in a hidden window and gives back its pictures, in the order they were taken."""
    with tempfile.TemporaryDirectory(prefix="bolttext-media-") as folder:
        folder = Path(folder)
        given = {"language": "en", "stay_ready": False, "startup": "blank", "caret_glide": False, "light_theme": LIGHT, "dark_theme": DARK}
        (folder / "settings.json").write_text(json.dumps(given | settings), "utf8")
        lines, shots = [], []
        for step in steps:
            if step == "shot":
                shots.append(folder / f"{len(shots):04}.bmp")
                step = f"shot {shots[-1].as_posix()}"
            lines.append(step)
        (folder / "steps.txt").write_text("\n".join(lines) + "\n", "utf8")
        subprocess.run([exe, "--offscreen", "--data", folder, "--do", folder / "steps.txt"], check=True, timeout=300,
                       creationflags=HIDDEN, stdout=subprocess.DEVNULL)
        return [Image.open(shot).convert("RGB") for shot in shots]


@functools.cache
def larger(exe):
    """How much larger the window has to be, so that its picture has two dots to a point."""
    return 2 * 800 / run(exe, ["size 800 500", "shot"])[0].width


def lifted(picture, dark, corner=16, room=(44, 30, 44, 58)):
    """The window with round corners and its shadow, on nothing."""
    w, h = picture.size
    big = Image.new("L", (w * 4, h * 4), 0)
    ImageDraw.Draw(big).rounded_rectangle((0, 0, w * 4 - 1, h * 4 - 1), corner * 4, fill=255)
    mask = big.resize((w, h), Image.LANCZOS)
    left, top, right, bottom = room
    size = (w + left + right, h + top + bottom)
    out = Image.new("RGBA", size, (0, 0, 0, 0))
    for blur, down, strength in ((22, 18, 0.26), (3, 2, 0.14)):
        shade = Image.new("L", size, 0)
        shade.paste(mask, (left, top + down))
        shade = shade.filter(ImageFilter.GaussianBlur(blur)).point(lambda v: int(v * strength * (1.7 if dark else 1)))
        layer = Image.new("RGBA", size, (0, 0, 0, 0))
        layer.putalpha(shade)
        out = Image.alpha_composite(out, layer)
    window = Image.new("RGBA", size, (0, 0, 0, 0))
    window.paste(picture, (left, top), mask)
    out = Image.alpha_composite(out, window)
    # A thin edge keeps a light window apart from a light page, and a dark one from a dark page.
    edge = Image.new("L", (w * 4, h * 4), 0)
    ImageDraw.Draw(edge).rounded_rectangle((0, 0, w * 4 - 1, h * 4 - 1), corner * 4, outline=255, width=4)
    edge = edge.resize((w, h), Image.LANCZOS).point(lambda v: v * (52 if dark else 34) // 255)
    line = Image.new("RGBA", size, (0, 0, 0, 0))
    line.paste(Image.new("RGBA", (w, h), (255, 255, 255, 255) if dark else (0, 0, 0, 255)), (left, top), edge)
    return Image.alpha_composite(out, line)


def still(name, size, steps, exe, **settings):
    k = larger(exe)
    for dark in (False, True):
        look = f"theme {DARK} dark" if dark else f"theme {LIGHT}"
        picture = run(exe, [f"size {size[0] * k} {size[1] * k}", look, *steps, "shot"], interface_zoom=k, **settings)[-1]
        lifted(picture, dark).save(OUT / f"{name}-{'dark' if dark else 'light'}.png", optimize=True)
        print(name, "dark" if dark else "light", picture.size)


def marks(exe):
    """The cursor walks through a sentence, and the marks come and go."""
    text = ("Marks are there only **where you are writing**. Everywhere else you read a *finished page*, "
            "with [links](https://example.org) and `code` as they should look.\n")
    with tempfile.TemporaryDirectory(prefix="bolttext-marks-") as folder:
        file = Path(folder) / "Marks.md"
        file.write_text(text, "utf8")
        for dark in (False, True):
            k = larger(exe)
            steps = [f"size {860 * k} {220 * k}", f"theme {DARK} dark" if dark else f"theme {LIGHT}", f"open {file.as_posix()}", "wait 700", "set text_size 21",
                     "wait 300", "key ctrl-home", "shot"]
            steps += [step for _ in range(len(text) - 1) for step in ("key right", "shot")]
            pictures = run(exe, steps, toc=False, tab_bar=False, interface_zoom=k)
            # The line of the title and the status are of no interest here.
            scale = pictures[0].width / 860
            pictures = [p.crop((0, round(36 * scale), p.width, p.height - round(26 * scale))) for p in pictures]
            frames, times = [], []
            for picture in pictures:
                if frames and not ImageChops.difference(frames[-1], picture).getbbox():
                    times[-1] += 55
                    continue
                frames.append(picture)
                times.append(55)
            times[0], times[-1] = 900, 1400
            name = OUT / f"marks-{'dark' if dark else 'light'}.webp"
            frames[0].save(name, save_all=True, append_images=frames[1:], duration=times, loop=0, lossless=True, method=6)
            print(name.name, len(frames), "frames", name.stat().st_size // 1024, "KB")


def pointer(picture, x, y, k, much=1.0):
    """The arrow of the mouse, its point at this place."""
    big, shape = 4, ((0, 0), (0, 17), (4, 13.4), (6.7, 19.4), (9.4, 18.2), (6.8, 12.4), (12.2, 12.2))
    size = (round(16 * k), round(23 * k))
    arrow = Image.new("RGBA", (size[0] * big, size[1] * big), (0, 0, 0, 0))
    dots = [((a + 1) * k * big, (b + 1) * k * big) for a, b in shape]
    ImageDraw.Draw(arrow).polygon(dots, fill=(255, 255, 255, 255))
    ImageDraw.Draw(arrow).line([*dots, dots[0], dots[1]], fill=(20, 24, 22, 255), width=round(1.2 * k * big), joint="curve")
    arrow = arrow.resize(size, Image.LANCZOS)
    arrow.putalpha(arrow.getchannel("A").point(lambda v: int(v * much)))
    picture.paste(arrow, (round(x - k), round(y - k)), arrow)


def update(exe, notes):
    """The pointer comes to the button and presses it, and the next program takes the place of the first one."""
    sys.path.insert(0, str(ROOT / "tools"))
    from handover import sign
    slow, wide, high, rate = 2, 900, 600, 30
    env = dict(os.environ, BOLTTEXT_SLOW=str(slow))
    quiet = dict(env=env, creationflags=HIDDEN, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf8")
    (notes / "Lighthouse.md").write_text(NOTE, "utf8")
    for dark in (False, True):
        with tempfile.TemporaryDirectory(prefix="bolttext-update-", ignore_cleanup_errors=True) as folder:
            folder, seen = Path(folder), []
            data, at = folder / "data", folder.as_posix()
            data.mkdir()
            given = {"language": "en", "stay_ready": False, "caret_glide": False, "appearance": "dark" if dark else "light", "looks": 2, "toc": False}
            (data / "settings.json").write_text(json.dumps(given), "utf8")
            own = [exe, "--offscreen", "--data", data]
            (folder / "a.txt").write_text(f"size {wide} {high}\nwait 900\noffer 9.9.9\nwait 400\nfilm 1 {at}/a\noffer hover\nfilm 20 {at}/b\noffer press\n"
                                          f"film 120 {at}/c\nwait 60000\n", "utf8")
            (folder / "b.txt").write_text(f"film 420 {at}/d\nwait 100\n", "utf8")
            first = subprocess.Popen([*own, "--do", folder / "a.txt", notes / "Lighthouse.md"], **quiet)
            for line in first.stdout:
                seen.append(line)
                if "/c-1.bmp" in line:
                    break
            threading.Thread(target=lambda: seen.extend(first.stdout), daemon=True).start()
            if not sign("make-way", first.pid) or not sign("let-go", first.pid, 60000):
                sys.exit("it has not let go")
            button = json.loads((data / "handover.json").read_text("utf8"))["button"]
            then = subprocess.Popen([*own, "--after", str(first.pid), "--do", folder / "b.txt"], **quiet)
            after = then.communicate(timeout=120)[0].splitlines()
            first.wait(20)
            # When each picture was taken, as if nothing had been slowed down.
            taken, now, starts = [], 0.0, {}
            for part, lines, rests in (("a", seen, 1.1), ("b", seen, 0.25), ("c", seen, 0.02), ("d", after, 1.0)):
                starts[part] = now
                for line in lines:
                    said = re.search(rf"/{part}-(\d+)\.bmp: (\d+) ms", line)
                    file = folder / f"{part}-{said[1]}.bmp" if said else None
                    if file and file.exists():
                        taken.append((now + int(said[2]) / 1000 / slow, file))
                now = taken[-1][0] + rests
            k = Image.open(taken[0][1]).width / wide
            goal = ((button[0] + button[2] * 0.62) * k, (button[1] + button[3] * 0.5) * k)
            frames = []
            for n in range(int(now * rate)):
                moment = n / rate
                picture = Image.open([file for when, file in taken if when <= max(moment, taken[0][0])][-1]).convert("RGB")
                way = min(max((moment - 0.35) / (starts["b"] - 0.35), 0), 1)
                left = (1 - way * way * (3 - 2 * way)) * k
                pointer(picture, goal[0] - 230 * left, goal[1] - 170 * left, k, 1 - min(max((moment - starts["c"] - 0.25) / 0.3, 0), 1))
                frames.append(picture)
            # What does not change is told once.
            kept, times = [], []
            for picture in frames:
                if kept and not ImageChops.difference(kept[-1], picture).getbbox():
                    times[-1] += round(1000 / rate)
                else:
                    kept.append(picture)
                    times.append(round(1000 / rate))
            name = OUT / f"update-{'dark' if dark else 'light'}.webp"
            kept[0].save(name, save_all=True, append_images=kept[1:], duration=times, loop=0, quality=82, method=4)
            print(name.name, len(kept), "frames", kept[0].size, name.stat().st_size // 1024, "KB")


def main():
    exe, names = str(Path(sys.argv[1]).resolve()), set(sys.argv[2:])
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="bolttext-media-") as folder:
        # The title of the window shows the folders a file is in.
        notes = Path(folder) / "Documents/Writing/Notes"
        shutil.copytree(SAMPLES, notes)
        take(exe, names, notes)


def take(exe, names, notes):
    wanted = lambda name: not names or name in names
    if wanted("window"):
        for file in [file for file in notes.iterdir() if not file.name.isascii()] + [notes / "server.py"]:
            shutil.rmtree(file) if file.is_dir() else file.unlink()
        for file, text in BESIDE.items():
            (notes / file).write_text(text, "utf8")
        tabs = [f"open {(notes / file).as_posix()}" for file in ("atlas.json", "letter to Ann.txt", "forecast.py", "Welcome.md")]
        still("window", (1240, 780), [*tabs, "wait 900"], exe, toc=False, sidebar=True, sidebar_width=236)
    if wanted("themes"):
        everything = (notes / "Everything at once.md").as_posix()
        still("themes", (1240, 700), [f"open {everything}", "wait 900", "do bolttext::PickTheme", "wait 500", "key down", "wait 500"], exe, toc=False)
    if wanted("marks"):
        marks(exe)
    if wanted("update") and sys.platform == "win32":
        update(exe, notes)


if __name__ == "__main__":
    main()
