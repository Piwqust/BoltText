"""Outlines: shapes that can be joined and cut, letters as shapes, and pictures of them. No browser, no window.

Needs skia-pathops, uharfbuzz, fontTools, numpy, scipy and Pillow.
"""
import math
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

import numpy as np
import pathops
import uharfbuzz as hb
from fontTools.pens.transformPen import TransformPen
from PIL import Image, ImageDraw
from scipy.ndimage import gaussian_filter

HERE = Path(__file__).resolve().parent
FONT = HERE / "Onest.ttf"


def number(value):
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


class Shape:
    """A set of closed outlines, y down."""

    def __init__(self, path=None):
        self.path = path or pathops.Path()

    # ---- building

    @staticmethod
    def rounded(points, radius=0.0):
        """A polygon with rounded corners; `radius` is one number or one for every corner."""
        count = len(points)
        radii = radius if isinstance(radius, (list, tuple)) else [radius] * count
        path = pathops.Path()
        pen = path.getPen()
        for i, (x, y) in enumerate(points):
            r = radii[i]
            go = pen.lineTo if i else pen.moveTo
            if r <= 0:
                go((x, y))
                continue
            (ax, ay), (bx, by) = points[i - 1], points[(i + 1) % count]
            la, lb = math.hypot(ax - x, ay - y), math.hypot(bx - x, by - y)
            ux, uy, vx, vy = (ax - x) / la, (ay - y) / la, (bx - x) / lb, (by - y) / lb
            half = math.acos(max(-0.9999, min(0.9999, ux * vx + uy * vy))) / 2
            cut = min(r / math.tan(half), la / 2, lb / 2)
            r = cut * math.tan(half)
            k = 4 / 3 * math.tan((math.pi - 2 * half) / 4) * r
            start, end = (x + ux * cut, y + uy * cut), (x + vx * cut, y + vy * cut)
            go(start)
            pen.curveTo((start[0] - ux * k, start[1] - uy * k), (end[0] - vx * k, end[1] - vy * k), end)
        pen.closePath()
        return Shape(path)

    @staticmethod
    def rect(x, y, w, h, r=0.0):
        return Shape.rounded([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], r)

    @staticmethod
    def circle(cx, cy, r):
        k = 0.5522847498 * r
        path = pathops.Path()
        pen = path.getPen()
        pen.moveTo((cx + r, cy))
        pen.curveTo((cx + r, cy + k), (cx + k, cy + r), (cx, cy + r))
        pen.curveTo((cx - k, cy + r), (cx - r, cy + k), (cx - r, cy))
        pen.curveTo((cx - r, cy - k), (cx - k, cy - r), (cx, cy - r))
        pen.curveTo((cx + k, cy - r), (cx + r, cy - k), (cx + r, cy))
        pen.closePath()
        return Shape(path)

    @staticmethod
    def bar(a, b, width):
        """A line from `a` to `b` with straight ends."""
        long = math.hypot(b[0] - a[0], b[1] - a[1])
        nx, ny = -(b[1] - a[1]) / long * width / 2, (b[0] - a[0]) / long * width / 2
        return Shape.rounded([(a[0] + nx, a[1] + ny), (b[0] + nx, b[1] + ny), (b[0] - nx, b[1] - ny), (a[0] - nx, a[1] - ny)])

    @staticmethod
    def tile(x, y, w, round_=0.2237):
        """The rounded square of macOS: its edges are straight, and its corners begin softly."""
        r = round_ * w
        a, b, c, d, e, f, g = (r * k for k in (1.52866498, 1.08849296, 0.86840694, 0.63149379, 0.07491139, 0.37282383, 0.16905956))
        path = pathops.Path()
        pen = path.getPen()
        corners = [lambda p, q: (x + w - p, y + q), lambda p, q: (x + w - q, y + w - p), lambda p, q: (x + p, y + w - q), lambda p, q: (x + q, y + p)]
        pen.moveTo((x + a, y))
        for at in corners:
            pen.lineTo(at(a, 0))
            pen.curveTo(at(b, 0), at(c, 0), at(d, e))
            pen.curveTo(at(f, g), at(g, f), at(e, d))
            pen.curveTo(at(0, c), at(0, b), at(0, a))
        pen.closePath()
        return Shape(path)

    # ---- changing

    def _with(self, other, how):
        path = pathops.op(pathops.Path(self.path), pathops.Path(other.path), how, fix_winding=True)
        path.convertConicsToQuads()
        return Shape(path)

    def __add__(self, other):
        return self._with(other, pathops.PathOp.UNION)

    def __sub__(self, other):
        return self._with(other, pathops.PathOp.DIFFERENCE)

    def __and__(self, other):
        return self._with(other, pathops.PathOp.INTERSECTION)

    def clean(self):
        path = pathops.Path(self.path)
        path.simplify(fix_winding=True)
        path.convertConicsToQuads()
        return Shape(path)

    def grown(self, by):
        line = pathops.Path(self.path)
        line.stroke(abs(by) * 2, pathops.LineCap.BUTT_CAP, pathops.LineJoin.ROUND_JOIN, 6)
        line.convertConicsToQuads()
        return self + Shape(line).clean() if by > 0 else self - Shape(line).clean()

    def turned(self, a, b, c, d, e, f):
        path = pathops.Path()
        self.path.draw(TransformPen(path.getPen(), (a, b, c, d, e, f)))
        return Shape(path)

    def moved(self, x=0.0, y=0.0):
        return self.turned(1, 0, 0, 1, x, y)

    def scaled(self, x, y=None, cx=0.0, cy=0.0):
        y = x if y is None else y
        return self.turned(x, 0, 0, y, cx - cx * x, cy - cy * y)

    def leaning(self, degrees, cy=0.0):
        """Leans to the right, as italic letters do; what lies at `cy` stays."""
        t = math.tan(math.radians(degrees))
        return self.turned(1, 0, -t, 1, t * cy, 0)

    # ---- reading

    @property
    def box(self):
        return self.path.bounds

    def outlines(self, steps=9):
        """Every closed outline as a list of points; curves are cut into chords."""
        out, now = [], []

        def quad(a, b, c):
            for i in range(1, steps + 1):
                t = i / steps
                now.append(tuple((1 - t) ** 2 * p + 2 * (1 - t) * t * q + t * t * r for p, q, r in zip(a, b, c)))

        for verb, points in self._segments():
            if verb == "moveTo":
                now = [points[0]]
            elif verb == "lineTo":
                now.append(points[0])
            elif verb == "curveTo":
                a, (b, c, d) = now[-1], points
                for i in range(1, steps + 1):
                    t = i / steps
                    u = 1 - t
                    now.append(tuple(u**3 * p + 3 * u * u * t * q + 3 * u * t * t * r + t**3 * s for p, q, r, s in zip(a, b, c, d)))
            elif verb == "quadTo":
                quad(now[-1], *points)
            else:
                ring = []
                for p in now:
                    if not ring or math.hypot(p[0] - ring[-1][0], p[1] - ring[-1][1]) > 0.02:
                        ring.append(p)
                if len(ring) > 1 and math.hypot(ring[0][0] - ring[-1][0], ring[0][1] - ring[-1][1]) < 0.02:
                    ring.pop()
                if len(ring) > 2:
                    out.append(ring)
                now = []
        return out

    def _segments(self):
        """The parts of the path; runs of TrueType curves are spelt out."""
        for verb, points in self.path.segments:
            if verb != "qCurveTo":
                yield verb, points
                continue
            points = list(points)
            if points[-1] is None:  # no point on the curve at all
                ring = points[:-1]
                first = ((ring[-1][0] + ring[0][0]) / 2, (ring[-1][1] + ring[0][1]) / 2)
                yield "moveTo", [first]
                points = [*ring, first]
            while len(points) > 2:
                middle = ((points[0][0] + points[1][0]) / 2, (points[0][1] + points[1][1]) / 2)
                yield "quadTo", [points[0], middle]
                points = points[1:]
            yield ("quadTo" if len(points) == 2 else "lineTo"), points

    @property
    def d(self):
        """The path as SVG writes it."""
        signs = {"moveTo": "M", "lineTo": "L", "curveTo": "C", "quadTo": "Q"}
        out = ""
        for verb, points in self._segments():
            out += signs[verb] + " ".join(f"{number(x)} {number(y)}" for x, y in points) if verb in signs else "Z"
        return out

    def fill(self, colour):
        return f'<path fill="{colour}" d="{self.d}"/>'


