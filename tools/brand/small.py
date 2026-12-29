"""The small sizes. Sixteen and twenty dots are put by hand, with letters made for them. From 24 to 48 the icon of a file is drawn
flat, and its word is moved and weighted until the strokes fall on whole dots.
"""
from functools import lru_cache

import numpy as np
from design import DEEP, GROUPS, INK, KINDS, MINT, WHITE
from PIL import Image, ImageDraw
from shapes import Shape, colour, letter, picture, small_height, union

EDGE = "#BFC5CC"  # a white page on a white ground needs an edge

# ---- letters of dots

# For 16: two rows for stems, five for the body, two for tails.
OF_16 = {
    "a": "... ... 111 ..1 111 1.1 111 ... ...", "b": "1.. 1.. 111 1.1 1.1 1.1 111 ... ...", "c": ".. .. 11 1. 1. 1. 11 .. ..",
    "d": "..1 ..1 111 1.1 1.1 1.1 111 ... ...", "e": "... ... 111 1.1 111 1.. 111 ... ...", "f": ".1 1. 11 1. 1. 1. 1. .. ..",
    "g": "... ... 111 1.1 1.1 1.1 111 ..1 111", "h": "1.. 1.. 111 1.1 1.1 1.1 1.1 ... ...", "i": "1 . 1 1 1 1 1 . .",
    "j": ".1 .. .1 .1 .1 .1 .1 .1 1.", "k": "1.. 1.. 1.1 1.1 11. 1.1 1.1 ... ...", "l": "1 1 1 1 1 1 1 . .",
    "m": "..... ..... 11111 1.1.1 1.1.1 1.1.1 1.1.1 ..... .....", "n": "... ... 111 1.1 1.1 1.1 1.1 ... ...",
    "o": "... ... 111 1.1 1.1 1.1 111 ... ...", "p": "... ... 111 1.1 1.1 1.1 111 1.. 1..", "q": "... ... 111 1.1 1.1 1.1 111 ..1 ..1",
    "r": ".. .. 11 1. 1. 1. 1. .. ..", "s": "... ... 111 1.. 111 ..1 111 ... ...", "t": ".. 1. 11 1. 1. 1. 11 .. ..",
    "u": "... ... 1.1 1.1 1.1 1.1 111 ... ...", "v": "... ... 1.1 1.1 1.1 1.1 .1. ... ...",
    "w": "..... ..... 1.1.1 1.1.1 1.1.1 1.1.1 11111 ..... .....", "x": "... ... 1.1 1.1 .1. 1.1 1.1 ... ...",
    "y": "... ... 1.1 1.1 1.1 1.1 111 ..1 111", "z": "... ... 111 ..1 .1. 1.. 111 ... ...",
    "0": "111 1.1 1.1 1.1 1.1 1.1 111 ... ...", "1": ".1 11 .1 .1 .1 .1 .1 .. ..", "3": "111 ..1 ..1 111 ..1 ..1 111 ... ...",
    "4": "1.1 1.1 1.1 111 ..1 ..1 ..1 ... ...", "7": "111 ..1 ..1 ..1 ..1 ..1 ..1 ... ...", "9": "111 1.1 1.1 111 ..1 ..1 111 ... ...",
}
TIGHT_16 = {"m": "... ... 111 111 1.1 1.1 1.1 ... ...", "w": "... ... 1.1 1.1 111 111 111 ... ..."}
# For 20: six rows for the body, and letters four dots wide.
OF_20 = {
    "a": ".... .... 111. ...1 .111 1..1 1..1 .111 .... ....", "b": "1... 1... 111. 1..1 1..1 1..1 1..1 111. .... ....",
    "c": "... ... .11 1.. 1.. 1.. 1.. .11 ... ...", "d": "...1 ...1 .111 1..1 1..1 1..1 1..1 .111 .... ....",
    "e": ".... .... .11. 1..1 1111 1... 1... .111 .... ....", "f": ".11 1.. 111 1.. 1.. 1.. 1.. 1.. ... ...",
    "g": ".... .... .111 1..1 1..1 1..1 1..1 .111 ...1 111.", "h": "1... 1... 111. 1..1 1..1 1..1 1..1 1..1 .... ....",
    "i": "1 . 1 1 1 1 1 1 . .", "j": ".1 .. .1 .1 .1 .1 .1 .1 .1 1.", "k": "1... 1... 1..1 1.1. 11.. 11.. 1.1. 1..1 .... ....",
    "l": "1 1 1 1 1 1 1 1 . .", "m": "..... ..... 1111. 1.1.1 1.1.1 1.1.1 1.1.1 1.1.1 ..... .....",
    "n": ".... .... 111. 1..1 1..1 1..1 1..1 1..1 .... ....", "o": ".... .... .11. 1..1 1..1 1..1 1..1 .11. .... ....",
    "p": ".... .... 111. 1..1 1..1 1..1 1..1 111. 1... 1...", "q": ".... .... .111 1..1 1..1 1..1 1..1 .111 ...1 ...1",
    "r": "... ... 1.1 11. 1.. 1.. 1.. 1.. ... ...", "s": ".... .... .111 1... .11. ...1 ...1 111. .... ....",
    "t": ".1. .1. 111 .1. .1. .1. .1. .11 ... ...", "u": ".... .... 1..1 1..1 1..1 1..1 1..1 .111 .... ....",
    "v": "..... ..... 1...1 1...1 1...1 .1.1. .1.1. ..1.. ..... .....", "w": "..... ..... 1.1.1 1.1.1 1.1.1 1.1.1 1.1.1 .1.1. ..... .....",
    "x": ".... .... 1..1 1..1 .11. .11. 1..1 1..1 .... ....", "y": ".... .... 1..1 1..1 1..1 1..1 1..1 .111 ...1 111.",
    "z": ".... .... 1111 ...1 ..1. .1.. 1... 1111 .... ....", "0": ".11. 1..1 1..1 1..1 1..1 1..1 1..1 .11. .... ....",
    "1": ".1 11 .1 .1 .1 .1 .1 .1 .. ..", "3": "111. ...1 ...1 .11. ...1 ...1 ...1 111. .... ....",
    "4": "..1. .11. .11. 1.1. 1.1. 1111 ..1. ..1. .... ....", "7": "1111 ...1 ...1 ..1. ..1. .1.. .1.. .1.. .... ....",
    "9": ".11. 1..1 1..1 .111 ...1 ...1 1..1 .11. .... ....",
}


