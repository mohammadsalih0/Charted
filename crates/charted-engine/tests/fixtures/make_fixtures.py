"""Regenerates the synthetic test pages (binary PGM, 8-bit grayscale).
Needs Pillow with raqm, DejaVu Sans, and Noto Serif CJK. Output is committed, so
only run this when changing the fixtures."""
from PIL import Image, ImageDraw, ImageFont
import os
here = os.path.dirname(__file__)
DEJAVU = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
CJK = "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc"

def page(name, lines, font_path, size, direction=None, align="left", lang=None, index=0):
    font = ImageFont.truetype(font_path, size, index=index)
    w, h = 1400, 80 + len(lines) * int(size * 2.0)
    img = Image.new("L", (w, h), 255)
    d = ImageDraw.Draw(img)
    for i, t in enumerate(lines):
        y = 50 + i * int(size * 2.0)
        if align == "right":
            tw = d.textlength(t, font=font, direction=direction, language=lang)
            d.text((w - 60 - tw, y), t, font=font, fill=0, direction=direction, language=lang)
        else:
            d.text((60, y), t, font=font, fill=0, direction=direction, language=lang)
    with open(os.path.join(here, name), "wb") as f:
        f.write(b"P5\n%d %d\n255\n" % img.size)
        f.write(img.tobytes())

page("eng.pgm", ["Invoice number 48213", "Total due: 1250 dollars", "Thank you for your business"], DEJAVU, 44)
page("spa.pgm", ["El año pasado compramos", "una casa pequeña"], DEJAVU, 44)
page("ara.pgm", ["فاتورة الكهرباء", "المبلغ المستحق"], DEJAVU, 48, direction="rtl", align="right", lang="ar")
page("chi.pgm", ["增值税发票", "金额一百元"], CJK, 48, lang="zh", index=2)
