# Packs the rendered PNGs into a Windows .ico (PNG-compressed entries, read by Windows Vista and
# later). Usage: python make_ico.py  (run in this folder after rendering icon-<n>.png from
# icon.svg with headless Chrome).
import struct

SIZES = [16, 24, 32, 48, 64, 128, 256]
images = [open(f"icon-{n}.png", "rb").read() for n in SIZES]
header = struct.pack("<HHH", 0, 1, len(images))
offset = 6 + 16 * len(images)
entries = b""
for n, data in zip(SIZES, images):
    dim = 0 if n >= 256 else n  # 0 means 256 in an ICONDIRENTRY
    entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
with open("icon.ico", "wb") as f:
    f.write(header + entries + b"".join(images))