def _taller(rows):
    """A letter for 16 with one row more in its body."""
    rows = rows.split()
    return " ".join(rows[:4] + rows[3:])


TIGHT_20 = {sign: _taller(rows) for sign, rows in OF_16.items()} | {
    "a": "... ... 111 ..1 111 1.1 1.1 111 ... ...", "e": "... ... 111 1.1 111 1.. 1.. 111 ... ...", "s": "... ... 111 1.. 111 ..1 ..1 111 ... ...",
    "x": "... ... 1.1 1.1 .1. .1. 1.1 1.1 ... ...", "z": "... ... 111 ..1 .1. .1. 1.. 111 ... ...",
}
TIGHTER_20 = {sign: _taller(rows) for sign, rows in TIGHT_16.items()}
# Words of four that are too long for 16 dots even so.
SHORTER = {"bash": "bsh", "sass": "sas", "adoc": "adc", "webp": "wbp", "desk": "dsk", "make": "mk", "dock": "dkr", "avif": "avf", "heic": "hei",
           "docx": "dcx", "pptx": "ptx", "epub": "epb", "usdz": "udz", "aspx": "apx", "webm": "wbm", "blnd": "bld"}


def dots_word(text, room, size):
    tables = [(OF_16,), (TIGHT_16, OF_16)] if size == 16 else [(OF_20,), (TIGHT_20,), (TIGHTER_20, TIGHT_20)]
    # A free dot at both sides, if narrower letters give one.
    tries = [(text, room - 2)] * (size == 20) + [(text, room), (SHORTER.get(text, text[:3]), room)]
    for text, room in tries:
        for table in tables:
            letters = [next(t[sign] for t in table if sign in t).split() for sign in text]
            rows = [".".join(row) for row in zip(*letters)]
            if len(rows[0]) <= room:
                return rows
    raise ValueError(text)


class Dots:
    def __init__(self, size):
        self.size, self.image = size, Image.new("RGBA", (size, size), (0, 0, 0, 0))

    def box(self, x0, y0, x1, y1, paint):
        for y in range(max(0, y0), min(self.size, y1)):
            for x in range(max(0, x0), min(self.size, x1)):
                self.image.putpixel((x, y), colour(paint) + (255,))

    def art(self, rows, x, y, paints):
        for j, row in enumerate(rows):
            for i, sign in enumerate(row):
                if sign != ".":
                    self.box(x + i, y + j, x + i + 1, y + j + 1, paints[sign])


