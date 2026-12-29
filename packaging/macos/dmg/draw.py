"""Draws the window of the disk image for the Mac: the ground under the two icons, and the icon of the volume.

    python packaging/macos/dmg/draw.py <bolttext.exe>     the pictures beside this file
    python packaging/macos/dmg/draw.py film <out.webp>    how it looks in use, for the page of a release

The window is a text that is open in BoltText: a photograph of the real program in the theme BoltText Dark. Its heading says what to do,
and the word Applications in it is selected, with the bar of formats under it. The heading and the last line begin where the icon of the
program begins. Drawn on it are only three small arrows between the icons and the tags for their names.

Finder writes the names under the icons in black or in white, as it likes (it depends on the version and on dark mode), and nobody can
tell it which. So each name lies on a tag of a middle green, where both can be read (4.5 to 1). What comes out is kept beside this file.
Needs numpy and Pillow, and what tools/brand/make.py needs.
"""
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path[:0] = [str(HERE), str(ROOT / "tools/brand")]
import design  # noqa: E402
import media  # noqa: E402
from layout import APP, ICON, LINK, PICTURE, TAG, TEXT, TITLE, VIEW, WIDTH  # noqa: E402
from shapes import Ball, Layer, Shape, Slope, painted  # noqa: E402

FONTS = ROOT / "crates/app/assets/fonts"
SHARP = 2               # dots to a point in the photograph
# The colours of the theme BoltText Dark.
PAPER, INK, MARK = "#111815", "#E9F1ED", "#4FE396"
NAME = "#2A855D"
NOTE = "# Put it into Applications\n" + "\n" * 17 + "Then open any text file. **That is all.**\n"
COLUMN = 488            # so wide a column of text begins at the left edge of the icon
STRIP = 34              # the line with the name of the program above the text, which is cut off


def rgb(text):
    return np.array([int(text[i : i + 2], 16) for i in (1, 3, 5)], float)


def grey(seen, paper):
    """Letters without the coloured edges Windows gives them: how much ink a dot has is the same for red, green and blue."""
    ink = rgb(INK)
    return paper + ((seen - paper) / (ink - paper)).mean(-1, keepdims=True) * (ink - paper)


def photograph(exe):
    """The text in the program, and the box of its selection in points."""
    k = media.larger(exe)
    with tempfile.TemporaryDirectory(prefix="bolttext-dmg-") as folder:
        file = Path(folder) / "Install.md"
        file.write_bytes(NOTE.encode())
        # Two clicks on the word; then the pointer goes out of the way.
        steps = [f"size {WIDTH * k} {(VIEW + STRIP) * k}", f"open {file.as_posix()}", "wait 900", f"click {400 * k} {(48 + STRIP) * k} 2", "wait 100",
                 f"move {690 * k} {420 * k}", "wait 1000", "shot"]
        shot = media.run(exe, steps, interface_zoom=k, appearance="dark", looks=2, toc=False, tab_bar=False, text_width=COLUMN)[-1]
    seen = np.asarray(shot.resize((WIDTH * SHARP, (VIEW + STRIP) * SHARP), Image.LANCZOS), float)[STRIP * SHARP :].copy()

    # The two edges of the selection are lines in the colour of the mark.
    heading = seen[: 100 * SHARP]
    rows, columns = np.where(np.abs(heading - rgb(MARK)).sum(-1) < 30)
    left, right = columns.min(), columns.max()
    edge = rows[columns >= right - 1]
    middle = seen[edge.min() + 6, left + 12].copy()
    if right - left < 150 * SHARP or np.abs(middle - rgb(PAPER)).sum() < 20:
        sys.exit("draw.py: the word Applications is not selected in the photograph")
    top, bottom = edge.min(), edge.max()
    a, z = left + 5 * SHARP, right - SHARP
    seen[top:bottom, a:z] = grey(seen[top:bottom, a:z], middle)
    seen[top:bottom, : left - 4 * SHARP] = grey(seen[top:bottom, : left - 4 * SHARP], rgb(PAPER))
    seen[360 * SHARP :] = grey(seen[360 * SHARP :], rgb(PAPER))

    begins = np.where(np.abs(seen[375 * SHARP : 425 * SHARP] - rgb(INK)).sum(-1) < 40)[1].min() / SHARP
    icon = APP[0] - 0.4 * ICON
    if abs(begins - icon) > 2:
        sys.exit(f"draw.py: the text begins at {begins} and the icon at {icon}: another COLUMN is needed")
    return Image.fromarray((np.clip(seen, 0, 255) + 0.5).astype("uint8")), (right / SHARP, bottom / SHARP)