def union(shapes):
    out = Shape()
    for shape in shapes:
        out = out + shape
    return out


# ---- letters


@lru_cache(None)
def _font(weight):
    font = hb.Font(hb.Face(hb.Blob.from_file_path(str(FONT))))
    font.set_variations({"wght": weight})
    return font


@lru_cache(None)
def letter(sign, weight):
    """One letter, 1000 to the em, on the line 0, and how far it goes."""
    font = _font(weight)
    buffer = hb.Buffer()
    buffer.add_str(sign)
    buffer.guess_segment_properties()
    hb.shape(font, buffer, {"liga": False})
    glyph, place = buffer.glyph_infos[0].codepoint, buffer.glyph_positions[0]
    path = pathops.Path()
    font.draw_glyph_with_pen(glyph, path.getPen())
    k = 1000 / font.face.upem
    return Shape(path).turned(k, 0, 0, -k, 0, 0).clean(), place.x_advance * k


@lru_cache(None)
def small_height(weight):
    """How high the small letters are, in em."""
    box = letter("x", weight)[0].box
    return (box[3] - box[1]) / 1000


def _reach(shape, top, bottom, side, rows=60):
    """The outermost point of a letter in every row: how near the next one may come."""
    rings, out = shape.outlines(), []
    for i in range(rows):
        y = top + (bottom - top) * (i + 0.5) / rows
        cut = [ax + (bx - ax) * (y - ay) / (by - ay) for ring in rings for (ax, ay), (bx, by) in zip(ring, ring[1:] + ring[:1]) if (ay > y) != (by > y)]
        out.append((max(cut) if side > 0 else min(cut)) if cut else None)
    return out


