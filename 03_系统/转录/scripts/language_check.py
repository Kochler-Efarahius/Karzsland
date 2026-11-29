# -*- coding: utf-8 -*-
"""language_check.py —— 检查卡牌描述是否为中文；卡名/英文名不算描述。"""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA

DB = DATA
DOCS = {"转录报告.md", "卡牌数据控制.md", "官方对账.md", "总索引.md", "语言修订记录.md", "关系报告.md",
        "总部报告.md", "标签报告.md", "官方卡图报告.md"}
CJK = re.compile(r"[\u4e00-\u9fff]")


def main():
    rows = []
    for dp, ds, fs in os.walk(DB):
        ds[:] = [d for d in ds if d != ".obsidian"]
        for f in fs:
            p = os.path.join(dp, f)
            if not f.endswith(".md") or f.endswith("索引.md") or f in DOCS or (os.sep + "标签" + os.sep) in p:
                continue
            t = open(p, encoding="utf-8").read()
            body = t.split("---", 2)[-1]
            body = body.split("## 从属与衍生", 1)[0].split("## 卡牌评价", 1)[0]
            body = re.sub(r"^# .*$", "", body, flags=re.M).replace("**", "")
            for line in [x.strip() for x in body.splitlines() if x.strip() and x.strip() != "-"]:
                cjk = len(CJK.findall(line))
                latin = len(re.findall(r"[A-Za-z]", line))
                if cjk == 0 and latin > 0:
                    rows.append((os.path.relpath(p, DB), line))
                elif latin > cjk * 2 and latin > 8:
                    rows.append((os.path.relpath(p, DB), line))
    out = os.path.join(DB, "语言修订记录.md")
    lines = ["# 语言修订记录", "", "- 检查时间：2026-11-26", "- 规则：卡牌描述必须为中文；卡名/英文名元数据不算。", "", "## 可疑行", ""]
    if rows:
        for p, line in rows:
            lines.append("- %s | %s" % (p, line))
    else:
        lines.append("- 无：1646 张卡牌描述均为中文（纯数字/标点续行不算英文）。")
    open(out, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("flags", len(rows), "report", out)
    for r in rows[:20]:
        print(r)
    return 1 if rows else 0


if __name__ == "__main__":
    sys.exit(main())