# Draws the installer's header pictures from the app icon: `python packaging/windows/make_header.py` (needs
# Pillow). header-icon.bmp is the icon on the header's colour, header.bmp the plain colour beside it and
# accent.bmp the line under both. They are separate because Windows Installer stretches a picture to its
# control: the plain ones may stretch to any width, the icon keeps its shape. BMP, 24-bit: the format the
# installer's Bitmap control documents, and it has no transparency, so the icon is laid on the colour here.
import os

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ICON = os.path.join(HERE, "..", "..", "assets", "icon", "icon-256.png")
HEADER = (0x1C, 0x1F, 0x26)  # the dark theme's title bar
ACCENT = (0xE8, 0x76, 0x3C)  # the dark theme's primary colour
# The square is 54 by 54 dialog units: 72 pixels at 100% scaling, 108 at 150%. Drawn for 150%, as shrinking looks
# better than enlarging.
SIZE, MARGIN = 108, 16

square = Image.new("RGB", (SIZE, SIZE), HEADER)
icon = Image.open(ICON).convert("RGBA").resize((SIZE - 2 * MARGIN,) * 2, Image.LANCZOS)
square.paste(icon, (MARGIN, MARGIN), icon)
square.save(os.path.join(HERE, "header-icon.bmp"))
Image.new("RGB", (8, 8), HEADER).save(os.path.join(HERE, "header.bmp"))
Image.new("RGB", (8, 8), ACCENT).save(os.path.join(HERE, "accent.bmp"))
