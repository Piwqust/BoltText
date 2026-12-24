"""Cuts the fonts BoltText carries out of open fonts (OFL) that are on this computer.

Only the letters stay (Latin, Cyrillic, Greek, punctuation, arrows, maths, boxes): the icons of the
Nerd Fonts patch and the rarer scripts go, Windows' own fonts stand in for those.
"""
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
user = Path(sys.argv[2])  # the folder with Inter and JetBrains Mono
serif = Path(sys.argv[3])  # the folder with Noto Serif

KEEP = [
    (0x20, 0x7E), (0xA0, 0x24F), (0x250, 0x2FF), (0x300, 0x36F), (0x370, 0x3FF), (0x400, 0x52F),
    (0x1E00, 0x1EFF), (0x2000, 0x206F), (0x2070, 0x209F), (0x20A0, 0x20CF), (0x2100, 0x214F),
    (0x2150, 0x218F), (0x2190, 0x21FF), (0x2200, 0x22FF), (0x2300, 0x23FF), (0x2500, 0x259F),
    (0x25A0, 0x25FF), (0x2713, 0x2717), (0x27E0, 0x27FF), (0xFB00, 0xFB06), (0xFFFD, 0xFFFD),
]
CODES = [c for a, b in KEEP for c in range(a, b + 1)]


def rename(font, family, style, weight, italic):
    name = font["name"]
    full = f"{family} {style}"
    for record in list(name.names):
        if record.nameID in (16, 17, 21, 22, 25):
            name.removeNames(nameID=record.nameID)
    ribbi = style in ("Regular", "Bold", "Italic", "Bold Italic")
    for platform in ((3, 1, 0x409), (1, 0, 0)):
        name.setName(family if ribbi else f"{family} {style.replace(' Italic', '')}", 1, *platform)
        name.setName(style if ribbi else ("Italic" if italic else "Regular"), 2, *platform)
        name.setName(full, 4, *platform)
        name.setName(full.replace(" ", "") if style == "Regular" else f"{family.replace(' ', '')}-{style.replace(' ', '')}", 6, *platform)
        if not ribbi:
            name.setName(family, 16, *platform)
            name.setName(style, 17, *platform)
    os2 = font["OS/2"]
    os2.usWeightClass = weight
    bold = weight == 700
    os2.fsSelection = (os2.fsSelection & ~0b1100001) | (1 if italic else 0) | (32 if bold else 0)
    if not bold and not italic:
        os2.fsSelection |= 64
    font["head"].macStyle = (1 if bold else 0) | (2 if italic else 0)


def cut(source, target, family, style, weight, italic, axes=None):
    font = TTFont(source)
    if axes:
        font = instancer.instantiateVariableFont(font, axes)
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    options.hinting = True
    options.glyph_names = False
    cutter = subset.Subsetter(options)
    cutter.populate(unicodes=CODES)
    cutter.subset(font)
    rename(font, family, style, weight, italic)
    # With it Windows calls the family something else and does not find it.
    if "STAT" in font:
        del font["STAT"]
    font.save(out / target)
    print(target, (out / target).stat().st_size // 1024, "KB", len(font.getBestCmap()), "letters")


inter, inter_i = user / "InterVariable.ttf", user / "InterVariable-Italic.ttf"
for style, weight in (("Regular", 400), ("Medium", 500), ("SemiBold", 600), ("Bold", 700)):
    cut(inter, f"Inter-{style}.ttf", "Inter", style, weight, False, {"wght": weight, "opsz": 14})
cut(inter_i, "Inter-Italic.ttf", "Inter", "Italic", 400, True, {"wght": 400, "opsz": 14})
cut(inter_i, "Inter-BoldItalic.ttf", "Inter", "Bold Italic", 700, True, {"wght": 700, "opsz": 14})

for style, weight in (("SemiBold", 600), ("Bold", 700)):
    cut(inter, f"InterDisplay-{style}.ttf", "Inter Display", style, weight, False, {"wght": weight, "opsz": 32})

mono = "JetBrainsMonoNerdFontMono-"
for file, style, weight, italic in (
    ("Regular", "Regular", 400, False), ("Bold", "Bold", 700, False),
    ("Italic", "Italic", 400, True), ("BoldItalic", "Bold Italic", 700, True),
):
    cut(user / f"{mono}{file}.ttf", f"JetBrainsMono-{file}.ttf", "JetBrains Mono", style, weight, italic)
    cut(serif / f"NotoSerif-{file}.ttf", f"NotoSerif-{file}.ttf", "Noto Serif", style, weight, italic)
