# -*- coding: utf-8 -*-
import csv, json, os, re
TMP = r"C:\Users\Ktu67\AppData\Local\Temp\kzall"
W = r"D:\桌面\卡兹陆\卡牌数据库\05_KARDS 工作台"
CJK = re.compile(r"[\u4e00-\u9fff]")
WORDS = re.compile(r"[A-Za-z]{3,}")
rows = []
for line in open(os.path.join(TMP, "ocr.jsonl"), encoding="utf-8-sig"):
    line = line.strip()
    if not line: continue
    try: r = json.loads(line)
    except Exception: continue
    text = r.get("text") or ""
    cjk = len(CJK.findall(text)); words = WORDS.findall(text)
    suspect = (cjk == 0 and len(words) >= 2) or (len(words) >= 4 and len(words) > cjk)
    rows.append({"id": r.get("id"), "name": r.get("name"), "cjk": cjk, "latin_words": len(words),
                 "suspect": "EN?" if suspect else "", "text": text[:120]})
rows.sort(key=lambda x: (x["suspect"] == "", -x["latin_words"]))
out = os.path.join(W, "design", "全量卡面OCR复核.csv")
with open(out, "w", encoding="utf-8-sig", newline="") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys())); w.writeheader(); w.writerows(rows)
sus = [r for r in rows if r["suspect"]]
print("total", len(rows), "english suspects", len(sus))
for r in sus[:20]:
    print(r["id"], r["name"], "cjk", r["cjk"], "words", r["latin_words"], "|", r["text"])
print("saved", out)
