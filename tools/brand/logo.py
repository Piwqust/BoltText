"""Writes the mark and the word "Letterpin" as SVG, with the letters as shapes: no font is needed to show them.

    py tools/brand/logo.py        -> docs/media/{icon,logo-light,logo-dark}.svg

The same mark is drawn by crates/app/src/icon.rs for the program itself. Keep the two alike.
"""
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/media"
FONT = TTFont(ROOT / "crates/app/assets/fonts/InterDisplay-Bold.ttf")
INK, PAPER, RED = "#1B2420", "#F6F2E9", "#F0492F"

DEFS = """<defs>
<linearGradient id="sheet" x1=".2" y1="0" x2=".67" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#F1EBDC"/></linearGradient>
<radialGradient id="head" cx=".35" cy=".3" r=".8"><stop stop-color="#FF7A5C"/><stop offset=".55" stop-color="#F0492F"/><stop offset="1" stop-color="#D4321F"/></radialGradient>
</defs>"""


def sheet(edge, round_):
    a, b, k = edge, 64 - edge, round_ * 0.42
    n = lambda v: f"{v:.2f}".rstrip("0").rstrip(".")
    p = lambda *v: " ".join(n(x) for x in v)
    r = round_
    return (f"M{p(a + r, a)}H{n(b - r)}C{p(b - k, a, b, a + k, b, a + r)}V{n(b - r)}C{p(b, b - k, b - k, b, b - r, b)}"
            f"H{n(a + r)}C{p(a + k, b, a, b - k, a, b - r)}V{n(a + r)}C{p(a, a + k, a + k, a, a + r, a)}Z")


def mark():
    return (f'<path d="{sheet(2, 14.5)}" fill="url(#sheet)"/>'
            f'<path d="{sheet(2.6, 13.9)}" fill="none" stroke="#3B2F12" stroke-opacity=".165" stroke-width="1.2"/>'
            f'<path d="M12 41.6H24.4M39.6 41.6H52" stroke="{INK}" stroke-opacity=".85" stroke-width="5.4" stroke-linecap="round"/>'
            f'<path d="M28.3 20H35.7L33.7 52.4C33.5 55.3 30.5 55.3 30.3 52.4Z" fill="{INK}"/>'
            f'<circle cx="32" cy="18.2" r="8.8" fill="url(#head)"/>'
            f'<ellipse cx="29" cy="15.1" rx="2.6" ry="1.8" fill="#fff" fill-opacity=".42" transform="rotate(-32 29 15.1)"/>')


def word(colour, x, baseline, size):
    glyphs, names, scale = FONT.getGlyphSet(), FONT.getBestCmap(), size / FONT["head"].unitsPerEm
    out = []
    for letter in "Letterpin":
        # The i is the pin: a needle under a red head.
        name = names[ord("ı")] if letter == "i" else names[ord(letter)]
        if letter == "i":
            pen = BoundsPen(glyphs)
            glyphs[name].draw(pen)
            left, _, right, top = (v * scale for v in pen.bounds)
            mid, half, r = x + (left + right) / 2, (right - left) / 2, (right - left) * 0.86
            out.append(f'<path d="M{mid - half:.2f} {baseline - top:.2f}H{mid + half:.2f}L{mid + half * .42:.2f} {baseline + size * .05:.2f}'
                       f'Q{mid:.2f} {baseline + size * .1:.2f} {mid - half * .42:.2f} {baseline + size * .05:.2f}Z" fill="{colour}"/>'
                       f'<circle cx="{mid:.2f}" cy="{baseline - top - r * 1.02:.2f}" r="{r:.2f}" fill="{RED}"/>')
        else:
            pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
            glyphs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, x, baseline)))
            out.append(f'<path d="{pen.getCommands()}" fill="{colour}"/>')
        x += glyphs[name].width * scale * 0.985
    return "".join(out), x


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "icon.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{DEFS}{mark()}</svg>\n', "utf8")
    for name, colour in (("light", INK), ("dark", PAPER)):
        letters, end = word(colour, 78, 45.5, 46)
        (OUT / f"logo-{name}.svg").write_text(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {end + 2:.0f} 64" role="img" aria-label="Letterpin">{DEFS}{mark()}{letters}</svg>\n', "utf8")


if __name__ == "__main__":
    main()