def ground(photo, corner, k):
    """The picture, `k` dots to a point. `corner`: where the selection ends."""
    out = Image.new("RGBA", (PICTURE[0] * k, PICTURE[1] * k), PAPER)
    out.paste(photo.resize((WIDTH * k, VIEW * k), Image.LANCZOS) if k != SHARP else photo, (0, 0))
    row, middle = APP[1] + 5, (APP[0] + LINK[0]) / 2
    layers = []
    for n, much in enumerate((0.28, 0.60, 1.0)):
        x = middle + (n - 1) * 17 - 6
        points = [(x, row - 8), (x + 4.4, row - 8), (x + 12, row), (x + 4.4, row + 8), (x, row + 8), (x + 7.6, row)]
        layers.append(Layer(Shape.rounded(points, [1.5] * 6), "#5BE79F", much))
    # The bar of formats hides half of the lower handle.
    layers.append(Layer(Shape.circle(corner[0] + 0.4, corner[1] + 6.3, 3.7), MARK))
    layers += [Layer(Shape.rect(x - TAG[0] / 2, y + TAG[1] - TAG[2] / 2, TAG[0], TAG[2], TAG[2] / 2), NAME) for x, y in (APP, LINK)]
    drawn = painted(layers, max(out.size), max(PICTURE)).crop((0, 0, *out.size))
    return Image.alpha_composite(out, drawn).convert("RGB")


def volume(size):
    """The icon of the volume: a disk with the page of BoltText on it."""
    body = Shape.rounded([(9, 24), (91, 24), (96, 74), (96, 86), (4, 86), (4, 74)], [9, 9, 8, 7, 7, 8])
    foot = Shape.rounded([(4, 71), (96, 71), (96, 87), (4, 87)], [3, 3, 7, 7])
    much = 0.60
    move = lambda paint: (Slope(paint.colours, *(tuple(c + (v - 50) * much for v, c in zip(at, (50, 45))) for at in (paint.a, paint.b))) if isinstance(paint, Slope)
                          else Ball(paint.colours, tuple(c + (v - 50) * much for v, c in zip(paint.middle, (50, 45))), paint.r * much) if isinstance(paint, Ball) else paint)
    sign = [Layer(one.shape.scaled(much, None, 50, 50).moved(0, -5), move(one.paint), one.alpha, one.blur * much) for one in design.sign()]
    return painted([Layer(body.moved(0, 2.5), "#000000", 0.35, 2.2), Layer(body, Slope(("#F6FAF8", "#C9D6D0"), (50, 24), (50, 74))),
                    Layer(foot, Slope(("#AEBDB6", "#8FA199"), (50, 71), (50, 87))), Layer(Shape.rect(4.5, 71, 91, 0.9), "#FFFFFF", 0.6),
                    Layer(Shape.circle(86, 79.4, 2.6), "#25E08A", 0.5, 1.4), Layer(Shape.circle(86, 79.4, 1.9), "#4DF0A4"),
                    Layer(Shape.rect(12, 78.4, 30, 2, 1), "#6F8179"), *sign], size)


def folder(size):
    """A folder like that of the Applications, for the film alone: in the window it is the Mac's own."""
    back, front = "#2F8FD0", Slope(("#7DCDF8", "#58B0EB"), (0, 29), (0, 84))
    lines = [Shape.bar((38.5, 70), (50, 42), 4.2), Shape.bar((50, 42), (61.5, 70), 4.2), Shape.bar((43, 61.5), (57, 61.5), 4.2)]
    return painted([Layer(Shape.rect(9, 16, 35, 30, 5.5), back), Layer(Shape.rect(9, 21, 82, 50, 6.5), back), Layer(Shape.rect(9, 29, 82, 55, 6.5), front),
                    *(Layer(one, back) for one in lines)], size)