def word(text, size, gap=0.030, weight=800, wide=1.0):
    """A word whose letters never touch: the places of the font, a little closer, moved apart where less than `gap` em would
    be left between two letters."""
    out, x, before, close = Shape(), 0.0, None, 0.018 * size
    top, bottom = -0.80 * size, 0.24 * size
    for sign in text:
        shape, step = letter(sign, weight)
        shape = shape.scaled(size / 1000 * wide, size / 1000)
        at = x
        if before is not None:
            a, b = _reach(before, top, bottom, 1), _reach(shape, top, bottom, -1)
            near = 99.0
            for i, p in enumerate(a):
                beside = [q for q in b[max(0, i - 2):i + 3] if q is not None]
                if p is not None and beside:
                    near = min(near, min(beside) + at - p)
            at += max(0.0, gap * size - (near - close)) - close
        before = shape.moved(at)
        out = out + before
        x = at + step * size / 1000 * wide
    return out


# ---- flat pictures


def colour(text):
    return tuple(int(text[i:i + 2], 16) for i in (1, 3, 5))


def cover(shape, size, field=100.0, fine=8):
    """How much of every dot of a picture of `size` x `size` a shape covers."""
    k = size * fine / field
    out = np.zeros((size * fine, size * fine), bool)
    for ring in shape.outlines(6 if size <= 64 else 24):
        one = Image.new("1", (size * fine, size * fine), 0)
        ImageDraw.Draw(one).polygon([(x * k - 0.5, y * k - 0.5) for x, y in ring], fill=1)
        out ^= np.asarray(one)
    return out.reshape(size, fine, size, fine).mean((1, 3))


def picture(layers, size, field=100.0):
    """Shapes with their colours, the lowest first, as a picture on nothing."""
    seen, alpha = np.zeros((size, size, 3)), np.zeros((size, size))
    for shape, paint in layers:
        part = cover(shape, size, field)
        seen = seen * (1 - part[..., None]) + np.array(colour(paint)) * part[..., None]
        alpha = alpha * (1 - part) + part
    rgb = np.where(alpha[..., None] > 0, seen / np.maximum(alpha, 1e-6)[..., None], 0)
    return Image.fromarray(np.dstack([rgb, alpha * 255]).round().clip(0, 255).astype("uint8"), "RGBA")


