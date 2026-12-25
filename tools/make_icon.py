"""生成程序图标：assets/app.png（窗口图标）与 assets/app.ico（exe 资源，多尺寸）。

纯标准库实现：超采样绘制 → 盒式降采样抗锯齿 → 手写 PNG / ICO(BMP) 编码。
图标语义：蓝色圆角底板 + 打开的书 + 右上闪光，表示「把书名清理干净」。
"""

import os
import struct
import zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
ASSETS = os.path.join(ROOT, "assets")
os.makedirs(ASSETS, exist_ok=True)

SIZES = [16, 24, 32, 48, 64, 128, 256]
SS = 3  # 超采样倍数

BG = (37, 99, 235, 255)
PAGE = (255, 255, 255, 255)
INK = (191, 208, 245, 255)
STAR = (255, 212, 59, 255)
CLEAR = (0, 0, 0, 0)

LEFT_PAGE = [(0.14, 0.36), (0.485, 0.31), (0.485, 0.72), (0.14, 0.67)]
RIGHT_PAGE = [(0.515, 0.31), (0.86, 0.36), (0.86, 0.67), (0.515, 0.72)]
INK_LINES = [
    (0.19, 0.44, 0.415, 0.435), (0.19, 0.44, 0.495, 0.515), (0.19, 0.44, 0.575, 0.595),
    (0.56, 0.81, 0.415, 0.435), (0.56, 0.81, 0.495, 0.515), (0.56, 0.81, 0.575, 0.595),
]


def in_rounded(u, v, r=0.22):
    if not (0.0 <= u <= 1.0 and 0.0 <= v <= 1.0):
        return False
    cx = min(max(u, r), 1.0 - r)
    cy = min(max(v, r), 1.0 - r)
    return (u - cx) ** 2 + (v - cy) ** 2 <= r * r


def in_poly(u, v, pts):
    inside = False
    n = len(pts)
    j = n - 1
    for i in range(n):
        xi, yi = pts[i]
        xj, yj = pts[j]
        if (yi > v) != (yj > v) and u < (xj - xi) * (v - yi) / (yj - yi) + xi:
            inside = not inside
        j = i
    return inside


def in_star(u, v, cx, cy, radius):
    dx, dy = u - cx, v - cy
    a, b = abs(dx) / radius, abs(dy) / radius
    return a <= 1.0 and b <= 1.0 and a ** 0.55 + b ** 0.55 <= 1.0


def classify(u, v):
    if not in_rounded(u, v):
        return CLEAR
    color = BG
    if in_poly(u, v, LEFT_PAGE) or in_poly(u, v, RIGHT_PAGE):
        color = PAGE
        for x0, x1, y0, y1 in INK_LINES:
            if x0 <= u <= x1 and y0 <= v <= y1:
                color = INK
                break
    if in_star(u, v, 0.76, 0.24, 0.16) or in_star(u, v, 0.88, 0.43, 0.075):
        color = STAR
    return color


def render(size):
    w = size * SS
    hi = bytearray(w * w * 4)
    for y in range(w):
        v = (y + 0.5) / w
        for x in range(w):
            u = (x + 0.5) / w
            o = (y * w + x) * 4
            hi[o:o + 4] = bytes(classify(u, v))
    out = bytearray(size * size * 4)
    n = SS * SS
    for y in range(size):
        for x in range(size):
            pr = pg = pb = pa = 0
            for dy in range(SS):
                for dx in range(SS):
                    o = ((y * SS + dy) * w + (x * SS + dx)) * 4
                    r, g, b, a = hi[o], hi[o + 1], hi[o + 2], hi[o + 3]
                    pr += r * a
                    pg += g * a
                    pb += b * a
                    pa += a
            if pa == 0:
                rgba = (0, 0, 0, 0)
            else:
                rgba = (round(pr / pa), round(pg / pa), round(pb / pa), round(pa / n))
            o = (y * size + x) * 4
            out[o:o + 4] = bytes(rgba)
    return out


def png_chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def write_png(path, size, rgba):
    raw = b"".join(b"\x00" + bytes(rgba[y * size * 4:(y + 1) * size * 4]) for y in range(size))
    data = b"\x89PNG\r\n\x1a\n"
    data += png_chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    data += png_chunk(b"IDAT", zlib.compress(raw, 9))
    data += png_chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(data)


def bmp_entry(size, rgba):
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = []
    for y in range(size - 1, -1, -1):
        row = bytearray()
        for x in range(size):
            o = (y * size + x) * 4
            r, g, b, a = rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    mask = b"\x00" * (((size + 31) // 32) * 4 * size)
    return header + b"".join(rows) + mask


def write_ico(path, renders):
    head = struct.pack("<HHH", 0, 1, len(renders))
    offset = 6 + 16 * len(renders)
    entries, datas = b"", b""
    for size, rgba in renders:
        blob = bmp_entry(size, rgba)
        dim = 0 if size == 256 else size
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset)
        datas += blob
        offset += len(blob)
    with open(path, "wb") as f:
        f.write(head + entries + datas)


def main():
    renders = [(s, render(s)) for s in SIZES]
    write_png(os.path.join(ASSETS, "app.png"), 256, renders[-1][1])
    write_ico(os.path.join(ASSETS, "app.ico"), renders)
    for name in ("app.png", "app.ico"):
        p = os.path.join(ASSETS, name)
        print(f"{name}: {os.path.getsize(p)} bytes")


if __name__ == "__main__":
    main()
