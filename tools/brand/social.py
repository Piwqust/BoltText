"""The picture that stands beside a link to the repository: docs/media/social.png, 1280 x 640. Needs what make.py needs.

    python tools/brand/social.py

GitHub takes it by hand only: Settings -> General -> Social preview.
"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent))
import design  # noqa: E402
from shapes import FONT, colour, union  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FILES = ROOT / "crates/app/icon/files"
WIDE, HIGH, FINE = 1280, 640, 4
LINE = "Any text file, open at once"
ROW = "sql log json md txt py xml".split()


def fill(page, shape, paint):
    mask = Image.new("1", (page.width * FINE, page.height * FINE), 0)
    for ring in shape.outlines():
        one = Image.new("1", mask.size, 0)
        ImageDraw.Draw(one).polygon([(x * FINE - 0.5, y * FINE - 0.5) for x, y in ring], fill=1)
        mask = ImageChops.logical_xor(mask, one)
    page.paste(colour(paint), (0, 0), mask.convert("L").resize(page.size, Image.BOX))


def largest(name):
    """The largest picture in the icon of a kind of file."""
    data = (FILES / f"{name}.ico").read_bytes()
    frames = [struct.unpack_from("<BBBBHHII", data, 6 + 16 * i) for i in range(struct.unpack_from("<H", data, 4)[0])]
    long, at = max((frame[0] or 256, *frame[6:]) for frame in frames)[1:]
    return Image.open(io.BytesIO(data[at:at + long])).convert("RGBA")


def main():
    page = Image.new("RGB", (WIDE, HIGH), design.WHITE)

    name = design.name(172)
    x0, _, x1, _ = union([name["bolt"], name["strip"]]).box
    left, line = WIDE / 2 - (x0 + x1) / 2, 222
    for shape, paint in ((name["bolt"], design.INK), (name["strip"], design.MINT), (name["text"], design.INK), (union(name["pins"]), design.DEEP)):
        fill(page, shape.moved(left, line), paint)

    font = ImageFont.truetype(str(FONT), 37)
    font.set_variation_by_axes([600])
    ImageDraw.Draw(page).text((WIDE / 2, 338), LINE, font=font, fill=design.INK, anchor="ms")

    step, top = 208, 398
    for at, ending in enumerate(ROW):
        icon = largest(ending)
        x = round(WIDE / 2 + (at - len(ROW) // 2) * step - icon.width / 2)
        shade = Image.new("L", page.size, 0)
        shade.paste(icon.getchannel("A"), (x, top + 12))
        page.paste((10, 30, 22), (0, 0), shade.filter(ImageFilter.GaussianBlur(18)).point(lambda v: v * 15 // 100))
        page.paste(icon, (x, top), icon)
    page.save(ROOT / "docs/media/social.png", optimize=True)


if __name__ == "__main__":
    main()
