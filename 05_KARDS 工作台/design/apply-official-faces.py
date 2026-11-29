# -*- coding: utf-8 -*-
"""apply-official-faces.py —— 用官方 v53/zh-Hans 卡图覆盖 155 张，归档社区/重绘版。"""
import csv, hashlib, json, os, shutil, sqlite3
from PIL import Image, ImageOps
ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
LIB = os.path.join(ROOT, "02_卡牌图片库")
THUMBS = os.path.join(ROOT, "04_导出", "thumbs")
NEW = os.path.join(W, "design", "_official_v53")
ARCHIVE = os.path.join(ROOT, "06_归档", "卡面中文化-社区版-2026-11-28")
OLD_CSV = os.path.join(W, "design", "英文卡面替换清单-社区版.csv")
CSV_PATH = os.path.join(W, "design", "英文卡面替换清单.csv")
DB = os.path.join(ROOT, "04_导出", "kards.sqlite")
os.makedirs(ARCHIVE, exist_ok=True)
rows = list(csv.DictReader(open(CSV_PATH, encoding="utf-8-sig")))
con = sqlite3.connect(DB); con.row_factory = sqlite3.Row
cards = {r["id"]: dict(r) for r in con.execute("select id,name,image_rel,source_file from cards")}
con.close()
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
# 保留上一版清单
shutil.copy2(CSV_PATH, OLD_CSV)
out = []
for r in rows:
    cid = r["id"]; card = cards[cid]
    src = os.path.join(NEW, cid + ".jpg")
    if not os.path.exists(src):
        print("MISS", cid); continue
    lib_path = os.path.join(LIB, card["image_rel"])
    thumb_path = os.path.join(THUMBS, card["source_file"])
    backup = os.path.join(ARCHIVE, card["image_rel"])
    os.makedirs(os.path.dirname(backup), exist_ok=True)
    if os.path.exists(lib_path) and not os.path.exists(backup):
        shutil.copy2(lib_path, backup)
    community_hash = sha(lib_path)[:16]
    im = ImageOps.fit(Image.open(src).convert("RGB"), (416, 585), method=Image.LANCZOS)
    im.save(lib_path, "JPEG", quality=92, optimize=True)
    im2 = ImageOps.fit(im, (208, 292), method=Image.LANCZOS)
    im2.save(thumb_path, "JPEG", quality=86, optimize=True)
    row = dict(r)
    row["source"] = "official-v53"
    row["community_sha256_16"] = community_hash
    row["official_sha256_16"] = sha(lib_path)[:16]
    out.append(row)
with open(CSV_PATH, "w", encoding="utf-8-sig", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(out[0].keys())); w.writeheader(); w.writerows(out)
print("replaced", len(out), "archive:", ARCHIVE)
