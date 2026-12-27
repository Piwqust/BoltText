"""Takes the pictures of the README from the real program, in a window nobody sees.

    python tools/brand/media.py target/release/bolttext.exe [name ...]

Writes docs/media/{window,themes,marks,diagrams,code}-{light,dark}.{png,webp}. Needs Pillow. Without names it makes all of them.
"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/media"
SAMPLES = ROOT / "samples"
HIDDEN = 0x08000000 if sys.platform == "win32" else 0
LIGHT, DARK = "BoltText Light", "BoltText Dark"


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


def still(name, steps, exe, **settings):
    for dark in (False, True):
        look = f"theme {DARK} dark" if dark else f"theme {LIGHT}"
        picture = run(exe, [steps[0], look, *steps[1:], "shot"], **settings)[-1]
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
            steps = ["size 860 220", f"theme {DARK} dark" if dark else f"theme {LIGHT}", f"open {file.as_posix()}", "wait 700", "set text_size 21",
                     "wait 300", "key ctrl-home", "shot"]
            steps += [step for _ in range(len(text) - 1) for step in ("key right", "shot")]
            pictures = run(exe, steps, toc=False, tab_bar=False)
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


def main():
    exe, names = str(Path(sys.argv[1]).resolve()), set(sys.argv[2:])
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="bolttext-media-") as folder:
        # The title of the window shows the folders a file is in.
        notes = Path(folder) / "Documents/Writing/Notes"
        shutil.copytree(SAMPLES, notes)
        take(exe, names, (notes / "Welcome.md").as_posix(), (notes / "Everything at once.md").as_posix())


def take(exe, names, welcome, everything):
    wanted = lambda name: not names or name in names
    if wanted("window"):
        still("window", ["size 1240 780", f"open {welcome}", "wait 900"], exe, toc=True)
    if wanted("themes"):
        still("themes", ["size 1240 700", f"open {everything}", "wait 900", "do bolttext::PickTheme", "wait 500", "key down", "wait 500"], exe, toc=False)
    if wanted("marks"):
        marks(exe)


if __name__ == "__main__":
    main()
