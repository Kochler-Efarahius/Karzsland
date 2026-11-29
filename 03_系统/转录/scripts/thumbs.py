# -*- coding: utf-8 -*-
"""thumbs.py —— 生成 208px 缩略图到 04_导出/thumbs。"""
import json, os, sys
from PIL import Image, ImageOps
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, IMAGES, EXPORT

INDEX = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "data", "index.json")
OUT = os.path.join(EXPORT, "thumbs")


def main():
    idx = json.load(open(INDEX, encoding="utf-8"))["cards"]
    os.makedirs(OUT, exist_ok=True)
    n = 0
    for c in idx:
        src = os.path.join(IMAGES, *c["dir"].split("/"), c["file"])
        if not os.path.exists(src):
            continue
        dst = os.path.join(OUT, c["file"][:-4] + ".jpg")
        if os.path.exists(dst) and os.path.getsize(dst) > 1000:
            n += 1
            continue
        im = Image.open(src).convert("RGB")
        im = ImageOps.contain(im, (208, 292), method=Image.LANCZOS)
        im.save(dst, "JPEG", quality=85, optimize=True)
        n += 1
    print("thumbs", n, "->", OUT)


if __name__ == "__main__":
    main()
