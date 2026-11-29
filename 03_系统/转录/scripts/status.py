# -*- coding: utf-8 -*-
"""status.py —— 进度自检：每国卡数 / 已转录数 / 剩余拼贴数。"""
import json, os

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
TRANS = os.path.join(HERE, "data", "transcripts")
SHEETS = os.path.join(HERE, "data", "sheets")

with open(INDEX, encoding="utf-8") as f:
    idx = json.load(f)

done = set()
if os.path.isdir(TRANS):
    for root, _d, files in os.walk(TRANS):
        for fn in files:
            p = os.path.join(root, fn)
            try:
                if fn.endswith(".jsonl"):
                    for line in open(p, encoding="utf-8"):
                        line = line.strip()
                        if line:
                            r = json.loads(line)
                            if r.get("id"):
                                done.add(r["id"])
                elif fn.endswith(".json"):
                    d = json.load(open(p, encoding="utf-8"))
                    recs = d.get("records") if isinstance(d, dict) and "records" in d else (d if isinstance(d, list) else [d])
                    for r in recs:
                        if isinstance(r, dict) and r.get("id"):
                            done.add(r["id"])
            except Exception:
                pass

rows = {}
for c in idx["cards"]:
    r = rows.setdefault(c["country"], [0, 0])
    r[0] += 1
    if c["id"] in done:
        r[1] += 1

for k in sorted(rows):
    total, d = rows[k]
    man = os.path.join(SHEETS, k + ".json")
    ns = len(json.load(open(man, encoding="utf-8"))["sheets"]) if os.path.exists(man) else 0
    print("%s  卡 %d  已转录 %d  剩余 %d  拼贴 %d 张" % (k, total, d, total - d, ns))
print("TOTAL", sum(v[0] for v in rows.values()), "DONE", len([c for c in idx["cards"] if c["id"] in done]))
