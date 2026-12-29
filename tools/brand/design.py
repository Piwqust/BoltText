"""What BoltText looks like, decided in one place: the colours, the icon of the program, its name, and what stands on the icon of
every kind of file. Everything is drawn in a field of 100 x 100, y down.

The idea: a page with text. On the icon of the program one of its lines is selected, with a bar and a ball at both ends. On a file a
strip of the same marker lies over the page, and on it stands the ending. In the name of the program it is "Text" that is selected.
"""
import math

from shapes import Ball, Layer, Shape, Slope, down, small_height, union, word

INK, WHITE = "#12171A", "#FFFFFF"
MINT, DEEP = "#5BE79F", "#008F50"
# A line of text that nobody has to read.
GREY = "#C3CCC8"
# The marker, and its darker edge. A colour says what kind of file it is.
GROUPS = {
    "md": (MINT, DEEP),
    "text": ("#FFD24A", "#C98A00"),
    "data": ("#7DBBFF", "#1668DC"),
    "code": ("#BBA2FF", "#6737E0"),
    "pdf": ("#FF9189", "#D9221C"),
    "other": ("#C6CAD1", "#5F646D"),
}

# ---- the kinds of files

KINDS = {}


def add(group, names, large=True):
    """`names`: an ending, or ending=word, or ending=word=short. The word stands on the large icons, the short one on those up to
    48 dots. `large`: Windows shows it too, and not only the window of BoltText."""
    for name in names.split():
        ending, *rest = name.split("=")
        long = rest[0] if rest and rest[0] else ending
        short = rest[1] if len(rest) > 1 else long
        assert len(long) <= 6 and len(short) <= 4 and ending not in KINDS, name
        KINDS[ending] = dict(group=group, word=long, short=short, large=large)


# Those of packaging/windows/types.txt.
add("md", "md markdown=md mdown=md mkd=md mkdn=md mdwn=md mdtxt=md mdtext=md mdx rmd qmd")
add("text", "txt text=txt log rst adoc asciidoc=adoc org tex bib nfo diz me=txt readme=txt srt vtt ass sub lrc diff patch=patch=diff po asc ttml")
add("data", """ini inf cfg conf config=conf cnf properties=prop env editorconfig=conf gitignore=git gitattributes=git gitmodules=git
    npmrc=npm toml yaml yml json jsonc=jsonc=json json5=json5=json jsonl=jsonl=json ndjson=ndjson=json geojson=geo webmanifest=json
    xml xsd xsl xslt plist=plist=plst tsv tab lock props=props=prop targets=targ desktop=desk service=serv""")
add("code", """sql rs c h cpp hpp cc cxx hh cs java kt kts swift=swift=swft go rb php pl pm lua r jl dart scala=scala=scal
    groovy=groovy=grvy gradle=gradle=grdl hs ml fs ex exs erl clj lisp el nim zig v d pas asm s vb f90 m mm py pyi js mjs cjs jsx tsx
    vue svelte=svelte=svlt astro=astro=astr css scss sass less styl ps1 psm1=ps1 psd1=ps1 sh bash zsh fish cmake=cmake=cmak mk make
    dockerfile=docker=dock glsl hlsl wgsl vert frag proto=proto=prot graphql=gql tf hcl nix""")
# Endings nobody knows: the colour of the kind, and words that cannot be read.
KINDS |= {f"any-{group}": dict(group=group, word="", short="", large=True) for group in ("text", "data", "code")}
KINDS["blank"] = dict(group="other", word="", short="", large=False)
# The rest belongs to other programs. The window of BoltText shows it all the same.
add("md", "mdc", False)
add("text", "rtf ics vcf eml", False)
add("data", "csv reg ipynb=ipynb=nb csproj=proj vcxproj=proj sln", False)
add("code", """ts html htm=html svg bat cmd vbs ahk iss nsi jsp asp aspx ejs hbs pug twig cu metal=metal=metl qml tcl sol sv vhd hx rkt
    scm cl wat""", False)
