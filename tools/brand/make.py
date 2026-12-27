"""Makes the pictures of the brand out of design.py: the icon of the program, those of the files, the name.

    python tools/brand/make.py jobs [name ...]    the outlines for Blender -> target/brand/jobs
    blender -b --factory-startup -P tools/brand/scene.py -- target/brand/jobs target/brand/renders [name ...]
    python tools/brand/make.py icons [name ...]   -> crates/app/icon, out of the renders and of small.py; with names only their
                                                     large icons, but always the sheets
    python tools/brand/make.py media              -> docs/media: the name and the sign as SVG, the pictures of icons in the README
    python tools/brand/make.py sheet <out.png>    every icon in its real sizes, to look at

A new kind of file is a word in design.py and a render of its icon. If Windows is to open it with BoltText, it goes into
packaging/windows/types.txt with its number out of crates/app/icon/files.txt; a test tells if they do not agree.

Needs skia-pathops, uharfbuzz, fontTools, numpy, scipy and Pillow; the large pictures need Blender 5.
"""
import io
import json
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter
from scipy.cluster.vq import kmeans2
from scipy.ndimage import distance_transform_edt, gaussian_filter, shift
from scipy.spatial import cKDTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
import design  # noqa: E402
import small  # noqa: E402
from shapes import Shape, svg, union  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "target/brand"
ICONS = ROOT / "crates/app/icon"
MEDIA = ROOT / "docs/media"
SHEETS = (16, 20, 24, 32, 40, 48)  # what the window shows, by the dots a sixteenth of an inch may have
ACROSS = 16
SIGNS = (16, 20, 22, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256)


def jobs(names):
    (WORK / "jobs").mkdir(parents=True, exist_ok=True)

    def rings(value):
        if isinstance(value, Shape):
            return [[(round(x, 4), round(y, 4)) for x, y in ring] for ring in value.outlines()]
        if isinstance(value, list) and value and isinstance(value[0], Shape):
            return [rings(one) for one in value]
        return value

    for name in names or ["sign", *design.LARGE]:
        what = design.sign() if name == "sign" else design.file(name)
        (WORK / "jobs" / f"{name}.json").write_text(json.dumps({key: rings(value) for key, value in what.items()}), "utf8")
    print(len(names or ["sign", *design.LARGE]), "outlines in", WORK / "jobs")


# ---- renders made smaller


def smaller(image, size):
    image = image.resize((size, size), Image.LANCZOS)
    return image.filter(ImageFilter.UnsharpMask(0.6, 85 if size <= 64 else 45, 0)) if size <= 128 else image


def grounded(image, size, edge=0.34, shade=0.17):
    """A white page on a white ground needs an edge and a little shadow. On a dark one neither is seen."""
    dots = np.asarray(image, np.float32) / 255
    alpha = dots[..., 3]
    full = alpha.shape[0]
    wide = full / size * (1.0 if size <= 128 else 1.0 + (size - 128) / 512)  # one dot, a little more on the largest
    far, nearest = distance_transform_edt(alpha < 0.5, return_indices=True)
    # The page needs the edge. The bars and balls are seen without it.
    ink = gaussian_filter(np.ptp(dots[..., :3], axis=-1) * alpha, full * 0.004) / np.maximum(gaussian_filter(alpha, full * 0.004), 1e-3)
    line = np.clip(1 - (far - wide), 0, 1) * np.clip(1.25 - ink * 5, 0, 1)[tuple(nearest)]
    soft = shift(gaussian_filter(alpha, full * 0.014), (full * 0.010, 0), order=1)
    under = 1 - (1 - line * edge) * (1 - np.clip(soft, 0, 1) * shade)
    under = np.asarray(Image.fromarray((under * 255 + 0.5).astype("uint8")).resize((size, size), Image.BOX), np.float32) / 255
    top = np.asarray(smaller(image, size), np.float32) / 255
    own = top[..., 3]
    whole = own + under * (1 - own)
    dark = np.array([30, 38, 48], np.float32) / 255
    seen = (top[..., :3] * own[..., None] + dark * (under * (1 - own))[..., None]) / np.maximum(whole, 1e-4)[..., None]
    return Image.fromarray((np.dstack([np.clip(seen, 0, 1), whole]) * 255 + 0.5).astype("uint8"), "RGBA")


