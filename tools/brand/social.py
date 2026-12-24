"""The picture that stands beside a link to the repository: docs/media/social.png, 1280 x 640. Needs Pillow and CairoSVG.

    python tools/brand/social.py

GitHub takes it by hand only: Settings -> General -> Social preview.
"""
import io
from pathlib import Path

import cairosvg
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
MEDIA, FONTS = ROOT / "docs/media", ROOT / "crates/app/assets/fonts"
FINE = 2


def main():
    page = Image.new("RGB", (1280 * FINE, 640 * FINE), "#F1ECE1")
    draw = ImageDraw.Draw(page)

    def put(picture, x, y):
        page.paste(picture, (x * FINE, y * FINE), picture)

    def write(lines, x, y, step, font, size, colour):
        font = ImageFont.truetype(FONTS / font, size * FINE)
        for n, line in enumerate(lines):
            draw.text((x * FINE, (y + n * step) * FINE), line, font=font, fill=colour)

    icon = Image.open(ROOT / "crates/app/icon/light.png").convert("RGBA")
    put(icon.resize((92 * FINE, 92 * FINE), Image.LANCZOS), 72, 70)
    logo = cairosvg.svg2png(url=str(MEDIA / "logo-light.svg"), output_height=80 * FINE)
    put(Image.open(io.BytesIO(logo)).convert("RGBA"), 184, 82)
    write(("Any text file,", "open at once."), 72, 236, 66, "InterDisplay-Bold.ttf", 60, "#151517")
    write(("A native Markdown and text editor", "for Windows, macOS and Linux."), 74, 404, 37, "Inter-Regular.ttf", 25, "#5B574E")
    window = Image.open(MEDIA / "window-light.png").convert("RGBA")
    wide = 950 * FINE
    put(window.resize((wide, round(window.height * wide / window.width)), Image.LANCZOS), 590, 76)
    page.resize((1280, 640), Image.LANCZOS).save(MEDIA / "social.png", optimize=True)


if __name__ == "__main__":
    main()
