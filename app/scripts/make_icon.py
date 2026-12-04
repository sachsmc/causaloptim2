"""Generate the 1024x1024 source icon (a small DAG glyph) with the stdlib only.

Usage: python3 scripts/make_icon.py src-tauri/app-icon.png && pnpm tauri icon src-tauri/app-icon.png
"""
import math
import struct
import sys
import zlib

N = 1024
BG = (24, 54, 99, 255)
FG = (245, 247, 250, 255)
ACC = (255, 184, 77, 255)
nodes = [(220, 512, 110, FG), (512, 512, 110, FG), (804, 512, 110, ACC)]
px = [[BG for _ in range(N)] for _ in range(N)]


def disc(cx, cy, r, col):
    for y in range(max(0, cy - r), min(N, cy + r + 1)):
        for x in range(max(0, cx - r), min(N, cx + r + 1)):
            if (x - cx) ** 2 + (y - cy) ** 2 <= r * r:
                px[y][x] = col


def bar(x0, x1, y, h, col):
    for yy in range(y - h, y + h + 1):
        for xx in range(x0, x1):
            px[yy][xx] = col


# edges Z -> X -> Y plus a curved bidirected arc X <-> Y
bar(330, 402, 512, 14, FG)
bar(622, 694, 512, 14, FG)
for t in range(0, 181):
    a = math.pi * t / 180
    cx, cy = (512 + 804) / 2, 512
    x = int(cx + 146 * math.cos(math.pi - a))
    y = int(cy - 230 * math.sin(a))
    disc(x, y, 10, ACC)
for cx, cy, r, col in nodes:
    disc(cx, cy, r, col)
    disc(cx, cy, r - 26, BG)

raw = b"".join(b"\x00" + b"".join(bytes(p) for p in row) for row in px)


def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
open(sys.argv[1], "wb").write(png)
