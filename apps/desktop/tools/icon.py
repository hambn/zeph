#!/usr/bin/env python3
"""Makes the icon of the Windows program from the drawing, in every size Windows asks for.

Only needed after the drawing changed. Wants rsvg-convert and Pillow.

usage: icon.py crates/app/src/zeph.svg crates/app/src/zeph.ico
"""
import io
import struct
import subprocess
import sys

from PIL import Image

SIZES = [16, 20, 24, 32, 40, 48, 64, 256]


def drawn(svg, n):
    # The drawing keeps some air around it, which Windows' own icons don't.
    text = open(svg).read().replace('viewBox="0 0 128 128"', 'viewBox="6 6 116 116"')
    png = subprocess.run(["rsvg-convert", "-w", str(n), "-h", str(n)], input=text.encode(), stdout=subprocess.PIPE, check=True).stdout
    return png


def entry(svg, n):
    """The big one as PNG, the others as plain pixels, which everything reads."""
    png = drawn(svg, n)
    if n == 256:
        return png
    pixels = Image.open(io.BytesIO(png)).convert("RGBA").transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    mask = bytes((n + 31) // 32 * 4 * n)
    return struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0) + pixels + mask


def main():
    svg, out = sys.argv[1:]
    data = [entry(svg, n) for n in SIZES]
    at = 6 + 16 * len(SIZES)
    head = struct.pack("<HHH", 0, 1, len(SIZES))
    for n, d in zip(SIZES, data):
        head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), at)
        at += len(d)
    with open(out, "wb") as f:
        f.write(head + b"".join(data))


main()
