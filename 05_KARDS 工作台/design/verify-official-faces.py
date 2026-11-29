# -*- coding: utf-8 -*-
"""verify-official-faces.py —— 核对官方 v53 卡面：中文判定 + 与库内文本相似度。"""
import csv, difflib, json, os, re, sqlite3
ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
TMP = r"C:\Users\Ktu67\AppData\Local\Temp\kzoff"
CJK = re.compile(r"[\u4e00-\u9fff]")
ocr = {}
for line in open(os.path.join(TMP, "ocr.jsonl"), encoding="utf-8-sig"):
    line = line.strip()
    if not line: continue
    try: r = json.loads(line)
    except: continue
    ocr[r["id"]] = r.get("text") or ""
con = sqlite3.connect(os.path.join(ROOT, "04_导出", "kards.sqlite")); con.row_factory = sqlite3.Row
cards = {r["id"]: dict(r) for r in con.execute("select id,name,text_flat from cards")}
con.close()
def clean(s):
    s = re.sub(r"[^\u4e00-\u9fff0-9A-Za-z]", "", s or "")
    return s.lower()
rows = []
for cid, text in ocr.items():
    db = cards.get(cid, {})
    cjk = len(CJK.findall(text)); latin = len(re.findall(r"[A-Za-z]", text))
    sim = difflib.SequenceMatcher(None, clean(text), clean(db.get("text_flat"))).ratio()
    status = "ok"
    if cjk < 10: status = "not_chinese"
    elif sim < 0.6: status = "text_diff"
    rows.append({"id": cid, "name": db.get("name"), "cjk": cjk, "latin": latin,
                 "sim": round(sim, 3), "status": status, "ocr": text[:90]})
rows.sort(key=lambda r: (r["status"] != "ok", r["sim"]))
from collections import Counter
print("cards", len(rows), Counter(r["status"] for r in rows))
print("low sim (<0.6):")
for r in rows:
    if r["status"] != "ok": print(r["status"], r["name"], "sim", r["sim"], "cjk", r["cjk"], "|", r["ocr"])
out = os.path.join(W, "design", "官方卡面核对.csv")
with open(out, "w", encoding="utf-8-sig", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
print("saved", out)
