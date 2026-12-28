"""从图片生成程序图标：assets/app.png（窗口图标）与 assets/app.ico（exe 资源，多尺寸）。

纯标准库实现：PNG 解码（RGB/RGBA, filter 0-4）→ 圆形透明裁切 → 盒式降采样抗锯齿
→ 手写 PNG / ICO(BMP) 编码。

用法：
    python tools/make_icon.py [源图路径]
默认读取 assets/icon-source.png；若传入源图路径，会先生成 512px 的 assets/icon-source.png。
"""

import os
import struct
import sys
import zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
ASSETS = os.path.join(ROOT, "assets")
os.makedirs(ASSETS, exist_ok=True)
SIZES = [16, 24, 32, 48, 64, 128, 256]


def png_chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


def write_png(path, size, rgba):
    raw = b"".join(b"\x00" + bytes(rgba[y * size * 4:(y + 1) * size * 4]) for y in range(size))
    data = (b"\x89PNG\r\n\x1a\n"
            + png_chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + png_chunk(b"IDAT", zlib.compress(raw, 9))
            + png_chunk(b"IEND", b""))
    with open(path, "wb") as f:
        f.write(data)


def read_png(path):
    b = open(path, "rb").read()
    assert b[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos = 8
    idat = bytearray()
    w = h = depth = ctype = None
    while pos < len(b):
        n, tag = struct.unpack(">I4s", b[pos:pos + 8])
        data = b[pos + 8:pos + 8 + n]
        pos += 12 + n
        if tag == b"IHDR":
            w, h, depth, ctype, comp, filt, inter = struct.unpack(">IIBBBBB", data)
            assert depth == 8 and inter == 0, "only 8-bit non-interlaced PNG supported"
            assert ctype in (2, 6), "only RGB / RGBA PNG supported"
        elif tag == b"IDAT":
            idat += data
        elif tag == b"IEND":
            break
    ch = 3 if ctype == 2 else 4
    stride = w * ch
    raw = zlib.decompress(bytes(idat))
    out = bytearray(h * stride)
    prev = bytearray(stride)
    p = 0
    for y in range(h):
        f = raw[p]
        p += 1
        row = bytearray(raw[p:p + stride])
        p += stride
        if f == 1:
            for i in range(ch, stride):
                row[i] = (row[i] + row[i - ch]) & 0xFF
        elif f == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif f == 3:
            for i in range(stride):
                a = row[i - ch] if i >= ch else 0
                row[i] = (row[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif f == 4:
            for i in range(stride):
                a = row[i - ch] if i >= ch else 0
                c = prev[i - ch] if i >= ch else 0
                bb = prev[i]
                pp = a + bb - c
                pa, pb, pc = abs(pp - a), abs(pp - bb), abs(pp - c)
                pr = a if pa <= pb and pa <= pc else (bb if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        elif f != 0:
            raise ValueError(f"unsupported PNG filter {f}")
        out[y * stride:(y + 1) * stride] = row
        prev = row
    return w, h, ch, out


def circle_alpha(w, h, ch, rgb, radius=0.496, feather=0.0018):
    """原图为圆形构图，裁掉四角暗底并做边缘抗锯齿，返回 RGBA"""
    rgba = bytearray(w * h * 4)
    for y in range(h):
        dy = (y + 0.5) / h - 0.5
        for x in range(w):
            dx = (x + 0.5) / w - 0.5
            d = (dx * dx + dy * dy) ** 0.5
            t = (radius - d) / feather + 0.5
            a = 0 if t <= 0 else (255 if t >= 1 else round(t * 255))
            si = (y * w + x) * ch
            o = (y * w + x) * 4
            rgba[o] = rgb[si]
            rgba[o + 1] = rgb[si + 1]
            rgba[o + 2] = rgb[si + 2]
            rgba[o + 3] = a
    return rgba


def box_downsample(size, w, rgba):
    """整数倍盒式降采样（预乘 alpha），保证所有目标尺寸抗锯齿一致"""
    assert w == size * (w // size), "source size must be a multiple of target size"
    k = w // size
    out = bytearray(size * size * 4)
    inv = 1.0 / (k * k)
    for y in range(size):
        for x in range(size):
            pr = pg = pb = pa = 0
            for dy in range(k):
                base = ((y * k + dy) * w + x * k) * 4
                for dx in range(k):
                    o = base + dx * 4
                    a = rgba[o + 3]
                    pr += rgba[o] * a
                    pg += rgba[o + 1] * a
                    pb += rgba[o + 2] * a
                    pa += a
            o = (y * size + x) * 4
            if pa == 0:
                out[o:o + 4] = b"\x00\x00\x00\x00"
            else:
                out[o] = round(pr / pa)
                out[o + 1] = round(pg / pa)
                out[o + 2] = round(pb / pa)
                out[o + 3] = round(pa * inv)
    return out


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


def crop_center(rgba, w, size):
    """裁出中心正方形（保留主体：老鼠脸、红眼与魔法光球）"""
    a = (w - size) // 2
    out = bytearray(size * size * 4)
    for y in range(size):
        src = ((a + y) * w + a) * 4
        out[y * size * 4:(y + 1) * size * 4] = rgba[src:src + size * 4]
    return out


def gamma_lift(rgba, g=0.62):
    """暗色插画在小尺寸下提亮，保留原色调"""
    lut = [round(255 * ((v / 255) ** g)) for v in range(256)]
    out = bytearray(rgba)
    for i in range(0, len(out), 4):
        out[i] = lut[out[i]]
        out[i + 1] = lut[out[i + 1]]
        out[i + 2] = lut[out[i + 2]]
    return out


def main():
    src = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ASSETS, "icon-source.png")
    w, h, ch, rgb = read_png(src)
    assert w == h, "source image must be square"
    rgba = circle_alpha(w, h, ch, rgb)

    # 保存 768px 可复现源图（768 可被全部目标尺寸整除）
    canonical = os.path.join(ASSETS, "icon-source.png")
    if w > 768:
        rgba = box_downsample(768, w, rgba)
        w = 768
        write_png(canonical, 768, rgba)
        print("icon-source.png: 768px (from", os.path.basename(src), ")")

    # 小尺寸（≤48px）主体放大 + 圆形裁切 + 提亮，避免暗色插画缩成黑团；
    # 大尺寸忠实呈现原图。
    small_src = crop_center(rgba, w, w // 2)
    small_src = circle_alpha(w // 2, w // 2, 4, small_src, radius=0.496, feather=0.006)
    renders = []
    for s in SIZES:
        if s <= 48:
            renders.append((s, gamma_lift(box_downsample(s, w // 2, small_src))))
        else:
            renders.append((s, box_downsample(s, w, rgba)))
    write_png(os.path.join(ASSETS, "app.png"), 256, renders[-1][1])
    write_ico(os.path.join(ASSETS, "app.ico"), renders)
    for name in ("app.png", "app.ico"):
        p = os.path.join(ASSETS, name)
        print(f"{name}: {os.path.getsize(p)} bytes")


if __name__ == "__main__":
    main()
