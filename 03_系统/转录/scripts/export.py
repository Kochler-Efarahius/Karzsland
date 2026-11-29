# -*- coding: utf-8 -*-
"""export.py —— 生成 04_导出 的 cards.jsonl/csv/sqlite/relations/metadata。"""
import csv, json, os, re, sqlite3, sys
from collections import Counter
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, OFFICIAL, EXPORT

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
FIELDS = os.path.join(OFFICIAL, "card_fields.json")
REL = os.path.join(OFFICIAL, "relations.json")


def cost_dir(cost):
    cost = int(cost)
    if cost == 0:
        return "0费"
    if 1 <= cost <= 10:
        return "%d费" % cost
    return "11费以上"


def parse_md(path):
    t = open(path, encoding="utf-8").read()
    parts = t.split("---", 2)
    fm = {}
    if len(parts) >= 3:
        for line in parts[1].splitlines():
            if ":" in line and not line.startswith(" "):
                k, v = line.split(":", 1)
                fm[k.strip()] = v.strip().strip('"')
    body = parts[-1]
    body = body.split("## 从属与衍生", 1)[0].split("## 卡牌评价", 1)[0]
    body = re.sub(r"^# .*$", "", body, flags=re.M).replace("**", "")
    lines = [x.strip() for x in body.splitlines() if x.strip() and x.strip() != "-"]
    return fm, lines


def listval(v):
    return [x.strip() for x in (v or "").strip().strip("[]").split(",") if x.strip()]