def few_colours(image, count):
    """The same picture in `count` colours, chosen so that nobody sees it. It packs into a third of the room."""
    dots = np.asarray(image.convert("RGBA"), np.float32)
    seen = np.concatenate([dots[..., :3] * dots[..., 3:] / 255, dots[..., 3:]], -1).reshape(-1, 4)
    there = seen[:, 3] > 2
    kinds, often = np.unique(np.round(seen[there]), axis=0, return_counts=True)
    out = np.zeros_like(seen)
    if len(kinds) > count:
        weight = np.sqrt(often)
        first = kinds[np.random.default_rng(1).choice(len(kinds), count, replace=False, p=weight / weight.sum())]
        points = np.repeat(kinds, np.minimum(np.ceil(weight).astype(int), 40), axis=0)
        kinds = kmeans2(points, first, iter=24, minit="matrix", missing="warn")[0]
    out[there] = kinds[cKDTree(kinds).query(seen[there])[1]]
    alpha = np.round(out[:, 3:]).clip(0, 255)
    alpha[alpha > 250] = 255
    rgb = np.where(alpha > 0, out[:, :3] / np.maximum(alpha, 1) * 255, 0)
    return Image.fromarray(np.concatenate([rgb, alpha], -1).round().clip(0, 255).astype("uint8").reshape(dots.shape), "RGBA")


def packed(image):
    """A picture of up to 256 colours as PNG with a table of them."""
    dots = np.asarray(image).reshape(-1, 4)
    table, at = np.unique(dots, axis=0, return_inverse=True)
    assert len(table) <= 256, len(table)
    # Those that let the ground through stand first: the list of how much ends with the last of them.
    order = np.argsort(table[:, 3], kind="stable")
    back = np.empty_like(order)
    back[order] = np.arange(len(order))
    table = table[order]
    out = Image.fromarray(back[at.reshape(-1)].reshape(image.height, image.width).astype("uint8"), "P")
    out.putpalette(table[:, :3].astype("uint8").tobytes())
    file = io.BytesIO()
    clear = table[:, 3][table[:, 3] < 255]
    out.save(file, "PNG", optimize=True, transparency=bytes(clear.tolist()))
    return file.getvalue()


def ico(frames):
    """`frames`: PNG files by their size."""
    head, body = struct.pack("<HHH", 0, 1, len(frames)), b""
    for size, file in sorted(frames.items()):
        head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(file), 6 + 16 * len(frames) + len(body))
        body += file
    return head + body


# ---- what the program carries


def numbers():
    """The number an icon has in BoltText.exe. Windows remembers it, so an icon keeps its number for ever."""
    file = ICONS / "files.txt"
    lines = file.read_text("utf8").splitlines() if file.exists() else []
    rows = [line.split() for line in lines if line and not line.startswith("#")]
    known = {row[1]: int(row[0]) for row in rows if row[0] != "-"}
    for name in design.LARGE:
        known.setdefault(name, max([100, *known.values()]) + 1)
    return known


def write_list(known):
    head = """# The icons of files, in the order in which they stand on the sheets files/16.png and so on, sixteen in a row.
#
#   number | name | endings
#
# The number is that of the icon in BoltText.exe, and - where there is none. Never give a number to another icon: Windows
# remembers them. Written by tools/brand/make.py from design.py.
"""
    lines = []
    for name in design.PICTURES:
        endings = [ending for ending in design.KINDS if design.look(ending) == name and not ending.startswith("any-") and ending != "blank"]
        lines.append(" ".join([str(known.get(name, "-")), name, *endings]))
    (ICONS / "files.txt").write_text(head + "\n".join(lines) + "\n", "utf8")


