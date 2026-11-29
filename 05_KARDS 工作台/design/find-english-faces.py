# -*- coding: utf-8 -*-
"""find-english-faces.py —— 下载官方 zh-Hans 卡图，与本地卡图对比，
找出疑似英文/非官方卡面（卡面文字区差异大）。"""
import csv, io, json, os, sys, time, urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from PIL import Image, ImageOps, ImageChops, ImageStat

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
WORK = r"D:\桌面\卡兹陆\卡牌数据库\05_KARDS 工作台\design\_zh"
FB = os.path.join(ROOT, "03_系统", "转录", "data", "official", "karsenal_full_v54_2026-11-26.json")
DB = os.path.join(ROOT, "04_导出", "kards.sqlite")
OUT_CSV = os.path.join(WORK, "compare.csv")
os.makedirs(WORK, exist_ok=True)

import sqlite3
c = sqlite3.connect(DB); c.row_factory = sqlite3.Row
rows = {r["id"]: dict(r) for r in c.execute("select id,name,english,image_rel,source_file,category,series from cards")}
c.close()
full = {x["cardId"]: x for x in json.load(open(FB, encoding="utf-8"))["cards"]}
ids = [i for i in rows if i in full and full[i]["json"].get("image")]
print("cards with official image:", len(ids))

def official_path(cid):
    return os.path.join(WORK, full[cid]["json"]["image"])

def fetch(cid):
    p = official_path(cid)
    if os.path.exists(p) and os.path.getsize(p) > 1000:
        return cid, "cached"
    url = "https://www.kards.com/images/card/v54/zh-Hans/" + full[cid]["json"]["image"]
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        data = r.read()
    tmp = p + ".part"
    open(tmp, "wb").write(data)
    os.replace(tmp, p)
    return cid, "ok"

t0 = time.time()
ok = err = 0
errors = []
with ThreadPoolExecutor(max_workers=8) as ex:
    futs = {ex.submit(fetch, cid): cid for cid in ids}
    for fut in as_completed(futs):
        cid = futs[fut]
        try:
            fut.result(); ok += 1
        except Exception as e:
            err += 1; errors.append((cid, repr(e)[:120]))
        if (ok + err) % 200 == 0:
            print("fetched", ok + err, "/", len(ids), "errors", err, "%.0fs" % (time.time() - t0), flush=True)
print("download done ok", ok, "err", err, "%.1fs" % (time.time() - t0))
if errors:
    print("errors sample:", errors[:5])

def dh(img):
    g = img.convert("L").resize((9, 8), Image.LANCZOS)
    px = list(g.getdata())
    bits = 0
    for y in range(8):
        for x in range(8):
            bits = (bits << 1) | (1 if px[y * 9 + x] > px[y * 9 + x + 1] else 0)
    return bits

def ham(a, b):
    return bin(a ^ b).count("1")

def load_local(cid):
    p = os.path.join(ROOT, "02_卡牌图片库", rows[cid]["image_rel"])
    return p

def compare(cid):
    local_path = load_local(cid)
    off_path = official_path(cid)
    try:
        local = Image.open(local_path).convert("RGB")
        off = Image.open(off_path).convert("RGB")
    except Exception as e:
        return {"id": cid, "name": rows[cid]["name"], "error": repr(e)[:80]}
    off = ImageOps.fit(off, (416, 585), method=Image.LANCZOS)
    local = local.resize((416, 585), Image.LANCZOS)
    # 文字区（名称条 + 效果文本）：y 58%–99%
    box = (0, int(585 * 0.58), 416, 585)
    la = local.crop(box).convert("L")
    oa = off.crop(box).convert("L")
    diff = ImageChops.difference(la, oa)
    stat = ImageStat.Stat(diff)
    text_diff = stat.mean[0]
    text_hash = ham(dh(la), dh(oa))
    full_hash = ham(dh(local), dh(off))
    return {"id": cid, "name": rows[cid]["name"], "category": rows[cid]["category"],
            "series": rows[cid]["series"], "text_diff": round(text_diff, 2),
            "text_hash": text_hash, "full_hash": full_hash,
            "local_size": os.path.getsize(local_path), "local": local_path}

out = []
with ThreadPoolExecutor(max_workers=8) as ex:
    for r in ex.map(compare, ids):
        out.append(r)
bad = [r for r in out if "error" in r]
print("compare errors", len(bad))
out = [r for r in out if "error" not in r]
out.sort(key=lambda r: (-r["text_diff"], -r["text_hash"]))
with open(OUT_CSV, "w", encoding="utf-8-sig", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(out[0].keys())); w.writeheader(); w.writerows(out)
print("wrote", OUT_CSV)
# 分布
import collections
buckets = collections.Counter()
for r in out:
    d = r["text_diff"]
    if d < 2: buckets["<2"] += 1
    elif d < 4: buckets["2-4"] += 1
    elif d < 6: buckets["4-6"] += 1
    elif d < 9: buckets["6-9"] += 1
    elif d < 14: buckets["9-14"] += 1
    else: buckets["14+"] += 1
print("text_diff buckets:", dict(buckets))
print("\nTop 30 suspicious:")
for r in out[:30]:
    print("%-28s %-8s %-6s diff=%-6s hash=%-3s full=%-3s" % (r["name"][:26], r["category"], r["series"], r["text_diff"], r["text_hash"], r["full_hash"]))
