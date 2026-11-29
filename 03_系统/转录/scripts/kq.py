# -*- coding: utf-8 -*-
"""kq.py —— 命令行查卡。"""
import argparse, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import EXPORT

DATA = os.path.join(EXPORT, "cards.jsonl")


def load():
    return [json.loads(x) for x in open(DATA, encoding="utf-8") if x.strip()]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--q", default="")
    ap.add_argument("--nation", default="")
    ap.add_argument("--cost", type=int)
    ap.add_argument("--cost-max", type=int)
    ap.add_argument("--type", default="")
    ap.add_argument("--rarity", default="")
    ap.add_argument("--keyword", default="")
    ap.add_argument("--category", default="")
    ap.add_argument("--playable", default="")
    ap.add_argument("--pool", default="")
    ap.add_argument("--code", default="")
    ap.add_argument("--text", default="")
    ap.add_argument("--limit", type=int, default=50)
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    rows = load()
    out = []
    for r in rows:
        if a.q and a.q not in r["name"] and a.q not in r.get("officialName", ""):
            continue
        if a.nation and r["nation"] != a.nation:
            continue
        if a.cost is not None and r["cost"] != a.cost:
            continue
        if a.cost_max is not None and r["cost"] > a.cost_max:
            continue
        if a.type and r["type"] != a.type:
            continue
        if a.rarity and r["rarity"] != a.rarity:
            continue
        if a.keyword and a.keyword not in r["keywords"]:
            continue
        if a.category and r["category"] != a.category:
            continue
        if a.playable and ("是" if r["playable"] else "否") != a.playable:
            continue
        if a.pool and r["pool"] != a.pool:
            continue
        if a.code and r["importCode"] != a.code:
            continue
        if a.text and a.text not in r.get("textFlat", ""):
            continue
        out.append(r)
    out = out[:a.limit]
    if a.json:
        print(json.dumps(out, ensure_ascii=False, indent=1))
        return 0
    print("%-24s %-6s %-4s %-10s %-6s %-6s %s" % ("卡名", "国家", "费用", "类型", "类别", "导入", "ID"))
    for r in out:
        print("%-24s %-6s %-4d %-10s %-6s %-6s %s" % (r["name"][:24], r["nation"], r["cost"], r["type"], r["category"], r["importCode"], r["id"]))
    print("共", len(out), "条")
    return 0


if __name__ == "__main__":
    sys.exit(main())
