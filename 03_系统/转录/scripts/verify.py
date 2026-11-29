# -*- coding: utf-8 -*-
"""verify.py —— 给「可疑」卡牌重出更大的复核拼贴（含整段下半卡面，条带更宽）。

用法:
    python verify.py --from-qa           # 用 data/qa_flags.json 里的 id
    python verify.py --ids id1,id2       # 指定 id

输出: work/verify/sheet_XXXX.jpg + data/verify.json
"""
import argparse, json, os
from PIL import Image, ImageDraw

from paths import IMAGES

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = IMAGES
INDEX = os.path.join(HERE, "data", "index.json")
QA = os.path.join(HERE, "data", "qa_flags.json")
OUT = os.path.join(HERE, "work", "verify")
BAND = (2, 388, 414, 582)   # 更宽的下半卡面，含关键词行上方留白
SCALE = 2
COLS, ROWS = 2, 4
GAP, HEADER = 8, 24


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--from-qa", action="store_true")
    ap.add_argument("--bad-size", action="store_true", help="处理尺寸异常的卡（比例裁切）")
    ap.add_argument("--ids", default="")
    ap.add_argument("--ids-file", default="")
    a = ap.parse_args()

    with open(INDEX, encoding="utf-8") as f:
        idx = {c["id"]: c for c in json.load(f)["cards"]}

    ids = []
    BAD = os.path.join(HERE, "data", "bad_size.json")
    if a.ids_file:
        with open(a.ids_file, encoding="utf-8") as f:
            ids = [x.strip() for x in f.read().split(",") if x.strip()]
    elif a.ids:
        ids = [x.strip() for x in a.ids.split(",") if x.strip()]
    elif a.bad_size:
        ids = [x["id"] for x in json.load(open(BAD, encoding="utf-8"))]
    elif a.from_qa:
        with open(QA, encoding="utf-8") as f:
            for kind, cid, _d in json.load(f):
                if kind != "缺转录记录" and cid not in ids:
                    ids.append(cid)
    if not ids:
        print("no ids")
        return

    os.makedirs(OUT, exist_ok=True)
    per = COLS * ROWS
    sheets = []
    for si in range(0, len(ids), per):
        chunk = [idx[i] for i in ids[si:si + per] if i in idx]
        tiles = []
        for c in chunk:
            path = os.path.join(SRC, c["dir"], c["file"])
            im = Image.open(path).convert("RGB")
            if a.bad_size:
                # 尺寸不标准的图：按比例取下 34% 卡面，再统一缩放到宽 808
                w, h = im.size
                im = im.crop((0, int(h * 0.655), w, int(h * 0.995)))
                im = im.resize((808, max(1, int(im.height * 808 / im.width))), Image.LANCZOS)
            else:
                im = im.crop(BAND)
                im = im.resize((im.width * SCALE, im.height * SCALE), Image.LANCZOS)
            t = Image.new("RGB", (im.width, im.height + HEADER), (255, 255, 255))
            t.paste(im, (0, HEADER))
            tiles.append(t)
        cw, chh = max(t.width for t in tiles), max(t.height for t in tiles)
        sheet = Image.new("RGB", (COLS * cw + (COLS + 1) * GAP, ROWS * chh + (ROWS + 1) * GAP), (255, 255, 255))
        d = ImageDraw.Draw(sheet)
        cells = []
        for i, (c, t) in enumerate(zip(chunk, tiles)):
            r, col = divmod(i, COLS)
            x, y = GAP + col * (cw + GAP), GAP + r * (chh + GAP)
            sheet.paste(t, (x, y))
            d.text((x + 6, y + 5), "NO.%d" % (i + 1), fill=(200, 0, 0))
            cells.append({"idx": i + 1, "id": c["id"], "name": c["name"]})
        name = "sheet_%04d.jpg" % (si // per + 1)
        sheet.save(os.path.join(OUT, name), quality=92)
        sheets.append({"sheet": name, "cells": cells})

    with open(os.path.join(HERE, "data", "verify.json"), "w", encoding="utf-8") as f:
        json.dump({"sheets": sheets}, f, ensure_ascii=False, indent=1)
    print("ids", len(ids), "sheets", len(sheets), "->", OUT)


if __name__ == "__main__":
    main()