add("pdf", "pdf", False)
add("other", """png jpg jpeg=jpg gif webp bmp ico tif tiff=tif avif heic psd ai eps fig indd aep mogrt=mogrt=mog prproj=prproj=prpr
    blend=blend=blnd c4d fbx glb gltf stl usd usdz obj ttf otf woff woff2=woff mp3 wav flac ogg m4a mp4 mov mkv avi webm zip rar 7z gz xz
    tar iso jar msi exe dll dmg apk deb rpm doc docx xls xlsx ppt pptx odt ods epub db sqlite=sqlite=db dat bin lnk pdb lib so o a
    wasm class=class=clas""", False)

_first = {}
for _ending, _kind in KINDS.items():
    _first.setdefault((_kind["group"], _kind["word"], _kind["short"]), _ending)


def look(ending):
    """The picture of an ending. Several endings share one, and the first of them gives it its name."""
    kind = KINDS[ending]
    return _first[(kind["group"], kind["word"], kind["short"])]


PICTURES = list(dict.fromkeys(look(ending) for ending in KINDS))
LARGE = [name for name in PICTURES if KINDS[name]["large"]]

# ---- a page

PAGE = dict(x0=15.6, x1=84.4, y0=5.5, y1=94.5, fold=19.5, r=9.4)
STRIP = (37.5, 71.1)


def pin(top, bottom, ball, up):
    """The bar at one end of the selection, and its ball: above it at the start, below it at the end."""
    (x, y), (x1, y1) = (top, bottom) if up else (bottom, top)
    long = math.hypot(x1 - x, y1 - y)
    k = ball * 0.62 / long
    return dict(line=[top, bottom], ball=(x - (x1 - x) * k, y - (y1 - y) * k))


def pin_shapes(pins, bar, ball):
    return [shape for p in pins for shape in (Shape.bar(*p["line"], bar), Shape.circle(*p["ball"], ball))]


def line(x, y, w, colour=GREY, high=5.9):
    return Layer(Shape.rect(x, y, w, high, high / 2), colour)


def page(edge=0.8, much=0.18):
    """An empty page with its corner folded over. `edge`: a white one on a white ground needs a line round it, one dot at the least."""
    x0, x1, y0, y1, fold, r = (PAGE[k] for k in ("x0", "x1", "y0", "y1", "fold", "r"))
    sheet = Shape.rounded([(x0, y0), (x1 - fold, y0), (x1, y0 + fold), (x1, y1), (x0, y1)], [r, 0.8, 0.8, r, r])
    corner = Shape.rounded([(x1 - fold, y0), (x1, y0 + fold), (x1 - fold, y0 + fold)], [0.6, 0.6, 6.2])
    turned = Slope(("#C9D3CE", "#F7FAF9"), (x1 - fold * 0.4, y0 + fold * 0.4), (x1 - fold, y0 + fold))
    return [Layer(sheet.moved(0, 1.7), "#000000", 0.28, 1.8), Layer(sheet.grown(edge), "#10201A", much), Layer(sheet, down(sheet, ("#FFFFFF", "#E9EFEC"))),
            Layer(corner.grown(0.4) & sheet, "#10201A", 0.13), Layer(corner, turned)]


def in_strip(text, cx, top, bottom, wide, size, edge=2.7, low=1.4):
    """A word in a strip: as large as `size`, or as `wide` lets it be. Its small letters stand in the middle, a little lower,
    unless a stem or a tail would come nearer to the edge than `edge`."""
    narrow, weight = (1.0, 800) if len(text) <= 3 else (0.94, 830)
    shape = word(text, 100, weight=weight, wide=narrow)
    x0, y0, x1, y1 = shape.box
    k = min(size / 100, wide / (x1 - x0), (bottom - top - 2 * edge) / (y1 - y0))
    y = (top + bottom) / 2 + low + small_height(weight) * 100 * k / 2
    y = max(min(y, bottom - edge - y1 * k), top + edge - y0 * k)
    return shape.scaled(k).moved(cx - (x0 + x1) / 2 * k, y)


def unreadable(x0, x1, y, high, parts=(5, 3), gap=5.6):
    k = (x1 - x0 - gap * (len(parts) - 1)) / sum(parts)
    starts = [x0 + sum(parts[:i]) * k + gap * i for i in range(len(parts))]
    return union(Shape.rect(x, y - high / 2, part * k, high, high * 0.28) for x, part in zip(starts, parts))


