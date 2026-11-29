# -*- coding: utf-8 -*-
"""apply-zh-faces.py —— 用中文卡面替换 143 张英文效果卡面（原图归档 + 缩略图重建）。"""
import csv, hashlib, json, os, sqlite3, shutil
from PIL import Image, ImageOps

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
LIB = os.path.join(ROOT, "02_卡牌图片库")
THUMBS = os.path.join(ROOT, "04_导出", "thumbs")
ARCHIVE = os.path.join(ROOT, "06_归档", "英文卡面替换-2026-11-28")
NEW_WIKI = os.path.join(W, "design", "_zh_new")
NEW_RENDER = os.path.join(W, "design", "_render")
DB = os.path.join(ROOT, "04_导出", "kards.sqlite")
CSV_OUT = os.path.join(W, "design", "英文卡面替换清单.csv")
os.makedirs(ARCHIVE, exist_ok=True)

accepted = json.load(open(os.path.join(W, "design", "zh_accept.json"), encoding="utf-8"))
manifest = json.load(open(r"C:\Users\Ktu67\AppData\Local\Temp\kzrender\manifest.json", encoding="utf-8"))

con = sqlite3.connect(DB); con.row_factory = sqlite3.Row
cards = {r["id"]: dict(r) for r in con.execute("select id,name,image_rel,source_file from cards")}
con.close()

def sha(p):
    return hashlib.sha256(open(p, "rb").read()).hexdigest()

def thumb(src, dst):
    im = Image.open(src).convert("RGB")
    im = ImageOps.fit(im, (208, 292), method=Image.LANCZOS)
    im.save(dst, "JPEG", quality=86, optimize=True)

rows = []
def apply(cid, new_path, source):
    card = cards.get(cid)
    if not card or not new_path or not os.path.exists(new_path):
        print("SKIP", cid, "missing", new_path); return False
    lib_path = os.path.join(LIB, card["image_rel"])
    thumb_path = os.path.join(THUMBS, card["source_file"])
    os.makedirs(os.path.dirname(ARCHIVE + os.sep + card["image_rel"]), exist_ok=True)
    backup = os.path.join(ARCHIVE, card["image_rel"])
    os.makedirs(os.path.dirname(backup), exist_ok=True)
    if os.path.exists(lib_path) and not os.path.exists(backup):
        shutil.copy2(lib_path, backup)
    old_hash = sha(lib_path) if os.path.exists(lib_path) else ""
    # 统一转为 416x585 JPEG
    im = Image.open(new_path).convert("RGB")
    im = ImageOps.fit(im, (416, 585), method=Image.LANCZOS)
    im.save(lib_path, "JPEG", quality=92, optimize=True)
    thumb(lib_path, thumb_path)
    rows.append({"id": cid, "name": card["name"], "source": source,
                 "image_rel": card["image_rel"], "old_sha256_16": old_hash[:16],
                 "new_sha256_16": sha(lib_path)[:16]})
    return True

n = 0
for item in accepted:
    cid = item["id"]
    src = os.path.join(NEW_WIKI, cid + ".jpg")
    n += 1 if apply(cid, src, item.get("src", "wiki")) else 0
for item in manifest:
    cid = item["id"]
    src = os.path.join(NEW_RENDER, cid + ".jpg")
    n += 1 if apply(cid, src, "render") else 0

with open(CSV_OUT, "w", encoding="utf-8-sig", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()) if rows else ["id"])
    w.writeheader(); w.writerows(rows)
print("replaced", n, "manifest", CSV_OUT)