def film(out):
    """A hand takes the icon and lets it go over the folder."""
    k, rate, corner = 2, 30, 10
    ground_ = Image.open(HERE / "window@2x.png").crop((0, 0, WIDTH * k, VIEW * k)).convert("RGBA")
    icon = Image.open(ROOT / "crates/app/icon/sign/mac.png").convert("RGBA").resize((ICON * k, ICON * k), Image.LANCZOS)
    place = lambda to, one, x, y: to.alpha_composite(one, (round(x * k - one.width / 2), round(y * k - one.height / 2)))
    font = ImageFont.truetype(str(FONTS / "Inter-Medium.ttf"), TEXT * k)
    big = Shape.rounded([(0, 0), (0, 17), (4, 13.4), (6.7, 19.4), (9.4, 18.2), (6.8, 12.4), (12.2, 12.2)], 0.4)
    arrow = painted([Layer(big.moved(3, 3).grown(1.1), "#FFFFFF"), Layer(big.moved(3, 3), "#111111")], 34 * k, 26)
    soft = lambda t: t * t * t * (t * (6 * t - 15) + 10)
    there, frames = folder(ICON * k), []
    for n in range(int(4.4 * rate)):
        t = n / rate
        takes, goes, falls = np.clip((t - 0.35) / 0.55, 0, 1), soft(np.clip((t - 1.15) / 1.15, 0, 1)), np.clip((t - 2.42) / 0.22, 0, 1)
        away = np.clip((t - 2.9) / 0.5, 0, 1)
        one = ground_.copy()
        lit = 0 < goes and falls < 1 and goes > 0.80
        place(one, there, *LINK)
        if lit or 0 < falls < 1:
            shade = Image.new("RGBA", (ICON * k, ICON * k), (8, 40, 70, 0))
            shade.putalpha(there.getchannel("A").point(lambda v: v * 70 // 255))
            place(one, shade, *LINK)
        place(one, icon, *APP)
        x, y = APP[0] + (LINK[0] - APP[0]) * goes, APP[1] - 26 * np.sin(np.pi * goes)
        if goes > 0 and falls < 1:
            size = max(2, round(ICON * k * (1 - 0.72 * falls)))
            ghost = icon.resize((size, size), Image.LANCZOS)
            ghost.putalpha(ghost.getchannel("A").point(lambda v: int(v * 0.88 * (1 - falls))))
            place(one, ghost, x, y)
        hand = (APP[0] + 150 - 120 * soft(takes), APP[1] + 120 - 92 * soft(takes)) if goes == 0 else (x + 30, y + 28)
        hand = (hand[0] + 60 * soft(away), hand[1] + 70 * soft(away))
        one.alpha_composite(arrow, (round(hand[0] * k), round(hand[1] * k)))
        draw = ImageDraw.Draw(one)
        for text, (cx, cy) in (("BoltText", APP), ("Applications", LINK)):
            draw.text((cx * k, (cy + TAG[1]) * k), text, font=font, fill="#FFFFFF", anchor="mm")
        window = Image.new("RGBA", (WIDTH * k, (VIEW + TITLE) * k), "#2B2B2D")
        window.paste(one, (0, TITLE * k))
        draw = ImageDraw.Draw(window)
        for at, colour in enumerate(("#FF5F57", "#FEBC2E", "#28C840")):
            draw.ellipse([(12 + at * 20) * k, 10 * k, (24 + at * 20) * k, 22 * k], fill=colour)
        draw.text((WIDTH * k / 2, TITLE * k / 2), "BoltText", font=font, fill="#DDDDDD", anchor="mm")
        mask = Image.new("L", (window.width * 2, window.height * 2), 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, mask.width - 1, mask.height - 1], corner * k * 2, fill=255)
        window.putalpha(mask.resize(window.size, Image.LANCZOS))
        frames.append(window)
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=[33] * (len(frames) - 1) + [700], loop=0, quality=84, method=4)
    print(out, len(frames), "pictures", Path(out).stat().st_size // 1024, "KB")


def main(exe):
    photo, corner = photograph(exe)
    for k, name in ((1, "window.png"), (2, "window@2x.png")):
        ground(photo, corner, k).save(HERE / name, optimize=True)
    volume(1024).save(HERE / "volume.png", optimize=True)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "film":
        film(sys.argv[2])
    elif len(sys.argv) == 2:
        main(str(Path(sys.argv[1]).resolve()))
    else:
        sys.exit(__doc__)