def icons(names):
    known = numbers()
    write_list(known)
    (ICONS / "files").mkdir(parents=True, exist_ok=True)
    (ICONS / "sign").mkdir(exist_ok=True)
    renders = WORK / "renders"
    drawn = {size: {name: small.small_file(name, size) for name in design.PICTURES} for size in SHEETS}
    for size, all_ in drawn.items():
        sheet = Image.new("RGBA", (ACROSS * size, -(-len(all_) // ACROSS) * size))
        for at, image in enumerate(all_.values()):
            sheet.paste(image, (at % ACROSS * size, at // ACROSS * size))
        (ICONS / f"files/{size}.png").write_bytes(packed(few_colours(sheet, 255)))
    print("sheets", sum((ICONS / f"files/{size}.png").stat().st_size for size in SHEETS) // 1024, "KB")
    total = 0
    for name in names or design.LARGE:
        if name == "sign":
            continue
        big = Image.open(renders / f"{name}.png").convert("RGBA")
        frames = {size: packed(drawn[size][name] if size <= 20 else few_colours(drawn[size][name], 128)) for size in (16, 20, 24, 32, 40)}
        for size, count in ((48, 160), (64, 176), (256, 232)):
            frames[size] = packed(few_colours(grounded(big, size), count))
        file = ico(frames)
        (ICONS / f"files/{name}.ico").write_bytes(file)
        total += len(file)
    print("icons", total // 1024, "KB")
    if not names or "sign" in names:
        big = Image.open(renders / "sign.png").convert("RGBA")
        for size in SIGNS:
            image = small.small_sign(size) if size <= 36 else smaller(big, size)
            image.save(ICONS / f"sign/{size}.png", optimize=True)
        big.resize((1024, 1024), Image.LANCZOS).save(ICONS / "sign/1024.png", optimize=True)
        print("sign", sum(file.stat().st_size for file in (ICONS / "sign").iterdir()) // 1024, "KB")


# ---- for the README

README = "md txt json rs log yml py srt css toml tex js xml sql ini sh".split()


def media():
    """The name and the sign without depth, the sign, and two rows of files."""
    n = design.name()
    whole = union([n["bolt"], n["strip"], *n["pins"]]).box
    box = (whole[0] - 2, whole[1] - 2, whole[2] + 2, whole[3] + 2)
    for look, ink, bars in (("light", design.INK, design.DEEP), ("dark", "#F4F6F5", "#F4F6F5")):
        parts = [(n["bolt"], ink), (n["strip"], design.MINT), (n["text"], design.INK), (union(n["pins"]), bars)]
        markup = "".join(shape.fill(paint) for shape, paint in parts)
        (MEDIA / f"logo-{look}.svg").write_text(svg(markup, box, ' role="img" aria-label="BoltText"'), "utf8")
    (MEDIA / "icon.svg").write_text(svg("".join(shape.fill(paint) for shape, paint in design.flat_sign()), (0, 0, 100, 100)), "utf8")
    renders = WORK / "renders"
    smaller(Image.open(renders / "sign.png").convert("RGBA"), 396).save(MEDIA / "icon.png", optimize=True)
    side, room, row = 228, 24, len(README) // 2
    picture = Image.new("RGBA", (row * (side + room) - room, 2 * side + room))
    for at, name in enumerate(README):
        one = grounded(Image.open(renders / f"{name}.png").convert("RGBA"), side)
        picture.paste(one, (at % row * (side + room), at // row * (side + room)))
    picture.save(MEDIA / "files.png", optimize=True)


def sheet(out):
    cell, cols = 200, 12
    names = design.PICTURES
    image = Image.new("RGB", (cols * cell, -(-len(names) // cols) * 110), "#FFFFFF")
    for at, name in enumerate(names):
        x, y = at % cols * cell, at // cols * 110
        if at // cols % 2:
            image.paste("#1F1F1F", (x, y, x + cell, y + 110))
        for size, dx, dy in ((48, 6, 6), (40, 60, 6), (32, 106, 6), (24, 144, 6), (20, 144, 34), (16, 170, 6)):
            one = small.small_file(name, size)
            image.paste(one, (x + dx, y + dy), one)
    image.save(out)


if __name__ == "__main__":
    what, more = (sys.argv[1] if len(sys.argv) > 1 else ""), sys.argv[2:]
    if what in ("jobs", "icons"):
        {"jobs": jobs, "icons": icons}[what](more)
    elif what == "media":
        media()
    elif what == "sheet" and more:
        sheet(more[0])
    else:
        sys.exit(__doc__)