def file_dots(ending, size):
    kind = KINDS[ending]
    strip, side = GROUPS[kind["group"]]
    cut, top, bottom, first = {16: (3, 4, 14, 5), 20: (4, 5, 17, 6)}[size]
    dots, end = Dots(size), size - 1
    for y in range(size):  # the page with its edge and its corner
        free = max(0, cut - y)
        corner = 1 if y in (0, end) else 0
        dots.box(1 + corner, y, end - max(free, corner), y + 1, EDGE)
        if 0 < y < end:
            dots.box(2, y, end - 1 - free, y + 1, WHITE)
        if y < cut:
            dots.box(end - cut, y, end - cut + y, y + 1, EDGE)
    dots.box(1, top, end, bottom, strip)
    dots.box(1, top, 2, bottom, side)
    if kind["short"]:
        rows = dots_word(kind["short"], size - 3, size)
        dots.art(rows, 2 + (size - 3 - len(rows[0])) // 2, first, {"1": INK})
    else:
        y, half = (top + bottom) // 2 - 1, size // 2
        dots.box(4, y, half + 1, y + 2, INK)
        dots.box(half + 2, y, size - 3, y + 2, INK)
    return dots.image


# ---- drawn on the grid

GRID = {  # the page, its corner, the strip, its darker edge, the height of small letters by the number of letters, the line
    24: dict(page=(2, 22), fold=6, strip=(7, 20), side=2, high=(7, 7, 6, 6), line=17, room=15.8),
    32: dict(page=(3, 29), fold=8, strip=(10, 27), side=2, high=(9, 9, 8, 7), line=23, room=21.2),
    40: dict(page=(4, 36), fold=10, strip=(13, 33), side=3, high=(11, 11, 10, 9), line=28, room=26.4),
    48: dict(page=(5, 43), fold=12, strip=(16, 40), side=3, high=(13, 13, 12, 11), line=34, room=32.0),
}


FINE = 8


@lru_cache(None)
def _rings(sign, weight):
    shape, step = letter(sign, weight)
    return [np.array(ring) for ring in shape.outlines(5)], step


def _places(text, em, close, weight):
    """Where the letters stand, `close` em nearer to each other or further apart than the font wants them."""
    out, x = [], 0.0
    for sign in text:
        out.append(x)
        x += (_rings(sign, weight)[1] / 1000 + close) * em
    return out


@lru_cache(None)
def best_word(text, size):
    """The word whose strokes stand on the dots: tried over its weight, the room between its letters and its place."""
    grid = GRID[size]
    top, bottom = grid["strip"]
    high, wide = grid["high"][len(text) - 1], size * FINE
    best = None
    while best is None:
        for weight in range(660, 900, 40):
            em = high / small_height(weight)
            for close in (-0.04, -0.025, -0.01, 0.005, 0.02, 0.035):
                rings = [[ring * em / 1000 + (x, grid["line"]) for ring in _rings(sign, weight)[0]]
                         for sign, x in zip(text, _places(text, em, close, weight))]
                every = np.concatenate([ring for one in rings for ring in one])
                (x0, y0), (x1, y1) = every.min(0), every.max(0)
                if x1 - x0 > grid["room"] or y0 < top + 0.4 or y1 > bottom - 0.2:
                    continue
                middle = (size + grid["side"]) / 2 - (x0 + x1) / 2
                fine = np.zeros((wide, wide), bool)
                for one in rings:
                    own = np.zeros_like(fine)
                    for ring in one:
                        image = Image.new("1", (wide, wide), 0)
                        ImageDraw.Draw(image).polygon([tuple(point) for point in (ring + (middle, 0)) * FINE - 0.5], fill=1)
                        own ^= np.asarray(image)
                    fine |= own
                for step in range(-4, 5):  # eighths of a dot
                    part = np.roll(fine, step, 1).reshape(size, FINE, size, FINE).mean((1, 3))
                    # How much of it falls between the dots; at the same sharpness heavier and nearer to the middle.
                    blur = (part * (1 - part)).sum() / part.sum() + 0.0025 * abs(step) - 0.00012 * (weight - 660)
                    if best is None or blur < best[0]:
                        best = (blur, weight, em, close, middle + step / FINE)
        high -= 0.5
    _, weight, em, close, x = best
    return union(letter(sign, weight)[0].scaled(em / 1000).moved(x + at, grid["line"]) for sign, at in zip(text, _places(text, em, close, weight)))


def file_drawn(ending, size):
    """The layers of a flat icon, in dots."""
    kind, grid, k = KINDS[ending], GRID[size], size / 32
    strip, side = GROUPS[kind["group"]]
    (x0, x1), fold, (top, bottom) = grid["page"], grid["fold"], grid["strip"]
    page = lambda i: Shape.rounded([(x0 + i, i), (x1 - fold - i * 0.4, i), (x1 - i, fold + i * 0.4), (x1 - i, size - i), (x0 + i, size - i)],
                                   [2.2 * k, 0.5, 0.5, 2.2 * k, 2.2 * k])
    layers = [(page(0), EDGE), (page(1), WHITE), (Shape.rounded([(x1 - fold, 0), (x1, fold), (x1 - fold, fold)], [0.4, 0.4, 1.6 * k]), EDGE)]
    if kind["group"] != "other" and size >= 32:
        layers.append((Shape.rect(x0 + 4, round(size / 10), 11 * k, 2, 0.6), "#DFE3E7"))
    layers.append((Shape.rect(x0, top, x1 - x0, bottom - top), strip))
    layers.append((Shape.rect(x0, top, grid["side"], bottom - top), side))
    if kind["short"]:
        layers.append((best_word(kind["short"], size), INK))
    else:
        high = round(size * 0.095)
        y = round((top + bottom - high) / 2)
        layers += [(Shape.rect(round(size * x), y, round(size * w), high, high * 0.3), INK) for x, w in ((0.235, 0.30), (0.59, 0.18))]
    return layers


def small_file(ending, size):
    return file_dots(ending, size) if size <= 20 else picture(file_drawn(ending, size), size, size)


# ---- the icon of the program

# On whole dots, without what nobody could see: the page, its corner, the strip, the black line on it, the lines of the text, how thick
# the bars are and how large their balls. In the taskbar the icon has 24 to 48 dots.
SIGN = {
    16: dict(page=(3, 0, 13, 16), fold=3, strip=(1, 6, 15, 11), ink=(5, 8, 11, 9), lines=((5, 3, 8, 4), (5, 13, 10, 14)), bar=1, ball=1.35),
    20: dict(page=(3, 0, 17, 20), fold=4, strip=(1, 8, 19, 14), ink=(5, 10, 15, 12), lines=((6, 3, 10, 4), (6, 5, 12, 6), (6, 16, 13, 17)), bar=1, ball=1.6),
    22: dict(page=(4, 0, 18, 22), fold=5, strip=(2, 9, 20, 15), ink=(6, 11, 16, 13), lines=((7, 3, 11, 4), (7, 6, 13, 7), (7, 18, 14, 19)), bar=1, ball=1.7),
    24: dict(page=(4, 0, 20, 24), fold=5, strip=(2, 9, 22, 17), ink=(6, 12, 18, 14), lines=((7, 4, 12, 6), (7, 19, 16, 21)), bar=2, ball=2.0),
    30: dict(page=(4, 1, 26, 29), fold=7, strip=(3, 12, 27, 20), ink=(7, 15, 22, 17), lines=((9, 6, 16, 8), (9, 24, 21, 26)), bar=2, ball=2.5),
    32: dict(page=(5, 1, 27, 31), fold=7, strip=(3, 13, 29, 21), ink=(8, 16, 24, 18), lines=((9, 5, 16, 7), (9, 9, 20, 11), (9, 25, 22, 27)), bar=2, ball=2.6),
    36: dict(page=(6, 1, 30, 35), fold=8, strip=(3, 14, 33, 24), ink=(9, 18, 27, 20), lines=((10, 6, 18, 8), (10, 10, 22, 12), (10, 28, 25, 30)), bar=2, ball=3.0),
    40: dict(page=(6, 1, 34, 39), fold=9, strip=(3, 16, 37, 27), ink=(10, 20, 30, 23), lines=((11, 7, 20, 9), (11, 12, 26, 14), (11, 31, 28, 33)), bar=2, ball=3.2),
    48: dict(page=(8, 2, 40, 46), fold=10, strip=(5, 20, 43, 32), ink=(12, 25, 36, 28), lines=((13, 9, 23, 12), (13, 15, 32, 18), (13, 37, 34, 40)), bar=3, ball=4.0),
}
AROUND, CORNER, LINE = "#8E9C95", "#C3CEC8", "#AEBBB5"


def small_sign(size):
    """The page upright on the dots, its corner and the balls round."""
    form = SIGN[size]
    (x0, y0, x1, y1), fold, k = form["page"], form["fold"], size / 30
    box = lambda x, y, right, foot: Shape.rect(x, y, right - x, foot - y)
    sheet = lambda i: Shape.rounded([(x0 + i, y0 + i), (x1 - fold - i * 0.4, y0 + i), (x1 - i, y0 + fold + i * 0.4), (x1 - i, y1 - i), (x0 + i, y1 - i)],
                                    [3 * k, 0.4, 0.4, 3 * k, 3 * k])
    layers = [(sheet(0), AROUND), (sheet(1), WHITE), (Shape.rounded([(x1 - fold, y0), (x1, y0 + fold), (x1 - fold, y0 + fold)], [0.3, 0.3, 1.4 * k]), CORNER)]
    layers += [(box(*line), LINE) for line in form["lines"]]
    (a, top, z, foot), bar, ball = form["strip"], form["bar"], form["ball"]
    up = 2 if size >= 24 else 1
    layers += [(box(a, top, z, foot), MINT), (box(*form["ink"]), INK), (box(a, top - up, a + bar, foot), DEEP), (box(z - bar, top, z, foot + up), DEEP)]
    layers += [(Shape.circle(a + bar / 2, top - up, ball), DEEP), (Shape.circle(z - bar / 2, foot + up, ball), DEEP)]
    return picture(layers, size, size)
