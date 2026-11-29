# -*- coding: utf-8 -*-
"""link_check.py —— 检查双链：路径存在、卡名别名一致、图片存在、裸链接不歧义。"""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import ROOT, DATA

REPORT = os.path.join(DATA, "链接报告.md")
SKIP_DIRS = {"06_归档", ".obsidian", "00_AI速读"}


def main():
    files = []
    for dp, ds, fs in os.walk(ROOT):
        ds[:] = [d for d in ds if d not in SKIP_DIRS]
        for f in fs:
            files.append(os.path.join(dp, f))
    rels = {os.path.relpath(p, ROOT).replace("\\", "/") for p in files}
    by_base = {}
    for r in rels:
        by_base.setdefault(os.path.basename(r), []).append(r)
    errors = []
    card_links = image_links = bare = 0
    for p in files:
        if not p.endswith(".md"):
            continue
        rt = os.path.relpath(p, ROOT).replace("\\", "/")
        t = open(p, encoding="utf-8").read()
        for m in re.finditer(r"\[\[([^\]]+)\]\]", t):
            raw = m.group(1)
            target = raw.split("|")[0].strip().replace("\\", "/")
            alias = raw.split("|")[1] if "|" in raw else None
            if not target:
                continue
            if target.startswith("01_卡牌数据库/"):
                card_links += 1
                exact = target if target.endswith(".md") else target + ".md"
                if exact not in rels:
                    errors.append((rt, raw, "目标不存在"))
                    continue
                stem = os.path.basename(exact)[:-3] if exact.endswith(".md") else os.path.basename(exact)
                is_card = not exact.endswith("索引.md") and "/类别/" not in exact and not exact.startswith("01_卡牌数据库/总索引") and not exact.startswith("01_卡牌数据库/关系索引") and not exact.startswith("01_卡牌数据库/老兵索引") and not exact.startswith("01_卡牌数据库/衍生物索引")
                if is_card and alias and alias.strip() != stem:
                    errors.append((rt, raw, "卡名别名与目标不一致: " + stem))
            elif re.search(r"\.(jpg|png)$", target, re.I):
                image_links += 1
                if target not in rels:
                    errors.append((rt, raw, "图片不存在"))
            elif "/" not in target:
                bare += 1
                cands = by_base.get(target + ".md") or by_base.get(target)
                if not cands:
                    errors.append((rt, raw, "裸链接无法解析"))
                elif len(cands) > 1:
                    errors.append((rt, raw, "裸链接歧义: " + ",".join(cands)))
    lines = ["# 链接报告", "", "- 检查时间：2026-11-26", "- 卡牌路径链接：%d" % card_links,
             "- 图片链接：%d" % image_links, "- 裸链接：%d" % bare, "- 错误：%d" % len(errors), "", "## 错误", ""]
    lines += ["- %s | %s | %s" % e for e in errors] or ["- 无"]
    open(REPORT, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("card", card_links, "image", image_links, "bare", bare, "errors", len(errors))
    for e in errors[:20]:
        print(e)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
