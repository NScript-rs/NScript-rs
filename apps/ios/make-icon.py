#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Draws the app icon: a text panel and a crescent moon on deep green. No alpha channel."""

import pathlib
import struct
import zlib

SIZE = 1024
GREEN = (0x0B, 0x66, 0x51)
PANEL = (0xEB, 0xEF, 0xED)
LINE = (0x0B, 0x66, 0x51)
MOON = (0xF1, 0xE6, 0xB8)


def in_rounded(x, y, left, top, right, bottom, radius):
    if not (left <= x <= right and top <= y <= bottom):
        return False
    dx = max(left + radius - x, 0, x - (right - radius))
    dy = max(top + radius - y, 0, y - (bottom - radius))
    return dx * dx + dy * dy <= radius * radius


def colour(x, y):
    # A crescent is one disc without a second one.
    if (x - 640) ** 2 + (y - 340) ** 2 <= 190 ** 2 and (x - 560) ** 2 + (y - 290) ** 2 > 175 ** 2:
        return MOON
    if in_rounded(x, y, 144, 600, 880, 868, 56):
        for top, right in ((660, 800), (722, 736), (784, 560)):
            if in_rounded(x, y, 216, top, right, top + 28, 14):
                return LINE
        return PANEL
    return GREEN


def pixel(x, y):
    """Four samples for smooth edges."""
    samples = [colour(x + dx, y + dy) for dx in (0.25, 0.75) for dy in (0.25, 0.75)]
    return bytes(sum(sample[i] for sample in samples) // 4 for i in range(3))


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


def main():
    rows = b"".join(b"\0" + b"".join(pixel(x, y) for x in range(SIZE)) for y in range(SIZE))
    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
    png += chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    out = pathlib.Path(__file__).parent / "Resources/Assets.xcassets/AppIcon.appiconset/icon.png"
    out.write_bytes(png)


if __name__ == "__main__":
    main()