@dataclass
class Layer:
    """A shape with its paint: one colour, two of them from the top to the bottom, or a `Ball`. `alpha`: how much it covers.
    `blur`: it is a shadow, so soft."""
    shape: Shape
    paint: object
    alpha: float = 1.0
    blur: float = 0.0


@dataclass
class Slope:
    """From one colour to another, from one point of the field to another."""
    colours: tuple
    a: tuple
    b: tuple

    def at(self, x, y):
        (ax, ay), (bx, by) = self.a, self.b
        part = ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2)
        return np.clip(part, 0, 1), (0.0, 1.0)


@dataclass
class Ball:
    """Round: the light falls on it from above on the left."""
    colours: tuple
    middle: tuple
    r: float

    def at(self, x, y):
        far = np.hypot(x - (self.middle[0] - 0.28 * self.r), y - (self.middle[1] - 0.4 * self.r)) / (1.6 * self.r)
        return np.clip(far, 0, 1), (0.0, 0.55, 1.0)


def down(shape, colours):
    """The paint of a shape that goes over from one colour at its top to another at its foot."""
    x0, y0, _, y1 = shape.box
    return Slope(colours, (x0, y0), (x0, y1))


def painted(layers, size, field=100.0):
    """The layers, the lowest first, as a picture on nothing."""
    k = field / size
    y, x = np.mgrid[0:size, 0:size] * k + k / 2
    seen, alpha = np.zeros((size, size, 3)), np.zeros((size, size, 1))
    for layer in layers:
        part = cover(layer.shape, size, field, 8 if size <= 256 else 4)
        part = gaussian_filter(part, layer.blur / k) if layer.blur else part
        part = part[..., None] * layer.alpha
        if isinstance(layer.paint, str):
            own = np.array(colour(layer.paint), float)
        else:
            share, stops = layer.paint.at(x, y)
            own = np.dstack([np.interp(share, stops, band) for band in zip(*map(colour, layer.paint.colours))])
        seen, alpha = seen * (1 - part) + own * part, alpha * (1 - part) + part
    rgb = np.where(alpha > 0, seen / np.maximum(alpha, 1e-6), 0)
    return Image.fromarray(np.dstack([rgb, alpha * 255]).round().clip(0, 255).astype("uint8"), "RGBA")


def layers_as_svg(layers, box, more=""):
    """The same as a picture that has no size."""
    defs, out = "", ""
    for at, layer in enumerate(layers):
        paint, more_of_it = layer.paint, ""
        if not isinstance(paint, str):
            _, stops = paint.at(np.zeros(1), np.zeros(1))
            stops = "".join(f'<stop offset="{number(stop)}" stop-color="{one}"/>' for stop, one in zip(stops, paint.colours))
            if isinstance(paint, Slope):
                places = zip(("x1", "y1", "x2", "y2"), (*paint.a, *paint.b))
                kind = "linearGradient"
            else:
                (cx, cy), r = paint.middle, paint.r
                places, kind = zip(("cx", "cy", "r"), (cx - 0.28 * r, cy - 0.4 * r, 1.6 * r)), "radialGradient"
            places = " ".join(f'{name}="{number(value)}"' for name, value in places)
            defs += f'<{kind} id="p{at}" gradientUnits="userSpaceOnUse" {places}>{stops}</{kind}>'
            paint = f"url(#p{at})"
        if layer.blur:
            defs += f'<filter id="s{at}" x="-20%" y="-60%" width="140%" height="220%"><feGaussianBlur stdDeviation="{number(layer.blur)}"/></filter>'
            more_of_it += f' filter="url(#s{at})"'
        if layer.alpha < 1:
            more_of_it += f' opacity="{number(layer.alpha)}"'
        out += f'<path fill="{paint}"{more_of_it} d="{layer.shape.d}"/>'
    return svg(f"<defs>{defs}</defs>{out}", box, more)


def svg(markup, box, more=""):
    x0, y0, x1, y1 = box
    view = " ".join(map(number, (x0, y0, x1 - x0, y1 - y0)))
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}"{more}>{markup}</svg>\n'
