# -*- coding: utf-8 -*-
"""build_tag_pages.py —— 生成标签索引/触发/效果/目标/高频复核页。"""
import json, os, sys
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
DATA = os.path.join(ROOT, "03_系统", "数据")
EXPORT = os.path.join(ROOT, "04_导出")
DB = os.path.join(ROOT, "01_卡牌数据库", "标签")


def link(c):
    return "[[01_卡牌数据库/%s|%s]]" % (c["mdPath"].replace("\\", "/"), c["name"])


def main():
    os.makedirs(DB, exist_ok=True)
    cards = [json.loads(x) for x in open(os.path.join(EXPORT, "cards.jsonl"), encoding="utf-8") if x.strip()]
    defs = json.load(open(os.path.join(DATA, "tags.json"), encoding="utf-8"))
    D = defs["definitions"]; counts = defs["counts"]
    labels = [("触发", "triggers", "trigger"), ("效果", "effects", "effect"), ("目标", "targets", "target")]
    for title, field, key in labels:
        lines = ["# " + title, "", "共 %d 张；自动标签可人工覆盖。" % counts["cards"], ""]
        for tag in D[key]:
            rows = [c for c in cards if tag in (c.get(field) or [])]
            lines += ["## " + tag + "（%d）" % len(rows), ""]
            for c in rows:
                lines.append("- %s · %s · %sK" % (link(c), c["nation"], c["cost"]))
            lines.append("")
        open(os.path.join(DB, title + ".md"), "w", encoding="utf-8").write("\n".join(lines))
    high = []
    for title, field, key in labels:
        for tag, n in counts[key].items():
            if n >= 100:
                rows = [c for c in cards if tag in (c.get(field) or [])]
                high.append((n, title, tag, rows[:5]))
    high.sort(reverse=True)
    lines = ["# 高频标签复核", "", "范围：计数 ≥100 的标签；样本 5 张；自动标签初版。", ""]
    for n, title, tag, rows in high:
        lines += ["## %s / %s（%d）" % (title, tag, n), ""]
        for c in rows:
            lines.append("- %s · %s · %sK" % (link(c), c["nation"], c["cost"]))
        lines.append("")
    open(os.path.join(DB, "高频复核.md"), "w", encoding="utf-8").write("\n".join(lines))
    idx = ["# 标签索引", "", "- [[01_卡牌数据库/标签/触发|触发]]", "- [[01_卡牌数据库/标签/效果|效果]]",
           "- [[01_卡牌数据库/标签/目标|目标]]", "- [[01_卡牌数据库/标签/高频复核|高频复核]]", "",
           "## 统计", "", "| 维度 | 卡片数 |", "|---|---|", "| 总卡 | %d |" % counts["cards"]]
    for title, field, key in labels:
        idx.append("| %s | %d |" % (title, sum(1 for c in cards if c.get(field))))
    open(os.path.join(DB, "标签索引.md"), "w", encoding="utf-8").write("\n".join(idx) + "\n")
    print("tags", len(D["trigger"]) + len(D["effect"]) + len(D["target"]), "high", len(high))


if __name__ == "__main__":
    main()
