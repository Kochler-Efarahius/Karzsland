# -*- coding: utf-8 -*-
"""sheets.py —— 把卡图「正文条带」裁切放大后拼成批量读图用的拼贴。

用法:
    python sheets.py --country 01德国
    python sheets.py --country 01德国 --limit 8 --tag trial

输出:
    work/sheets/<country>/sheet_0001.jpg ...
    data/sheets/<country>.json    # manifest: 每张拼贴的格子 -> 卡牌 id
"""
import argparse, json, os, sys
from PIL import Image, ImageDraw

from paths import IMAGES

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = IMAGES
INDEX = os.path.join(HERE, "data", "index.json")
SHEET_DIR = os.path.join(HERE, "work", "sheets")
MAN_DIR = os.path.join(HERE, "data", "sheets")

# 正文条带（原点左上，416x585 卡图内坐标）
BAND_UNIT = (4, 445, 412, 582)     # 关键词行 + 规则行（含 2–3 行效果）
BAND_CMD = (4, 418, 412, 582)      # 指令/反制：卡名下方的全部规则文字
SCALE = 2
GAP = 8
HEADER = 24                        # 每格顶部的编号白条，避免压住正文字


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--country", required=True, help="如 01德国")
    ap.add_argument("--cols", type=int, default=2)
    ap.add_argument("--rows", type=int, default=4)
    ap.add_argument("--scale", type=int, default=SCALE, help="保留参数，实际按统一宽度 808 缩放")
    ap.add_argument("--limit", type=int, default=0, help="只处理前 N 张（试片用）")
    ap.add_argument("--tag", default="", help="输出子目录后缀（试片用）")
    a = ap.parse_args()

    with open(INDEX, encoding="utf-8") as f:
        idx = json.load(f)
    cards = [c for c in idx["cards"] if c["country"] == a.country]
    if a.limit:
        cards = cards[: a.limit]
    if not cards:
        sys.exit("没有找到该国家的卡: " + a.country)

    per = a.cols * a.rows
    outdir = os.path.join(SHEET_DIR, a.country + ("_" + a.tag if a.tag else ""))
    os.makedirs(outdir, exist_ok=True)
    os.makedirs(MAN_DIR, exist_ok=True)

    def band(card):
        """取正文条带。尺寸非 416×585 的图按比例换算，避免裁错位置。"""
        im = Image.open(os.path.join(SRC, card["dir"], card["file"])).convert("RGB")
        w, h = im.size
        if abs(w - 416) <= 5 and abs(h - 585) <= 5:
            box = BAND_UNIT if card["is_unit"] else BAND_CMD
        else:
            # 比例换算：单位卡正文约在 76%–99.5% 高度，指令/反制约 71%–99.5%
            top = 0.760 if card["is_unit"] else 0.712
            box = (int(w * 0.01), int(h * top), int(w * 0.99), int(h * 0.995))
        crop = im.crop(box)
        # 统一到宽度 808，保证不同原图尺寸下文字大小一致
        nh = max(1, int(crop.height * 808 / crop.width))
        crop = crop.resize((808, nh), Image.LANCZOS)
        tile = Image.new("RGB", (crop.width, crop.height + HEADER), (255, 255, 255))
        tile.paste(crop, (0, HEADER))
        return tile

    manifests = []
    for si in range(0, len(cards), per):
        chunk = cards[si: si + per]
        tiles = [band(c) for c in chunk]
        cw = max(t.width for t in tiles)
        ch = max(t.height for t in tiles)
        sheet = Image.new("RGB", (a.cols * cw + (a.cols + 1) * GAP,
                                 a.rows * ch + (a.rows + 1) * GAP), (255, 255, 255))
        cells = []
        d = ImageDraw.Draw(sheet)
        for i, (card, tile) in enumerate(zip(chunk, tiles)):
            r, c = divmod(i, a.cols)
            x = GAP + c * (cw + GAP)
            y = GAP + r * (ch + GAP)
            sheet.paste(tile, (x, y))
            d.text((x + 6, y + 5), "NO.%d" % (i + 1), fill=(200, 0, 0))
            cells.append({"idx": i + 1, "id": card["id"], "name": card["name"]})
        name = "sheet_%04d.jpg" % (si // per + 1)
        sheet.save(os.path.join(outdir, name), quality=92)
        manifests.append({"sheet": name, "cells": cells})

    manpath = os.path.join(MAN_DIR, (a.country + ("_" + a.tag if a.tag else "")) + ".json")
    with open(manpath, "w", encoding="utf-8") as f:
        json.dump({"country": a.country, "dir": outdir, "sheet_size": [a.cols, a.rows],
                   "sheets": manifests}, f, ensure_ascii=False, indent=1)
    print("cards", len(cards), "sheets", len(manifests), "->", outdir)


if __name__ == "__main__":
    main()
