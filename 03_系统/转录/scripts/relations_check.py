# -*- coding: utf-8 -*-
"""relations_check.py —— 校验从属/衍生关系图。"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import OFFICIAL, DATA

FIELDS = os.path.join(OFFICIAL, "card_fields.json")
REL = os.path.join(OFFICIAL, "relations.json")
REPORT = os.path.join(DATA, "关系报告.md")


def main():
    fields = json.load(open(FIELDS, encoding="utf-8"))
    rel = json.load(open(REL, encoding="utf-8"))["edges"]
    ids = {f["officialId"] for f in fields.values() if f.get("officialId")}
    keys = {(e["source"], e["target"], e["type"]) for e in rel}
    missing = [(e["source"], e["target"]) for e in rel if e["target"] not in ids or e["source"] not in ids]
    dup = len(rel) - len(keys)
    by_id = {f["officialId"]: f for f in fields.values() if f.get("officialId")}
    no_from = [f["officialId"] for f in fields.values() if f.get("category") == "衍生物" and not f.get("fromRelations")]
    no_to = [f["officialId"] for f in fields.values() if f.get("toRelations") is not None and f.get("category") != "衍生物" and f.get("toRelations") == [] and any(e["source"] == f.get("officialId") for e in rel)]
    vet_no_base = [f["officialId"] for f in fields.values() if f.get("category") == "老兵" and not f.get("baseCard")]
    lines = ["# 关系报告", "", "- 生成时间：2026-11-26",
             "- 关系边：%d" % len(rel),
             "- 缺失目标：%d" % len(missing),
             "- 重复边：%d" % dup,
             "- 无 fromRelations 的衍生物：%d" % len(no_from),
             "- 无 baseCard 的老兵：%d" % len(vet_no_base), "", "## 缺失目标", ""]
    lines += ["- %s -> %s" % x for x in missing] or ["- 无"]
    lines += ["", "## 无 fromRelations 的衍生物", ""]
    lines += ["- %s" % x for x in no_from[:50]] or ["- 无"]
    open(REPORT, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("edges", len(rel), "missing", len(missing), "dup", dup, "no_from", len(no_from), "vet_no_base", len(vet_no_base))
    return 1 if (missing or dup or no_from or vet_no_base) else 0


if __name__ == "__main__":
    sys.exit(main())
