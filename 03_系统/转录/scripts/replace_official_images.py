# -*- coding: utf-8 -*-
"""replace_official_images.py —— 用官方 v54 卡图替换本地卡图（416x585 JPEG）。"""
import csv, hashlib, io, json, os, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from PIL import Image, ImageOps

from paths import ROOT, TRANSCRIPTS, OFFICIAL, IMAGES

INDEX = os.path.join(TRANSCRIPTS, "data", "index.json")
OFF = OFFICIAL
SNAP = os.path.join(OFF, "karsenal_v54_2026-11-25.json")
FIELDS = os.path.join(OFF, "card_fields.json")
MANIFEST = os.path.join(OFF, "旧卡图清单.csv")
LIB = IMAGES


def download(url):
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = r.read()
    im = Image.open(io.BytesIO(raw)).convert("RGB")
    return ImageOps.fit(im, (416, 585), method=Image.LANCZOS)


def main():
    idx = json.load(open(INDEX, encoding="utf-8"))["cards"]
    fields = json.load(open(FIELDS, encoding="utf-8"))
    snap = {c["cardId"]: c for c in json.load(open(SNAP, encoding="utf-8"))["cards"]}
    jobs = []
    for c in idx:
        f = fields.get(c["file"])
        if not f:
            continue
        k = snap.get(f["officialId"])
        if not k or not k.get("official_image_url"):
            continue
        path = os.path.join(LIB, *c["dir"].split("/"), c["file"])
        jobs.append((c, k, path))
    print("jobs", len(jobs))
    rows = []
    def work(item):
        c, k, path = item
        old_hash = old_size = ""
        if os.path.exists(path):
            raw = open(path, "rb").read()
            old_hash = hashlib.sha256(raw).hexdigest()[:16]
            old_size = len(raw)
        im = download(k["official_image_url"])
        im.save(path, "JPEG", quality=92, optimize=True)
        return c, path, old_hash, old_size, os.path.getsize(path)
    ok = err = 0
    with ThreadPoolExecutor(max_workers=6) as ex:
        futs = [ex.submit(work, j) for j in jobs]
        for f in as_completed(futs):
            try:
                c, path, old_hash, old_size, new_size = f.result()
                rows.append({"file": c["file"], "country": c["country"], "name": c["name"],
                             "path": os.path.relpath(path, ROOT), "old_sha16": old_hash,
                             "old_size": old_size, "new_size": new_size, "status": "replaced"})
                ok += 1
            except Exception as e:
                err += 1
                print("ERR", repr(e))
    with open(MANIFEST, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["file", "country", "name", "path", "old_sha16", "old_size", "new_size", "status"])
        w.writeheader()
        w.writerows(rows)
    print("replaced", ok, "errors", err)


if __name__ == "__main__":
    main()
