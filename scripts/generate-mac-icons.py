"""Generate the two icons only a Mac needs, from the same shapes as generate-icons.py.

The app icon keeps the margin Apple asks for, so that it is not bigger than its
neighbors in the Dock. The one for the menu bar has no color of its own: macOS
draws it black or white. Needs nothing but Python.
"""
from pathlib import Path
import struct
import zlib

ICONS = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
BACKGROUND, BARS = (0x19, 0x33, 0x2D), (0x75, 0xDF, 0xB4)


def coverage(x, y, box):
    """How much of the pixel at x, y lies in a box with round corners."""
    left, top, right, bottom, radius = box
    dx = abs(x + 0.5 - (left + right) / 2) - ((right - left) / 2 - radius)
    dy = abs(y + 0.5 - (top + bottom) / 2) - ((bottom - top) / 2 - radius)
    outside = (max(dx, 0) ** 2 + max(dy, 0) ** 2) ** 0.5 + min(max(dx, dy), 0) - radius
    return min(max(0.5 - outside, 0), 1)


def png(size, shapes):
    """Draws boxes, each with a color, on top of each other."""
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            color, alpha = (0, 0, 0), 0.0
            for box, paint in shapes:
                if not (box[0] - 1 <= x <= box[2] and box[1] - 1 <= y <= box[3]):
                    continue
                part = coverage(x, y, box)
                total = part + alpha * (1 - part)
                if total:
                    color = tuple((new * part + old * alpha * (1 - part)) / total for new, old in zip(paint, color))
                alpha = total
            row += bytes([*(round(value) for value in color), round(alpha * 255)])
        rows.append(bytes(row))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")


def app_icon(size):
    scale = size / 1024
    shapes = [((100, 100, 924, 924, 185), BACKGROUND)]
    for x, height in [(-199, 172), (-100, 326), (0, 480), (100, 326), (199, 172)]:
        shapes.append(((512 + x - 29, 512 - height / 2, 512 + x + 29, 512 + height / 2, 29), BARS))
    return png(size, [(tuple(value * scale for value in box), paint) for box, paint in shapes])


# 22 points high, for screens with two pixels to a point. Tauri draws every larger
# picture at that height too, so the margin is what gives the bars their size.
menu_bar = [((x, 22 - height / 2, x + 4, 22 + height / 2, 2), (0, 0, 0)) for x, height in [(6, 10), (13, 20), (20, 30), (27, 20), (34, 10)]]
(ICONS / "menu-bar.png").write_bytes(png(44, menu_bar))

pictures = {size: app_icon(size) for size in (32, 64, 128, 256, 512, 1024)}
entries = b""
for kind, size in [("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256), ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024)]:
    entries += kind.encode() + struct.pack(">I", len(pictures[size]) + 8) + pictures[size]
(ICONS / "icon.icns").write_bytes(b"icns" + struct.pack(">I", len(entries) + 8) + entries)
