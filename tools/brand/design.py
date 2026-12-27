"""What BoltText looks like, decided in one place: the colours, the sign, the name, and what stands on the icon of every kind
of file. Everything is drawn in a field of 100 x 100, y down.

The idea: text that is selected. A strip of a marker with a bar and a ball at both ends lies over a word. On a file the word is
its ending. In the name of the program it is "Text". In the sign the same word goes over to a second line, the selection goes
with it, and its step is the lightning.
"""
import math

from shapes import Shape, small_height, union, word

INK, WHITE = "#12171A", "#FFFFFF"
GREEN, MINT, DEEP = "#19C877", "#5BE79F", "#008F50"
# The marker and its bars. A colour says what kind of file it is.
GROUPS = {
    "md": ("#5BE79F", "#008F50"),
    "text": ("#FFD95A", "#C98A00"),
    "data": ("#8FC5FF", "#1668DC"),
    "code": ("#C7B2FF", "#6737E0"),
    "pdf": ("#FF9E97", "#D9221C"),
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

# ---- a file

PAGE = dict(x0=11, x1=89, y0=3, y1=97, fold=21, r=7)
STRIP = dict(x0=11.6, x1=87.0, top=34.5, bottom=80.5)
BAR, BALL = 3.3, 4.9


def pin(top, bottom, ball, up):
    """The bar at one end of the selection, and its ball: above it at the start, below it at the end."""
    (x, y), (x1, y1) = (top, bottom) if up else (bottom, top)
    long = math.hypot(x1 - x, y1 - y)
    k = ball * 0.62 / long
    return dict(line=[top, bottom], ball=(x - (x1 - x) * k, y - (y1 - y) * k))


def pin_shapes(pins, bar, ball):
    return [shape for p in pins for shape in (Shape.bar(*p["line"], bar), Shape.circle(*p["ball"], ball))]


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


def page(p=PAGE):
    x0, x1, y0, y1, fold, r = p["x0"], p["x1"], p["y0"], p["y1"], p["fold"], p["r"]
    return Shape.rounded([(x0, y0), (x1 - fold, y0), (x1, y0 + fold), (x1, y1), (x0, y1)], [r, 2.2, 2.2, r, r])


def file(ending):
    kind = KINDS[ending]
    a, z, top, bottom = (STRIP[k] for k in ("x0", "x1", "top", "bottom"))
    middle = (a + z) / 2
    if kind["word"]:
        letters = in_strip(kind["word"], middle, top, bottom, z - a - BAR - 6.4, 43.5)
    else:
        letters = unreadable(middle - 25, middle + 25, (top + bottom) / 2, 9.6)
    # The rest of the text. What is no text has none.
    lines = [] if kind["group"] == "other" else [Shape.rect(22, y, w, 3.4, 1.7) for y, w in ((14.2, 31), (22.8, 43), (87.6, 38))]
    return dict(page=page(), fold=PAGE, strip=Shape.rect(a, top, z - a, bottom - top, 0.6), word=letters, lines=lines,
                pins=[pin((a, top), (a, bottom), BALL, True), pin((z, top), (z, bottom), BALL, False)], bar=BAR, ball=BALL,
                colours=GROUPS[kind["group"]])


# ---- the sign


def sign(size=35.6, lead=30.6, lean=12.0, step=23.0, pad=(4.6, 5.0), base=0.872, r=2.4, bar=4.2, ball=5.9, scale=1.0):
    """`step`: how far the upper line begins to the right of the lower one. `lead`: the height of a line."""
    a, b = word("te", size), word("xt", size)
    y0, y1, y2 = 50 - lead, 50.0, 50 + lead
    a = a.moved(step + pad[0] + bar / 2 - a.box[0], y0 + lead * base)
    b = b.moved(pad[1] - b.box[0], y1 + lead * base)
    x1, end = a.box[2] + pad[1], b.box[2] + pad[0] + bar / 2
    upper = Shape.rounded([(step, y0), (x1, y0), (x1, y1), (step, y1)], [0, r, r, 0])
    lower = Shape.rounded([(0, y1), (end, y1), (end, y2), (0, y2)], [r, 0, 0, r])
    slope, shift = math.tan(math.radians(lean)), 50 - x1 / 2
    place = lambda shape: shape.moved(shift).leaning(lean, 50).scaled(scale, None, 50, 50)
    at = lambda x, y: ((x + shift - (y - 50) * slope - 50) * scale + 50, (y - 50) * scale + 50)
    pins = [pin(at(step, y0), at(step, y1), ball * scale, True), pin(at(end, y1), at(end, y2), ball * scale, False)]
    return dict(tile=Shape.tile(2, 2, 96), strip=place(upper + lower), words=[place(a), place(b)], pins=pins, bar=bar * scale, ball=ball * scale)


def flat_sign(ground=GREEN, strip=WHITE, ink=INK, bars=INK, **more):
    """The sign without depth, as shapes with their colours."""
    s = sign(**more)
    out = [(s["tile"], ground)] if ground else []
    return out + [(s["strip"], strip)] + [(w, ink) for w in s["words"]] + [(p, bars) for p in pin_shapes(s["pins"], s["bar"], s["ball"])]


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