def main():
    idx = json.load(open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "data", "index.json"), encoding="utf-8"))["cards"]
    fields = json.load(open(FIELDS, encoding="utf-8"))
    rels = json.load(open(REL, encoding="utf-8"))["edges"] if os.path.exists(REL) else []
    md_by_src = {}
    for dp, ds, fs in os.walk(DATA):
        ds[:] = [d for d in ds if d != ".obsidian"]
        for f in fs:
            if f.endswith(".md") and not f.endswith("索引.md") and f not in ("转录报告.md", "卡牌数据控制.md", "官方对账.md", "总索引.md", "关系报告.md", "语言修订记录.md"):
                p = os.path.join(dp, f)
                fm, lines = parse_md(p)
                if fm.get("来源文件"):
                    md_by_src[fm["来源文件"]] = (p, fm, lines)
    os.makedirs(EXPORT, exist_ok=True)
    rows = []
    for c in idx:
        p, fm, lines = md_by_src.get(c["file"], (None, {}, []))
        f = fields.get(c["file"], {})
        rows.append({
            "id": f.get("officialId") or c["id"],
            "officialId": f.get("officialId", ""),
            "name": fm.get("卡名", c["name"]),
            "officialName": f.get("officialName", ""),
            "nation": fm.get("国家", c["country"]),
            "cost": int(fm.get("费用") or c["cost"]),
            "actionCost": int(fm["行动花费"]) if fm.get("行动花费") else None,
            "rarity": fm.get("稀有度", c["rarity"]),
            "type": fm.get("类型", ""),
            "series": fm.get("系列", c["series"]),
            "category": f.get("category", "官方"),
            "variant": f.get("variant", "无"),
            "playable": bool(f.get("playable", True)),
            "pool": f.get("pool", ""),
            "keywords": [x.strip() for x in fm.get("关键词", "[]").strip("[]").split(",") if x.strip()],
            "triggers": listval(fm.get("触发")),
            "effects": listval(fm.get("效果")),
            "targets": listval(fm.get("目标")),
            "tagSource": fm.get("标签来源", ""),
            "attack": int(fm["攻击"]) if fm.get("攻击") else None,
            "defense": int(fm["防御"]) if fm.get("防御") else None,
            "importCode": f.get("importCode", ""),
            "english": f.get("english", ""),
            "officialStatus": f.get("officialStatus", ""),
            "baseCard": f.get("baseCard", ""),
            "aliases": f.get("aliases", []),
            "language": fm.get("语言", "zh-Hans"),
            "textLines": lines,
            "textFlat": "".join(lines),
            "fromRelations": f.get("fromRelations", []),
            "toRelations": f.get("toRelations", []),
            "relationSource": f.get("relationSource", ""),
            "image": fm.get("图片", ""),
            "imageRel": re.sub(r"^02_卡牌图片库/", "", re.sub(r"^\[\[|\]\]$", "", fm.get("图片", ""))),
            "sourceFile": c["file"],
            "mdPath": os.path.relpath(p, DATA).replace("\\", "/") if p else "",
            "designer": fm.get("设计者", ""),
            "diyStatus": fm.get("DIY状态", ""),
            "diyVersion": fm.get("DIY版本", ""),
        })
    with open(os.path.join(EXPORT, "cards.jsonl"), "w", encoding="utf-8") as f:
        for r in rows:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
    fields_csv = ["id", "officialId", "name", "nation", "cost", "actionCost", "rarity", "type", "series",
                  "category", "variant", "playable", "pool", "keywords", "triggers", "effects", "targets", "attack", "defense", "importCode",
                  "english", "officialStatus", "baseCard", "textFlat"]
    with open(os.path.join(EXPORT, "cards.csv"), "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields_csv, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            d = dict(r)
            d["keywords"] = ",".join(r["keywords"])
            d["triggers"] = ",".join(r["triggers"])
            d["effects"] = ",".join(r["effects"])
            d["targets"] = ",".join(r["targets"])
            w.writerow(d)
    db = os.path.join(EXPORT, "kards.sqlite")
    con = sqlite3.connect(db)
    cur = con.cursor()
    cur.executescript("""
    DROP TABLE IF EXISTS cards;
    DROP TABLE IF EXISTS card_keywords;
    DROP TABLE IF EXISTS card_relations;
    DROP TABLE IF EXISTS metadata;
    CREATE TABLE cards (id TEXT PRIMARY KEY, official_id TEXT, name TEXT, official_name TEXT, nation TEXT,
      cost INTEGER, action_cost INTEGER, rarity TEXT, type TEXT, series TEXT, category TEXT, variant TEXT,
      playable INTEGER, pool TEXT, attack INTEGER, defense INTEGER, import_code TEXT, english TEXT,
      official_status TEXT, base_card TEXT, text_flat TEXT, image TEXT, image_rel TEXT, source_file TEXT,
      md_path TEXT, designer TEXT, diy_status TEXT, diy_version TEXT,
      triggers TEXT, effects TEXT, targets TEXT, tag_source TEXT);
    CREATE TABLE card_keywords (card_id TEXT, keyword TEXT, position INTEGER);
    CREATE TABLE card_relations (source TEXT, target TEXT, type TEXT, source_name TEXT, target_name TEXT);
    CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT);
    """)
    for r in rows:
        cur.execute("""INSERT INTO cards VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""", (
            r["id"], r["officialId"], r["name"], r["officialName"], r["nation"], r["cost"], r["actionCost"],
            r["rarity"], r["type"], r["series"], r["category"], r["variant"], int(r["playable"]), r["pool"],
            r["attack"], r["defense"], r["importCode"], r["english"], r["officialStatus"], r["baseCard"],
            r["textFlat"], r["image"], r["imageRel"], r["sourceFile"], r["mdPath"], r["designer"], r["diyStatus"], r["diyVersion"],
            json.dumps(r["triggers"], ensure_ascii=False), json.dumps(r["effects"], ensure_ascii=False),
            json.dumps(r["targets"], ensure_ascii=False), r["tagSource"]))
        for i, kw in enumerate(r["keywords"]):
            cur.execute("INSERT INTO card_keywords VALUES (?,?,?)", (r["id"], kw, i))
    for e in rels:
        cur.execute("INSERT INTO card_relations VALUES (?,?,?,?,?)", (e["source"], e["target"], e["type"], e.get("sourceName", ""), e.get("targetName", "")))
    counts = Counter(r["category"] for r in rows)
    meta = {"schema_version": 1, "card_count": len(rows), "category_counts": dict(counts),
            "official_version": "v54", "build_time": "2026-11-26", "relation_count": len(rels)}
    for k, v in meta.items():
        cur.execute("INSERT INTO metadata VALUES (?,?)", (k, json.dumps(v, ensure_ascii=False)))
    con.commit(); con.close()
    with open(os.path.join(EXPORT, "relations.jsonl"), "w", encoding="utf-8") as f:
        for e in rels:
            f.write(json.dumps(e, ensure_ascii=False) + "\n")
    with open(os.path.join(EXPORT, "cards_diy.jsonl"), "w", encoding="utf-8") as f:
        pass
    json.dump(meta, open(os.path.join(EXPORT, "metadata.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("exported", len(rows), "cards", len(rels), "relations", dict(counts))


if __name__ == "__main__":
    main()