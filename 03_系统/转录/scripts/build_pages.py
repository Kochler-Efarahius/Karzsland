# -*- coding: utf-8 -*-
"""build_pages.py —— 生成总索引、类别/关键词/系列/关系索引。"""
import json, os, re, sys
from collections import Counter, defaultdict
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, OFFICIAL

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
FIELDS = os.path.join(OFFICIAL, "card_fields.json")
REL = os.path.join(OFFICIAL, "relations.json")


def cost_dir(cost):
    cost = int(cost)
    if cost == 0: return "0费"
    if 1 <= cost <= 10: return "%d费" % cost
    return "11费以上"


def parse_fm(p):
    t = open(p, encoding="utf-8").read()
    parts = t.split("---", 2)
    fm = {}
    if len(parts) >= 3:
        for line in parts[1].splitlines():
            if ":" in line and not line.startswith(" "):
                k, v = line.split(":", 1)
                fm[k.strip()] = v.strip().strip('"')
    return fm


def link(row):
    return "[[01_卡牌数据库/%s/%s/%s|%s]]" % (row["nation"], row["cost_dir"], row["name"], row["name"])


def main():
    idx = json.load(open(INDEX, encoding="utf-8"))["cards"]
    fields = json.load(open(FIELDS, encoding="utf-8"))
    rel = json.load(open(REL, encoding="utf-8"))["edges"] if os.path.exists(REL) else []
    md_by_src = {}
    for dp, ds, fs in os.walk(DATA):
        ds[:] = [d for d in ds if d != ".obsidian"]
        for f in fs:
            if f.endswith(".md") and not f.endswith("索引.md") and f not in ("转录报告.md", "卡牌数据控制.md", "官方对账.md", "总索引.md", "关系报告.md", "语言修订记录.md"):
                p = os.path.join(dp, f)
                fm = parse_fm(p)
                if fm.get("来源文件"):
                    md_by_src[fm["来源文件"]] = (p, fm)
    rows = []
    for c in idx:
        p, fm = md_by_src.get(c["file"], (None, {}))
        if not p:
            continue
        f = fields.get(c["file"], {})
        rows.append({
            "id": f.get("officialId") or c["id"], "name": fm.get("卡名", c["name"]),
            "nation": fm.get("国家", c["country"]), "cost": c["cost"], "cost_dir": cost_dir(c["cost"]),
            "type": fm.get("类型", ""), "rarity": fm.get("稀有度", ""), "series": fm.get("系列", ""),
            "category": f.get("category", "官方"), "playable": bool(f.get("playable", True)),
            "keywords": [x.strip() for x in fm.get("关键词", "[]").strip("[]").split(",") if x.strip()],
            "importCode": f.get("importCode", ""), "path": os.path.relpath(p, DATA),
        })
    by_id = {r["id"]: r for r in rows}
    for sub in ("类别", "关键词", "系列"):
        d = os.path.join(DATA, sub)
        os.makedirs(d, exist_ok=True)
        for f in os.listdir(d):
            if f.endswith(".md"):
                os.remove(os.path.join(d, f))
    cats = Counter(r["category"] for r in rows)
    nations = Counter(r["nation"] for r in rows)
    types = Counter(r["type"] for r in rows)
    rar = Counter(r["rarity"] for r in rows)
    play = Counter("是" if r["playable"] else "否" for r in rows)
    # 总索引
    L = ["# 总索引", "", "> 2026-11-26 · %d 张 · 官方 v54 · 分类：官方 %d / 老兵 %d / 衍生物 %d" % (len(rows), cats.get("官方", 0), cats.get("老兵", 0), cats.get("衍生物", 0)), "",
         "## 分类", ""]
    for c in ("官方", "老兵", "衍生物"):
        L.append("- [[01_卡牌数据库/类别/%s|%s（%d）]]" % (c, c, cats.get(c, 0)))
    L += ["- [[01_卡牌数据库/类别/DIY|DIY（0）]]", "", "## 国家", ""]
    for n in sorted(nations):
        L.append("- [[01_卡牌数据库/%s/%s索引|%s（%d）]]" % (n, n, n, nations[n]))
    L += ["", "## 统计", "", "| 维度 | 数值 |", "|---|---|"]
    L.append("| 总卡数 | %d |" % len(rows))
    L.append("| 可构筑 | 是 %d / 否 %d |" % (play.get("是", 0), play.get("否", 0)))
    L.append("| 稀有度 | " + " / ".join("%s %d" % (k, rar[k]) for k in sorted(rar)) + " |")
    L.append("| 类型 | " + " / ".join("%s %d" % (k, types[k]) for k in sorted(types)) + " |")
    hq_path = os.path.join(DATA, "..", "03_系统", "数据", "hqs.json")
    hq_path = os.path.abspath(hq_path)
    hq_rows = json.load(open(hq_path, encoding="utf-8"))["hqs"] if os.path.exists(hq_path) else []
    L += ["", "## 标签", "- [[01_卡牌数据库/标签/标签索引|标签索引]]", "- [[01_卡牌数据库/标签/高频复核|高频复核]]", "", "## 总部", ""]
    for h in hq_rows:
        L.append("- [[01_卡牌数据库/总部/%s|%s]] · %s" % (h["name"], h["name"], h["nation"]))
    L += ["", "## 其他", "", "- [[01_卡牌数据库/关系索引|关系索引（382 条）]]",
          "- [[01_卡牌数据库/老兵索引|老兵索引]]", "- [[01_卡牌数据库/衍生物索引|衍生物索引]]",
          "- [[01_卡牌数据库/官方对账|官方对账]]", "- [[01_卡牌数据库/转录报告|转录报告]]",
          "- [[数据库总说明书]]", "- [[结构说明书]]", ""]
    open(os.path.join(DATA, "总索引.md"), "w", encoding="utf-8").write("\n".join(L))
    # 类别页
    for cat in ("官方", "老兵", "衍生物"):
        rows_c = [r for r in rows if r["category"] == cat]
        L = ["# %s（%d）" % (cat, len(rows_c)), "", "| 卡名 | 国家 | 费用 | 类型 | 稀有度 | 导入码 |", "|---|---|---|---|---|---|"]
        for r in sorted(rows_c, key=lambda x: (x["nation"], x["cost"], x["name"])):
            L.append("| %s | %s | %d | %s | %s | %s |" % (link(r), r["nation"], r["cost"], r["type"], r["rarity"], r["importCode"]))
        open(os.path.join(DATA, "类别", cat + ".md"), "w", encoding="utf-8").write("\n".join(L) + "\n")
    open(os.path.join(DATA, "类别", "DIY.md"), "w", encoding="utf-8").write("# DIY（0）\n\n预留：DIY 卡放在 01_卡牌数据库/DIY/，不参与官方 1646 计数。\n")
    # 关键词页
    by_kw = defaultdict(list)
    for r in rows:
        for k in r["keywords"]:
            by_kw[k].append(r)
    for kw, rs in sorted(by_kw.items()):
        L = ["# %s（%d）" % (kw, len(rs)), "", "| 卡名 | 国家 | 费用 | 类型 | 类别 |", "|---|---|---|---|---|"]
        for r in sorted(rs, key=lambda x: (x["nation"], x["cost"], x["name"])):
            L.append("| %s | %s | %d | %s | %s |" % (link(r), r["nation"], r["cost"], r["type"], r["category"]))
        fn = re.sub(r"[\\/:*?\"<>|]", "_", kw) + ".md"
        open(os.path.join(DATA, "关键词", fn), "w", encoding="utf-8").write("\n".join(L) + "\n")
    # 系列页
    by_series = defaultdict(list)
    for r in rows:
        by_series[r["series"]].append(r)
    for s, rs in sorted(by_series.items()):
        L = ["# %s（%d）" % (s, len(rs)), "", "| 卡名 | 国家 | 费用 | 类型 | 类别 |", "|---|---|---|---|---|"]
        for r in sorted(rs, key=lambda x: (x["nation"], x["cost"], x["name"])):
            L.append("| %s | %s | %d | %s | %s |" % (link(r), r["nation"], r["cost"], r["type"], r["category"]))
        fn = re.sub(r"[\\/:*?\"<>|]", "_", s) + ".md"
        open(os.path.join(DATA, "系列", fn), "w", encoding="utf-8").write("\n".join(L) + "\n")
    # 老兵/衍生物索引
    for cat, fn in (("老兵", "老兵索引.md"), ("衍生物", "衍生物索引.md")):
        rows_c = [r for r in rows if r["category"] == cat]
        L = ["# %s索引（%d）" % (cat, len(rows_c)), "", "| 卡名 | 国家 | 费用 | 类型 | 基础卡/导入码 |", "|---|---|---|---|---|"]
        for r in sorted(rows_c, key=lambda x: (x["nation"], x["cost"], x["name"])):
            L.append("| %s | %s | %d | %s | %s |" % (link(r), r["nation"], r["cost"], r["type"], r["importCode"]))
        open(os.path.join(DATA, fn), "w", encoding="utf-8").write("\n".join(L) + "\n")
    # 关系索引
    L = ["# 关系索引", "", "共 %d 条关系边。父卡→衍生物、基础卡→老兵。", ""]
    L.append("| 来源 | 类型 | 目标 |")
    L.append("|---|---|---|")
    for e in rel:
        s = by_id.get(e["source"])
        t = by_id.get(e["target"])
        L.append("| %s | %s | %s |" % (link(s) if s else e.get("sourceName", e["source"]), e["type"], link(t) if t else e.get("targetName", e["target"])))
    open(os.path.join(DATA, "关系索引.md"), "w", encoding="utf-8").write("\n".join(L) + "\n")
    json.dump({"cards": len(rows), "categories": dict(cats), "nations": dict(nations),
               "types": dict(types), "rarity": dict(rar), "playable": dict(play),
               "relations": len(rel)}, open(os.path.join(DATA, "统计.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("pages", len(rows), "categories", dict(cats), "relations", len(rel))


if __name__ == "__main__":
    main()