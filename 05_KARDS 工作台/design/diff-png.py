# -*- coding: utf-8 -*-
"""对比两张 1000x1404 卡面 PNG：输出 max / >2 像素占比 / 差异外接框。"""
import sys
from PIL import Image, ImageChops

def main(a_path, b_path):
    a = Image.open(a_path).convert("RGBA")
    b = Image.open(b_path).convert("RGBA")
    if a.size != b.size:
        print("SIZE_MISMATCH", a.size, b.size)
        return 2
    # 卡面透明区按白底合成后再比，避免 alpha 差异被当成颜色差
    white = Image.new("RGBA", a.size, (255, 255, 255, 255))
    a = Image.alpha_composite(white, a).convert("RGB")
    b = Image.alpha_composite(white, b).convert("RGB")
    diff = ImageChops.difference(a, b)
    w, h = diff.size
    px = diff.load()
    maxd = 0
    count2 = 0
    count1 = 0
    minx, miny, maxx, maxy = w, h, -1, -1
    for y in range(h):
        for x in range(w):
            r, g, bl = px[x, y]
            d = max(r, g, bl)
            if d > maxd:
                maxd = d
            if d > 0:
                count1 += 1
            if d > 2:
                count2 += 1
                if x < minx: minx = x
                if x > maxx: maxx = x
                if y < miny: miny = y
                if y > maxy: maxy = y
    total = w * h
    print("size", a.size)
    print("max", maxd)
    print("diff>0", count1, round(count1 * 100.0 / total, 4), "%")
    print("diff>2", count2, round(count2 * 100.0 / total, 4), "%")
    print("bbox>2", (minx, miny, maxx, maxy))
    ok = maxd <= 2 and count2 * 100.0 / total <= 0.1
    print("PASS" if ok else "FAIL")
    return 0 if ok else 1

if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
