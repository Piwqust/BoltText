"""Writes the sign and the name as SVG, with the letters as shapes: no font is needed to show them.

    py tools/brand/logo.py        -> docs/media/{icon,logo-light,logo-dark}.svg

The sign is a T: its bar is the binding of a notepad, its stem the sheet. In the name it stands where the T is.
The icon made of paper is in crates/app/icon, the smallest sizes are drawn by crates/app/src/icon.rs.
"""
from math import hypot
from pathlib import Path

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/media"
FONT = TTFont(ROOT / "crates/app/assets/fonts/InterDisplay-Bold.ttf")
BEFORE, AFTER = "Bolt", "ext"
INK, PAPER = "#151517", "#F7F3E9"

# On a grid of 512, the corners in turn.
BINDING = [(159.6, 93.8), (352.4, 93.8), (384.4, 125.8), (384.4, 159.7), (127.6, 159.7), (127.6, 125.8)]
SHEET = [(173, 185.1), (339, 185.1), (339, 368), (289, 418), (173, 418)]
LINES = [[(203, y), (end, y), (end, y + 23), (203, y + 23)] for y, end in ((225.1, 309), (273.1, 309), (321.1, 265))]


def number(value):
    return f"{value:.2f}".rstrip("0").rstrip(".")


def shape(corners, radius, move=lambda x, y: (x, y), scale=1.0):
    """A closed shape whose corners are rounded a little."""
    out = []
    for i, (x, y) in enumerate(corners):
        ends = []
        for bx, by in (corners[i - 1], corners[(i + 1) % len(corners)]):
            length = hypot(bx - x, by - y)
            ends.append(((bx - x) / length, (by - y) / length))
        (ax, ay), (bx, by) = ends
        cosine = ax * bx + ay * by
        cut = radius * ((1 + cosine) / (1 - cosine)) ** 0.5
        start, end = move(x + ax * cut, y + ay * cut), move(x + bx * cut, y + by * cut)
        r = number(radius * scale)
        out.append(f"{'L' if i else 'M'}{number(start[0])} {number(start[1])}A{r} {r} 0 0 1 {number(end[0])} {number(end[1])}")
    return "".join(out) + "Z"


def sign(move=lambda x, y: (x, y), scale=1.0):
    parts = [(BINDING, 9), (SHEET, 9)] + [(line, 4) for line in LINES]
    return "".join(shape(corners, radius, move, scale) for corners, radius in parts)


def name(colour, size):
    """The name. Its capitals are `size` high and stand on the line 0. The letters of the font are made of parts that lie
    over one another, so they are filled by another rule than the sign, which has holes."""
    glyphs, names, units = FONT.getGlyphSet(), FONT.getBestCmap(), FONT["head"].unitsPerEm
    scale = size / FONT["OS/2"].sCapHeight
    x, out = 0.0, []

    def letters(text):
        nonlocal x
        for letter in text:
            pen = SVGPathPen(glyphs, ntos=number)
            glyphs[names[ord(letter)]].draw(TransformPen(pen, (scale, 0, 0, -scale, x, 0)))
            out.append(pen.getCommands())
            x += glyphs[names[ord(letter)]].width * scale - units * scale * 0.02

    letters(BEFORE)
    high = SHEET[-1][1] - BINDING[0][1]
    times = size / high
    left, right = BINDING[-1][0], BINDING[2][0]
    x += size * 0.03
    mark = sign(lambda a, b, x=x: (x + (a - left) * times, (b - SHEET[-1][1]) * times), times)
    # The e reaches a little under the bar, as it does under a T.
    x += (right - left) * times - size * 0.07
    letters(AFTER)
    return f'<g fill="{colour}"><path d="{"".join(out)}"/><path fill-rule="evenodd" d="{mark}"/></g>', x


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    tile = f'<rect width="512" height="512" rx="115.2" fill="#F3EEE3"/><path fill="{INK}" fill-rule="evenodd" d="{sign()}"/>'
    (OUT / "icon.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">{tile}</svg>\n', "utf8")
    for look, colour in (("light", INK), ("dark", PAPER)):
        letters, end = name(colour, 72)
        (OUT / f"logo-{look}.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -76 {end + 4:.0f} 102" role="img" '
            f'aria-label="{BEFORE}T{AFTER}">{letters}</svg>\n', "utf8")


if __name__ == "__main__":
    main()