def file(ending, dot=0.4):
    """The icon of a kind of file. `dot`: how large a dot of the picture is."""
    kind, (top, bottom) = KINDS[ending], STRIP
    x0, x1, (strip, side) = PAGE["x0"], PAGE["x1"], GROUPS[kind["group"]]
    middle = (x0 + 3.5 + x1) / 2
    if kind["word"]:
        letters = in_strip(kind["word"], middle, top, bottom, x1 - x0 - 3.5 - 7.0, 33.5, edge=2.0, low=1.0)
    else:
        letters = unreadable(middle - 22, middle + 22, (top + bottom) / 2, 7.6)
    # The rest of the text. What is no text has none.
    lines = [] if kind["group"] == "other" else [line(25.8, 21.9, 28), line(25.8, 80.5, 40.6)]
    return [*page(max(0.8, dot), 0.18 if dot < 1.2 else 0.34), *lines, Layer(Shape.rect(x0, top, x1 - x0, bottom - top), strip),
            Layer(Shape.rect(x0, top, 3.5, bottom - top), side), Layer(letters, INK)]


# ---- the icon of the program


def sign(bar=3.9, ball=5.5):
    """A page, and one of its lines is selected."""
    x0, x1, top, bottom = 10.9, 89.1, 45.3, 64.8
    strip = Shape.rect(x0, top, x1 - x0, bottom - top)
    out = [*page(), line(25.8, 22.7, 27.3), line(25.8, 33.6, 40.6), line(25.8, 76.6, 45.3), Layer(strip.moved(0, 1.2), "#00331C", 0.3, 1.2),
           Layer(strip, down(strip, ("#74F0B2", "#4FDE93"))), line(24.2, 52.0, 50, INK, 6.2)]
    for p in (pin((x0, top), (x0, bottom), ball * 1.85, True), pin((x1, top), (x1, bottom), ball * 1.85, False)):
        (x, y), (_, y1) = p["line"]
        reach = Shape.rect(x - bar / 2, min(y, p["ball"][1]), bar, max(y1, p["ball"][1]) - min(y, p["ball"][1]))
        out += [Layer(reach, DEEP), Layer(Shape.circle(*p["ball"], ball), Ball(("#2FC583", DEEP, "#006B3B"), p["ball"], ball))]
    return out


def sign_for_mac():
    """macOS lays every icon on a tile of its own if it has none, and that one is grey. So the page lies on one of ours, with the room
    round it that macOS wants."""
    tile = Shape.tile(9.75, 9.75, 80.5)
    much = 0.66
    small = lambda paint: (Slope(paint.colours, *(tuple(50 + (v - 50) * much for v in at) for at in (paint.a, paint.b))) if isinstance(paint, Slope)
                           else Ball(paint.colours, tuple(50 + (v - 50) * much for v in paint.middle), paint.r * much) if isinstance(paint, Ball) else paint)
    page_ = [Layer(layer.shape.scaled(much, None, 50, 50), small(layer.paint), layer.alpha, layer.blur * much) for layer in sign()]
    return [Layer(tile.moved(0, 1.0), "#000000", 0.3, 1.0), Layer(tile, down(tile, ("#E9FBF2", "#A9E9C8"))), *page_]


# ---- the name


def name(size=100.0, bar=5.4, ball=8.2, pad=(8.0, 9.0), above=0.835, below=0.205):
    """BoltText with its second half selected, on the line 0."""
    k = size / 100
    bolt, text = word("Bolt", size), word("Text", size)
    a = bolt.box[2] + 6.6 * k
    text = text.moved(a + bar * k / 2 + pad[0] * k - text.box[0])
    z = text.box[2] + pad[1] * k + bar * k / 2
    top, bottom = -above * size, below * size
    pins = [pin((a, top), (a, bottom), ball * k, True), pin((z, top), (z, bottom), ball * k, False)]
    return dict(bolt=bolt, text=text, strip=Shape.rect(a, top, z - a, bottom - top), pins=pin_shapes(pins, bar * k, ball * k))
