# -*- coding: utf-8 -*-
"""validate.py —— 质检：md 与源卡图一一对应、字段合法、正文完整，输出报告。

用法:
    python validate.py [--db <K数据库>] [--report <报告路径>]
退出码 0 = 全部通过；1 = 有错误（见报告）。
"""
import argparse, json, os, re, sys
from paths import DATA, IMAGES

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
SRC = IMAGES
DEFAULT_DB = DATA

RARITY = {"金卡", "银卡", "铜卡", "铁卡"}
TYPES = {"步兵单位", "坦克单位", "火炮单位", "战斗机单位", "轰炸机单位", "指令", "反制"}
REQ = ["卡名", "国家", "费用", "稀有度", "类型", "系列", "关键词", "来源文件", "转录", "图片"]


def read_fm(path):
    """读 YAML frontmatter 与正文，返回 (dict, body)。"""
    with open(path, encoding="utf-8") as f:
        txt = f.read()
    if not txt.startswith("---"):
        return {}, txt
    parts = txt.split("---", 2)
    if len(parts) < 3:
        return {}, txt
    fm = {}
    for line in parts[1].splitlines():
        if not line.strip() or line.startswith(" "):
            continue
        if ":" in line:
            k, v = line.split(":", 1)
            fm[k.strip()] = v.strip().strip('"')
    return fm, parts[2]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--db", default=DEFAULT_DB)
    ap.add_argument("--report", default=os.path.join(DEFAULT_DB, "转录报告.md"))
    a = ap.parse_args()

    with open(INDEX, encoding="utf-8") as f:
        idx = json.load(f)
    cards = {c["id"]: c for c in idx["cards"]}

    md_paths = []
    for root, dirs, files in os.walk(a.db):
        dirs[:] = [d for d in dirs if d not in (".obsidian", "关键词", "系列", "类别", "DIY", "总部", "标签")]
        if ".obsidian" in root:
            continue
        for fn in files:
            if not fn.endswith(".md"):
                continue
            if fn.endswith("索引.md") or fn in ("转录报告.md", "卡牌数据控制.md", "官方对账.md", "总索引.md",
                                                  "关系索引.md", "老兵索引.md", "衍生物索引.md",
                                                  "关系报告.md", "语言修订记录.md"):
                continue
            # 库根目录的说明类文档不算卡牌
            if os.path.normpath(root) == os.path.normpath(a.db):
                continue
            md_paths.append(os.path.join(root, fn))

    errs, warns, suspect, pending, seen_src = [], [], [], [], {}
    by_rarity, by_type = {}, {}

    for p in md_paths:
        fm, body = read_fm(p)
        rel = os.path.relpath(p, a.db)
        missing = [k for k in REQ if k not in fm]
        if missing:
            errs.append(("字段缺失", rel, "缺 " + "/".join(missing)))
            continue
        src = fm["来源文件"]
        seen_src.setdefault(src, []).append(rel)
        card = cards.get(src[:-4] if src.lower().endswith(".jpg") else src)
        if card is None:
            errs.append(("来源文件无法反查", rel, src))
            continue
        if not os.path.exists(os.path.join(SRC, card["dir"], card["file"])):
            errs.append(("源图不存在", rel, src))
        mlink = re.search(r"\[\[(.+?)\]\]", fm.get("图片", ""))
        if not mlink:
            errs.append(("图片链接格式错误", rel, fm.get("图片", "")))
        else:
            vault_root = os.path.dirname(os.path.normpath(a.db))  # 库根 = Kards丨数据库 的上一级
            if not os.path.exists(os.path.join(vault_root, *mlink.group(1).split("/"))):
                errs.append(("图片双链指向不存在", rel, mlink.group(1)))
        if "## 卡牌评价" not in body:
            errs.append(("缺少「卡牌评价」", rel, ""))
        else:
            tail = body.split("## 卡牌评价", 1)[1].strip()
            if tail:
                errs.append(("卡牌评价下方不应有内容", rel, tail[:30]))
        if fm["稀有度"] not in RARITY and fm["稀有度"] != "衍生物":
            errs.append(("稀有度非法", rel, fm["稀有度"]))
        if fm["类型"] not in TYPES:
            errs.append(("类型非法", rel, fm["类型"]))
        if str(card["cost"]) != fm["费用"]:
            errs.append(("费用与文件名不符", rel, fm["费用"] + " vs " + str(card["cost"])))
        if not body.strip() or "[待转录]" in body:
            pending.append(rel)
        if fm["转录"] == "存疑" or "[存疑]" in body:
            suspect.append(rel)
        by_rarity[fm["稀有度"]] = by_rarity.get(fm["稀有度"], 0) + 1
        by_type[fm["类型"]] = by_type.get(fm["类型"], 0) + 1

    for src, paths in seen_src.items():
        if len(paths) > 1:
            warns.append(("同一源图对应多个 md", "、".join(paths), src))

    covered = set(cards) - {s[:-4] if s.lower().endswith(".jpg") else s for s in seen_src}
    for cid in sorted(covered):
        errs.append(("漏卡", cards[cid]["country"] + "/" + cards[cid]["file"], "没有对应 md"))

    lines = ["# 转录报告", "",
             "- 生成时间: " + __import__("datetime").datetime.now().strftime("%Y-%m-%d %H:%M:%S"),
             "- 源卡图: %d 张" % len(cards),
             "- 已生成 md: %d 个" % len(md_paths),
             "- 待转录: %d 个" % len(pending),
             "- 存疑: %d 个" % len(suspect),
             "- 错误: %d 条 / 警告: %d 条" % (len(errs), len(warns)), "",
             "## 按稀有度", ""]
    for k in sorted(by_rarity):
        lines.append("- %s: %d" % (k, by_rarity[k]))
    lines += ["", "## 按类型", ""]
    for k in sorted(by_type):
        lines.append("- %s: %d" % (k, by_type[k]))
    lines += ["", "## 待转录清单", ""]
    shown = pending[:200]
    lines += ["- " + p for p in shown] or ["- 无"]
    if len(pending) > len(shown):
        lines.append("- …（其余 %d 条省略）" % (len(pending) - len(shown)))
    lines += ["", "## 存疑清单", ""]
    lines += ["- " + p for p in suspect] or ["- 无"]
    lines += ["", "## 错误", ""]
    lines += ["- %s | %s | %s" % (t, p, d) for t, p, d in errs] or ["- 无"]
    lines += ["", "## 警告", ""]
    lines += ["- %s | %s | %s" % (t, p, d) for t, p, d in warns] or ["- 无"]

    with open(a.report, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print("md", len(md_paths), "pending", len(pending), "suspect", len(suspect),
          "errors", len(errs), "warns", len(warns))
    return 1 if errs else 0


if __name__ == "__main__":
    sys.exit(main())
