# -*- coding: utf-8 -*-
"""tags_check.py —— 检查触发/效果/目标标签覆盖率与枚举。"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
EXPORT = os.path.join(ROOT, "04_导出")
AI = os.path.join(ROOT, "00_AI速读")
DATA = os.path.join(ROOT, "03_系统", "数据")
REPORT = os.path.join(ROOT, "01_卡牌数据库", "标签报告.md")


def main():
    cards = [json.loads(x) for x in open(os.path.join(EXPORT, "cards.jsonl"), encoding="utf-8") if x.strip()]
    defs = json.load(open(os.path.join(DATA, "tags.json"), encoding="utf-8"))["definitions"]
    overrides = json.load(open(os.path.join(DATA, "tag_overrides.json"), encoding="utf-8")).get("overrides", {})
    ids = {c.get("officialId") or c["id"] for c in cards}
    errs = []
    for oid, ov in overrides.items():
        if oid not in ids:
            errs.append((oid, "override 指向不存在的卡"))
        for field, key in (("triggers", "trigger"), ("effects", "effect"), ("targets", "target")):
            for v in ov.get(field, []):
                if v not in defs[key]:
                    errs.append((oid, "override 未知 %s: %s" % (field, v)))
    for c in cards:
        for field, key in (("triggers", "trigger"), ("effects", "effect"), ("targets", "target")):
            vals = c.get(field) or []
            if not vals:
                errs.append((c["name"], "空 " + field))
            for v in vals:
                if v not in defs[key]:
                    errs.append((c["name"], "未知 %s: %s" % (field, v)))
    lines = ["# 标签报告", "", "- 卡数：%d" % len(cards), "- 错误：%d" % len(errs), "", "## 错误", ""]
    lines += ["- %s | %s" % e for e in errs] or ["- 无"]
    open(REPORT, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("cards", len(cards), "errors", len(errs))
    for e in errs[:20]:
        print(e)
    return 1 if errs else 0


if __name__ == "__main__":
    sys.exit(main())