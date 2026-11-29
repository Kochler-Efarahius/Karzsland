# -*- coding: utf-8 -*-
"""检查缩略图是否与当前官方中文卡图一致（找出旧英文缩略图）。"""
import os, json, sqlite3, collections
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageOps, ImageChops, ImageStat

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
WORK = r"D:\桌面\卡兹陆\卡牌数据库\05_KARDS 工作台\design\_zh"
FB = os.path.join(ROOT, "03_系统", "转录", "data", "official", "karsenal_full_v54_2026-11-26.json")
full = {x["cardId"]: x for x in json.load(open(FB, encoding="utf-8"))["cards"]}
c = sqlite3.connect(os.path.join(ROOT, "04_导出", "kards.sqlite")); c.row_factory = sqlite3.Row
rows = {r["id"]: dict(r) for r in c.execute("select id,name,image_rel,source_file,category from cards")}
c.close()

def dh(img):
    g = img.convert("L").resize((9, 8), Image.LANCZOS)
    d = list(g.getdata()); bits = 0
    for y in range(8):
        for x in range(8):
            bits = (bits << 1) | (1 if d[y*9+x] > d[y*9+x+1] else 0)
    return bits
def ham(a,b): return bin(a^b).count("1")

def check(cid):
    r = rows[cid]
    thumb_path = os.path.join(ROOT, "04_导出", "thumbs", r["source_file"])
    img_path = os.path.join(ROOT, "02_卡牌图片库", r["image_rel"])
    off_path = os.path.join(WORK, full[cid]["json"]["image"])
    out = {"id": cid, "name": r["name"], "category": r["category"], "thumb": os.path.exists(thumb_path)}
    if not out["thumb"] or not os.path.exists(off_path):
        return out
    try:
        th = Image.open(thumb_path).convert("RGB").resize((208, 292), Image.LANCZOS)
        lib = Image.open(img_path).convert("RGB").resize((208, 292), Image.LANCZOS)
        off = ImageOps.fit(Image.open(off_path).convert("RGB"), (208, 292), method=Image.LANCZOS)
    except Exception as e:
        out["error"] = repr(e)[:80]; return out
    box = (0, int(292*0.58), 208, 292)
    def diffmean(a, b):
        return ImageStat.Stat(ImageChops.difference(a.crop(box).convert("L"), b.crop(box).convert("L"))).mean[0]
    out["thumb_vs_official"] = round(diffmean(th, off), 2)
    out["thumb_vs_lib"] = round(diffmean(th, lib), 2)
    out["thumb_vs_off_hash"] = ham(dh(th), dh(off))
    out["thumb_size"] = os.path.getsize(thumb_path)
    return out

ids = list(rows)
out = []
with ThreadPoolExecutor(max_workers=8) as ex:
    for r in ex.map(check, ids):
        out.append(r)
missing = [r for r in out if not r.get("thumb")]
errs = [r for r in out if r.get("error")]
print("cards", len(out), "missing thumbs", len(missing), "errors", len(errs))
valid = [r for r in out if r.get("thumb_vs_official") is not None]
buckets = collections.Counter()
for r in valid:
    d = r["thumb_vs_official"]
    buckets["<2" if d < 2 else "2-4" if d < 4 else "4-8" if d < 8 else "8-14" if d < 14 else "14+"] += 1
print("thumb vs official buckets:", dict(buckets))
valid.sort(key=lambda r: -r["thumb_vs_official"])
print("\nTop 30 stale thumbs:")
for r in valid[:30]:
    print("%-26s %-6s off=%-6s lib=%-6s hash=%-3s" % (r["name"][:24], r["category"], r["thumb_vs_official"], r["thumb_vs_lib"], r["thumb_vs_off_hash"]))
print("\nmissing:", [r["name"] for r in missing][:10])
