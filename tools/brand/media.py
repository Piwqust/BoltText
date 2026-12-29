"""Takes the pictures of the README from the real program, in a window nobody sees.

    python tools/brand/media.py target/release/bolttext.exe [name ...]

Writes docs/media/{window,themes,marks,update}-{light,dark}.{png,webp}. Needs Pillow. Without names it makes all of them. They come
out twice as sharp as they are shown, whatever the screen of this computer is like. `update` plays a whole update with two programs
one after the other, and works on Windows alone.

For the page of a release, into its folder:

    python tools/brand/media.py target/local/bolttext.exe selection colours closing cards docs/releases/0.6.1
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
import time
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


def run(exe, steps, meanwhile=None, **settings):
    """Runs the steps in a hidden window and gives back its pictures, in the order they were taken. `meanwhile` is done after the first."""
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
        program = subprocess.Popen([exe, "--offscreen", "--data", folder, "--do", folder / "steps.txt"], creationflags=HIDDEN, stdout=subprocess.DEVNULL)
        while meanwhile and program.poll() is None and not shots[0].exists():
            time.sleep(0.02)
        if meanwhile:
            meanwhile()
        if program.wait(300):
            sys.exit(f"the program ended with {program.returncode}")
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


def handover(exe, file, size, slow, **settings):
    """The button is pressed, and the next program takes the place of the first one. The pictures with the moment of each, as if nothing
    had been slowed down, the moment of each part, and the button."""
    sys.path.insert(0, str(ROOT / "tools"))
    from handover import sign
    env = dict(os.environ, BOLTTEXT_SLOW=str(slow))
    quiet = dict(env=env, creationflags=HIDDEN, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf8")
    with tempfile.TemporaryDirectory(prefix="bolttext-update-", ignore_cleanup_errors=True) as folder:
        folder, seen = Path(folder), []
        data, at = folder / "data", folder.as_posix()
        data.mkdir()
        given = {"language": "en", "stay_ready": False, "caret_glide": False, "looks": 2, "toc": False}
        (data / "settings.json").write_text(json.dumps(given | settings), "utf8")
        own = [exe, "--offscreen", "--data", data]
        (folder / "a.txt").write_text(f"size {size[0]} {size[1]}\nwait 900\noffer 9.9.9\nwait 400\nfilm 1 {at}/a\noffer hover\nfilm 20 {at}/b\noffer press\n"
                                      f"film 120 {at}/c\nwait 60000\n", "utf8")
        (folder / "b.txt").write_text(f"film 420 {at}/d\nwait 100\n", "utf8")
        first = subprocess.Popen([*own, "--do", folder / "a.txt", file], **quiet)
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
        taken, now, starts = [], 0.0, {}
        for part, lines, rests in (("a", seen, 1.1), ("b", seen, 0.25), ("c", seen, 0.02), ("d", after, 1.0)):
            starts[part] = now
            for line in lines:
                said = re.search(rf"/{part}-(\d+)\.bmp: (\d+) ms", line)
                shot = folder / f"{part}-{said[1]}.bmp" if said else None
                if shot and shot.exists():
                    taken.append((now + int(said[2]) / 1000 / slow, Image.open(shot).convert("RGB")))
            # The first one still takes pictures of its window for a moment when that is hidden already. They are black.
            while part == "c" and max(taken[-1][1].resize((9, 6)).convert("L").tobytes()) < 12:
                taken.pop()
            now = taken[-1][0] + rests
    return taken, starts, now, button


def film(name, frames, rate, quality=82):
    """A film of these pictures. What does not change is told once."""
    kept, times = [], []
    for picture in frames:
        if kept and not ImageChops.difference(kept[-1], picture).getbbox(alpha_only=False):
            times[-1] += round(1000 / rate)
        else:
            kept.append(picture)
            times.append(round(1000 / rate))
    name.parent.mkdir(parents=True, exist_ok=True)
    kept[0].save(name, save_all=True, append_images=kept[1:], duration=times, loop=0, quality=quality, method=4)
    print(name.name, len(kept), "pictures", kept[0].size, name.stat().st_size // 1024, "KB")


def at_moment(taken, moment):
    return [picture for when, picture in taken if when <= max(moment, taken[0][0])][-1]


def update(exe, notes):
    """The pointer comes to the button and presses it, and the next program takes the place of the first one."""
    wide, rate = 900, 30
    (notes / "Lighthouse.md").write_text(NOTE, "utf8")
    for dark in (False, True):
        taken, starts, now, button = handover(exe, notes / "Lighthouse.md", (wide, 600), 2, appearance="dark" if dark else "light")
        k = taken[0][1].width / wide
        goal = ((button[0] + button[2] * 0.62) * k, (button[1] + button[3] * 0.5) * k)
        frames = []
        for n in range(int(now * rate)):
            moment = n / rate
            picture = at_moment(taken, moment).copy()
            way = min(max((moment - 0.35) / (starts["b"] - 0.35), 0), 1)
            left = (1 - way * way * (3 - 2 * way)) * k
            pointer(picture, goal[0] - 230 * left, goal[1] - 170 * left, k, 1 - min(max((moment - starts["c"] - 0.25) / 0.3, 0), 1))
            frames.append(picture)
        film(OUT / f"update-{'dark' if dark else 'light'}.webp", frames, rate)


THEMES = (("light", "BoltText Light"), ("light", "Paper"), ("light", "Rose Dawn"), ("dark", "BoltText Dark"), ("dark", "Nord"), ("dark", "Dracula"))


def colours(exe, notes, to):
    """The light of an update in six themes at once."""
    wide, high, room, rate = 600, 400, 10, 25
    (notes / "Lighthouse.md").write_text(NOTE, "utf8")
    films = [handover(exe, notes / "Lighthouse.md", (wide, high), 2, appearance=look, **{f"{look}_theme": name}) for look, name in THEMES]
    side = (480, 320)
    frames = []
    # From the press on; each has its own moment for it.
    long = max(now - starts["c"] for _, starts, now, _ in films) + 0.7
    for n in range(int(long * rate)):
        sheet = Image.new("RGBA", (3 * side[0] + 2 * room, 2 * side[1] + room), (0, 0, 0, 0))
        for at, (taken, starts, _, _) in enumerate(films):
            picture = at_moment(taken, starts["c"] - 0.7 + n / rate).resize(side, Image.LANCZOS)
            mask = Image.new("L", (side[0] * 3, side[1] * 3), 0)
            ImageDraw.Draw(mask).rounded_rectangle((0, 0, side[0] * 3 - 1, side[1] * 3 - 1), 24, fill=255)
            sheet.paste(picture, (at % 3 * (side[0] + room), at // 3 * (side[1] + room)), mask.resize(side, Image.LANCZOS))
        frames.append(sheet)
    film(to / "themes.webp", frames, rate, 78)


def selection(exe, notes, to):
    """A hand selects from the middle of a line to the middle of another one, and lets go."""
    wide, high, rate = 900, 560, 30
    (notes / "Lighthouse.md").write_text(NOTE, "utf8")
    way = [(238, 150), (420, 158), (400, 235), (330, 300), (470, 345), (300, 395), (395, 440)]
    soft = lambda t: t * t * (3 - 2 * t)
    spots = []
    for (ax, ay), (bx, by) in zip(way, way[1:]):
        steps = max(8, round(((bx - ax) ** 2 + (by - ay) ** 2) ** 0.5 / 11))
        spots += [(ax + (bx - ax) * soft(n / steps), ay + (by - ay) * soft(n / steps)) for n in range(1, steps + 1)]
    for dark in (False, True):
        look = "dark" if dark else "light"
        k = larger(exe)
        name = (notes / "Lighthouse.md").as_posix()
        at = lambda x, y: f"{x * k:.1f} {y * k:.1f}"
        steps = [f"size {wide * k} {high * k}", f"open {name}", "wait 900", "shot", f"press {at(*way[0])}"]
        for x, y in spots:
            steps += [f"pull {at(x, y)} 12", "shot"]
        steps += [f"release {at(*spots[-1])}"] + ["wait 16", "shot"] * 24
        pictures = run(exe, steps, interface_zoom=k, appearance=look, looks=2, toc=False)
        scale = 1125 / pictures[0].width
        still = lambda picture: picture.resize((1125, round(picture.height * scale)), Image.LANCZOS)
        pictures = [still(picture) for picture in pictures]
        places = [way[0]] + spots + [spots[-1]] * 24
        dots = 1125 / wide
        frames = []
        for (x, y), picture in zip(places, pictures):
            picture = picture.copy()
            pointer(picture, x * dots, y * dots, dots)
            frames.append(picture)
        frames = [frames[0]] * 14 + frames + [frames[-1]] * 45
        film(to / f"selection-{look}.webp", frames, rate, 86)


def closing(exe, notes, to):
    """A hand closes a tab with something unsaved in it: the card comes right under it, and Save is pressed."""
    wide, high, rate = 900, 470, 30
    cross, save, rest = (260, 49), (354, 135), (520, 330)
    soft = lambda t: t * t * (3 - 2 * t)
    way = lambda a, b, steps: [(a[0] + (b[0] - a[0]) * soft(n / steps), a[1] + (b[1] - a[1]) * soft(n / steps)) for n in range(1, steps + 1)]
    for dark in (False, True):
        look = "dark" if dark else "light"
        # The film before has saved it.
        (notes / "Lighthouse.md").write_text(NOTE, "utf8")
        k = larger(exe)
        steps = [f"size {wide * k} {high * k}", *(f"open {(notes / name).as_posix()}" for name in ("Welcome.md", "Lighthouse.md")), "wait 900",
                 f"click {330 * k} {200 * k}", "key end", "type  The glass is on its way.", "wait 500", f"move {rest[0] * k} {rest[1] * k}", "wait 300", "shot"]
        places = [rest]

        def go(spots, *more):
            for x, y in spots:
                steps.extend([f"move {x * k:.1f} {y * k:.1f}", *more, "wait 12", "shot"])
                places.append((x, y))

        # Not longer over the tab than its hint waits.
        go(way(rest, cross, 13))
        go([cross], f"click {cross[0] * k} {cross[1] * k}")
        go([cross] * 22)
        go(way(cross, save, 18))
        go([save] * 6)
        go([save], f"click {save[0] * k} {save[1] * k}")
        go([save] * 24)
        pictures = run(exe, steps, interface_zoom=k, appearance=look, looks=2, toc=False)
        frames, dots = [], 1125 / wide
        for (x, y), picture in zip(places, pictures):
            picture = picture.resize((1125, round(picture.height * 1125 / picture.width)), Image.LANCZOS)
            pointer(picture, x * dots, y * dots, dots)
            frames.append(picture)
        film(to / f"closing-{look}.webp", [frames[0]] * 16 + frames[:36] + [frames[36]] * 14 + frames[36:] + [frames[-1]] * 40, rate, 86)


def cards(exe, notes, to):
    """Three questions of the program, cut out of its window: one with several ways out, one with an answer that costs something, one more."""
    text, old = notes / "Lighthouse.md", notes / "logbook 1996.txt"

    for dark in (False, True):
        look, k = "dark" if dark else "light", larger(exe)
        room = [f"size {900 * k} {640 * k}", *(f"open {(notes / name).as_posix()}" for name in ("Welcome.md", "Lighthouse.md"))]
        text.write_text(NOTE, "utf8")
        # UTF-32, and one of its numbers is no letter: it cannot be written back.
        old.write_bytes("\ufeffThe lamp was lit at dusk. ".encode("utf-32-le") + (0x110000).to_bytes(4, "little") + "\n".encode("utf-32-le"))
        given = dict(interface_zoom=k, appearance=look, looks=2, toc=False)
        steps = [
            [*room, "wait 900", "key ctrl-end", "type One more line.", "wait 300", "shot", "wait 700", "key ctrl-s", "wait 1200", "shot"],
            [*room, f"open {old.as_posix()}", "wait 900", "key ctrl-end", "type Fog again.", "wait 200", "key ctrl-s", "wait 1200", "shot"],
            [*room, "wait 700", "do bolttext::ShowFiles", "wait 900", "key down", "wait 200", "key delete", "wait 1200", "shot"],
        ]
        found = []
        for at, one in enumerate(steps):
            # Another program writes into the file of the first one.
            other = (lambda: text.write_text("# Notes from somebody else\n", "utf8")) if at == 0 else None
            shot = run(exe, one, meanwhile=other, **given)[-1]
            # It stands in the middle, 440 points wide. Along its left edge there is nothing but its ground.
            left, middle = (shot.width - 880) // 2, shot.height // 2
            ground = shot.getpixel((left + 12, middle))
            edge = lambda step: next(y for y in range(middle, middle + step * 600, step) if shot.getpixel((left + 12, y)) != ground)
            card = shot.crop((left, edge(-1), left + 880, edge(1) + 1)).convert("RGBA")
            round_ = Image.new("L", (card.width * 4, card.height * 4), 0)
            ImageDraw.Draw(round_).rounded_rectangle((0, 0, round_.width - 1, round_.height - 1), 29 * 4, fill=255)
            card.putalpha(round_.resize(card.size, Image.LANCZOS))
            found.append(card)
        gap, side = 32, 56
        right = found[1].height + gap + found[2].height
        sheet = Image.new("RGBA", (found[0].width * 2 + gap + side * 2, max(found[0].height, right) + side * 2), "#0B0F0D" if dark else "#C9D0CC")
        middle = lambda high: (sheet.height - high) // 2
        for card, x, y in ((found[0], side, middle(found[0].height)), (found[1], side + found[0].width + gap, middle(right)),
                           (found[2], side + found[0].width + gap, middle(right) + found[1].height + gap)):
            sheet.alpha_composite(card, (x, y))
        mask = Image.new("L", sheet.size, 0)
        ImageDraw.Draw(mask).rounded_rectangle((0, 0, sheet.width - 1, sheet.height - 1), 32, fill=255)
        sheet.putalpha(mask)
        sheet.save(to / f"cards-{look}.webp", quality=92, method=6)
        print(f"cards-{look}.webp", sheet.size, (to / f"cards-{look}.webp").stat().st_size // 1024, "KB")


def main():
    exe, names = str(Path(sys.argv[1]).resolve()), set(sys.argv[2:])
    folders = {name for name in names if name.startswith("docs/")}
    names -= folders
    to = ROOT / next(iter(folders), "docs/media")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="bolttext-media-") as folder:
        # The title of the window shows the folders a file is in.
        notes = Path(folder) / "Documents/Writing/Notes"
        shutil.copytree(SAMPLES, notes)
        take(exe, names, notes, to)


def take(exe, names, notes, to):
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
    # For the page of a release, and only when they are asked for.
    if "colours" in names and sys.platform == "win32":
        colours(exe, notes, to)
    if "selection" in names:
        selection(exe, notes, to)
    if "closing" in names:
        closing(exe, notes, to)
    if "cards" in names:
        cards(exe, notes, to)


if __name__ == "__main__":
    main()
