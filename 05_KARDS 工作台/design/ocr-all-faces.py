# -*- coding: utf-8 -*-
"""ocr-all-faces.py —— 全量卡面文字区 OCR 准备（临时 ASCII 目录）。"""
import json, os, sqlite3
from PIL import Image
ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
TMP = r"C:\Users\Ktu67\AppData\Local\Temp\kzall"
os.makedirs(TMP, exist_ok=True)
for f in os.listdir(TMP):
    try: os.remove(os.path.join(TMP, f))
    except OSError: pass
con = sqlite3.connect(os.path.join(ROOT, "04_导出", "kards.sqlite")); con.row_factory = sqlite3.Row
rows = con.execute("select id,name,image_rel from cards order by id").fetchall(); con.close()
manifest = []
for i, r in enumerate(rows):
    src = os.path.join(ROOT, "02_卡牌图片库", r["image_rel"])
    try:
        im = Image.open(src).convert("RGB")
    except Exception:
        continue
    crop = im.crop((0, int(im.height * 0.58), im.width, im.height))
    crop = crop.resize((crop.width * 2, crop.height * 2), Image.LANCZOS)
    cp = os.path.join(TMP, "c%04d.jpg" % i)
    crop.save(cp, "JPEG", quality=86)
    manifest.append({"idx": i, "id": r["id"], "name": r["name"], "path": cp})
json.dump(manifest, open(os.path.join(TMP, "manifest.json"), "w", encoding="utf-8"), ensure_ascii=False)
print("crops", len(manifest))
