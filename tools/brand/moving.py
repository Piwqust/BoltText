"""Pictures that move, for the page of a release: SVG with the animation inside, so they are sharp at every size and weigh next to
nothing.

    python tools/brand/moving.py title <version> <folder>     the icon and the name, and a line of text that gets selected
    python tools/brand/moving.py title - docs/media           the same without a number, for the README
    python tools/brand/moving.py files <folder>               the icons of files, going through their endings

Each comes for a light page and for a dark one. Whoever wants no motion on the screen sees the last moment of it. Needs what make.py
needs.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import design  # noqa: E402
from shapes import Shape, layers_as_svg, number, union, word  # noqa: E402

SOFT = "cubic-bezier(.3,0,.1,1)"


def inner(layers, name):
    """The layers as a piece of a larger picture. `name` keeps their paints apart from those of others."""
    text = layers_as_svg(layers, (0, 0, 1, 1))
    text = text[text.index(">") + 1 : text.rindex("</svg>")]
    return text.replace('id="', f'id="{name}').replace("url(#", f"url(#{name}")


def group(content, kind="", style="", place=""):
    words = "".join(f' {key}="{value}"' for key, value in (("class", kind), ("style", style), ("transform", place)) if value)
    return f"<g{words}>{content}</g>"


def picture(wide, high, style, content, label):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {number(wide)} {number(high)}" role="img" aria-label="{label}">'
            f"<style>{style}@media (prefers-reduced-motion:reduce){{*{{animation:none!important}}}}</style>{content}</svg>\n")


def title(version, folder):
    """Lines are written, one of them is selected, and in the name beside it the same happens to "Text"."""
    layers = design.sign()
    # As `design.sign` puts them together.
    page, lines, strip, ink, pins = layers[:5], layers[5:8], layers[8:10], layers[10], layers[11:]
    left, right = pins[:2], pins[2:]
    x0, _, x1, _ = strip[1].shape.box
    long = x1 - x0
    style = (
        "g,path{transform-box:fill-box}"
        ".w{transform-origin:0 50%;animation:w 7s " + SOFT + " infinite backwards}"
        "@keyframes w{0%{transform:scaleX(0)}9%,94%{transform:none;opacity:1}100%{transform:none;opacity:0}}"
        ".s{transform-origin:0 50%;animation:s 7s " + SOFT + " infinite backwards}"
        "@keyframes s{0%,26%{transform:scaleX(0);opacity:1}42%,94%{transform:none;opacity:1}100%{transform:none;opacity:0}}"
        ".a{transform-origin:50% 100%;animation:a 7s " + SOFT + " infinite backwards}"
        "@keyframes a{0%,21%{transform:scaleY(0);opacity:1}27%,94%{transform:none;opacity:1}100%{transform:none;opacity:0}}"
        ".b{animation:b 7s " + SOFT + " infinite backwards}"
        ".n{animation:n 7s " + SOFT + " infinite backwards}"
        "@keyframes b{0%,24%{transform:translateX(" + number(-long) + "px);opacity:0}26%{transform:translateX(" + number(-long) + "px);opacity:1}"
        "42%,94%{transform:none;opacity:1}100%{transform:none;opacity:0}}"
    )
    icon = inner(page, "p")
    icon += "".join(group(inner([line], f"l{n}"), "w", f"animation-delay:{n * 0.16:.2f}s") for n, line in enumerate([*lines[:2], lines[2]]))
    icon += group(inner(strip, "s"), "s") + group(inner([ink], "i"), "w", "animation-delay:.3s")
    icon += group(inner(left, "a"), "a") + group(inner(right, "b"), "b")
    name = design.name(64)
    tx0, _, tx1, _ = name["strip"].box
    style += ("@keyframes n{0%,30%{transform:translateX(" + number(tx0 - tx1) + "px);opacity:0}32%{transform:translateX(" + number(tx0 - tx1) + "px);opacity:1}"
              "48%,94%{transform:none;opacity:1}100%{transform:none;opacity:0}}"
              ".t{animation-delay:.42s}")
    said = word(version, 23, weight=600) if version else None
    for look, colour, bars, dim in (("light", design.INK, design.DEEP, "#5D6B65"), ("dark", "#F4F6F5", "#F4F6F5", "#93A39C")):
        # What is selected has dark letters on the marker, on a dark page too: the same word once more, cut by the strip that comes.
        strip_of_name = f'<path class="s t" fill="{design.MINT}" d="{name["strip"].d}"/>'
        cut = f'<clipPath id="c"><path class="s t" d="{name["strip"].d}"/></clipPath>'
        words = (name["bolt"].fill(colour) + name["text"].fill(colour) + cut + strip_of_name + f'<g clip-path="url(#c)">{name["text"].fill(design.INK)}</g>'
                 + group(union(name["pins"][:2]).fill(bars), "a t") + group(union(name["pins"][2:]).fill(bars), "n"))
        text = picture(560, 150, style, group(icon, place="translate(14 10) scale(1.3)") + group(words, place=f"translate(170 {88 if said else 100})")
                       + (group(said.fill(dim), place="translate(173 128)") if said else ""), f"BoltText {version}".strip())
        (folder / f"title-{look}.svg").write_text(text, "utf8", newline="\n")


ROLLS = ("md log css xml", "txt json rs sql", "yml srt toml py", "ini tex js sh")


def files(folder):
    """Four pages, and the strip on each rolls on to the next ending."""
    rows = [roll.split() for roll in ROLLS]
    count = len(rows[0])
    top, bottom = design.STRIP
    # A little apart: side by side the edge of one would shine through at the other.
    high, each, apart = bottom - top, 1.7, bottom - top + 1.5
    stops = []
    for n in range(count):
        stops.append(f"{number(100 * n / count)}%,{number(100 * (n + 0.72) / count)}%{{transform:translateY({number(-n * apart)}px)}}")
    stops.append(f"100%{{transform:translateY({number(-count * apart)}px)}}")
    style = f".r{{animation:r {number(count * each)}s cubic-bezier(.5,0,.1,1) infinite}}@keyframes r{{{''.join(stops)}}}"
    out, step = "", 104
    x0, x1 = design.PAGE["x0"], design.PAGE["x1"]
    out += f'<clipPath id="k"><rect x="{x0}" y="{top}" width="{number(x1 - x0)}" height="{number(high)}"/></clipPath>'
    for at, row in enumerate(rows):
        layers = [design.file(ending) for ending in row]
        # The page and its lines are the same on all of them; the last three are the strip, its edge and the word.
        page = inner(layers[0][:-3], f"p{at}")
        roll = "".join(group(inner(one[-3:], f"f{at}{n}"), place=f"translate(0 {number(n * apart)})") for n, one in enumerate([*layers, layers[0]]))
        rolled = group(group(roll, "r", f"animation-delay:{at * 0.13:.2f}s"), place="").replace("<g>", '<g clip-path="url(#k)">', 1)
        out += group(page + rolled, place=f"translate({number(at * step)} 0)")
    (folder / "files.svg").write_text(picture(3 * step + 100, 100, style, out, "Icons of files"), "utf8", newline="\n")


if __name__ == "__main__":
    what, *more = sys.argv[1:] or [""]
    if what == "title" and len(more) == 2:
        title(more[0].strip("-"), Path(more[1]))
    elif what == "files" and more:
        files(Path(more[0]))
    else:
        sys.exit(__doc__)
