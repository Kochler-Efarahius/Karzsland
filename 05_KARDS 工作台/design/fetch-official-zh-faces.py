# -*- coding: utf-8 -*-
"""fetch-official-zh-faces.py —— 下载官方收藏页使用的 v53/zh-Hans 卡图（仅替换清单 155 张）。"""
import csv, io, json, os, urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from PIL import Image, ImageOps

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
OUT = os.path.join(W, "design", "_official_v53")
os.makedirs(OUT, exist_ok=True)
FULL = os.path.join(ROOT, "03_系统", "转录", "data", "official", "karsenal_full_v54_2026-11-26.json")
rows = list(csv.DictReader(open(os.path.join(W, "design", "英文卡面替换清单.csv"), encoding="utf-8-sig")))
full = {x["cardId"]: x for x in json.load(open(FULL, encoding="utf-8"))["cards"]}

def fetch(item):
    cid = item["id"]; c = full.get(cid)
    img = (c["json"].get("image") if c else None) or (cid + ".avif")
    url = "https://www.kards.com/images/card/v53/zh-Hans/" + img
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = r.read()
    im = ImageOps.fit(Image.open(io.BytesIO(raw)).convert("RGB"), (416, 585), method=Image.LANCZOS)
    p = os.path.join(OUT, cid + ".jpg")
    im.save(p, "JPEG", quality=92, optimize=True)
    return cid, p, len(raw)

ok = 0; errs = []
with ThreadPoolExecutor(max_workers=6) as ex:
    futs = {ex.submit(fetch, r): r for r in rows}
    for f in as_completed(futs):
        try: f.result(); ok += 1
        except Exception as e: errs.append((futs[f]["id"], repr(e)[:120]))
print("downloaded", ok, "errors", len(errs))
for e in errs[:10]: print("ERR", e)
