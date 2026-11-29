# -*- coding: utf-8 -*-
"""official_sync.py —— 卡兹军械库官方数据快照、映射、差异审计。

用法:
    python official_sync.py snapshot
    python official_sync.py map
    python official_sync.py audit
"""
import argparse, csv, json, os, re, sys, urllib.request
from difflib import SequenceMatcher

from paths import ROOT, TRANSCRIPTS, OFFICIAL, DATA as DATA_DIR

SKILL = TRANSCRIPTS
DATA = os.path.join(SKILL, "data")
OFF = OFFICIAL
INDEX = os.path.join(DATA, "index.json")
DB = DATA_DIR
KARSENAL = "https://karsenal.netlify.app/data.json"
SNAPSHOT = os.path.join(OFF, "karsenal_v54_2026-11-25.json")
CARDS_CSV = os.path.join(OFF, "cards.csv")
MAP_JSON = os.path.join(OFF, "official_map.json")
MANUAL_CSV = os.path.join(OFF, "manual_map.csv")
AUDIT_CSV = os.path.join(OFF, "官方核对清单.csv")
REPORT = os.path.join(DB, "官方对账.md")

FACTION = {"01德国": "Germany", "02英国": "Britain", "03日本": "Japan", "04苏联": "Soviet",
           "05美国": "USA", "06法国": "France", "07意大利": "Italy", "08波兰": "Poland",
           "09芬兰": "Finland", "10澳新": "Anzac"}
TYPE = {"步兵单位": "infantry", "坦克单位": "tank", "火炮单位": "artillery",
        "战斗机单位": "fighter", "轰炸机单位": "bomber", "指令": "order", "反制": "countermeasure"}
RARITY = {"铁卡": "Standard", "铜卡": "Limited", "银卡": "Special", "金卡": "Elite", "衍生物": "Special"}
ATTR = {"blitz": "闪击", "fury": "奋战", "smokescreen": "烟幕", "pincer": "钳击", "salvage": "收缴",
        "guard": "守护", "heavyArmor1": "重甲 1", "heavyArmor2": "重甲 2", "heavyArmor3": "重甲 3",
        "alpine": "山地", "mobilize": "动员", "covert": "隐蔽", "shock": "冲击", "bond": "协力",
        "ambush": "伏击", "intel1": "情报 1", "intel2": "情报 2", "intel3": "情报 3",
        "veteran": "老兵"}


def norm(s):
    s = str(s or "").lower()
    s = re.sub(r"\s+", "", s)
    s = s.replace("／", "/").replace("－", "-")
    s = re.sub(r"[，。！？：；、,.!?:;'’\"“”（）()\[\]【】]", "", s)
    return s


def ensure_off():
    os.makedirs(OFF, exist_ok=True)


def fetch_karsenal():
    req = urllib.request.Request(KARSENAL, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = json.loads(r.read().decode("utf-8"))
    cards = []
    for c in raw.get("cards", []):
        j = c.get("json") or {}
        cards.append({
            "id": c.get("id"),
            "cardId": c.get("cardId") or j.get("id"),
            "importId": c.get("importId") or j.get("import_id"),
            "zh": (j.get("title") or {}).get("zh-Hans") or "",
            "en": (j.get("title") or {}).get("en-EN") or "",
            "faction": j.get("faction") or "",
            "set": j.get("set") or "",
            "rarity": j.get("rarity") or "",
            "type": j.get("type") or "",
            "cost": j.get("kredits", 0),
            "act": j.get("operationCost"),
            "atk": j.get("attack"),
            "def": j.get("defense"),
            "text": (j.get("text") or {}).get("zh-Hans") or "",
            "attrs": j.get("attributes") or [],
            "image": j.get("image") or "",
            "reserved": bool(c.get("reserved")),
            "official_image_url": "https://www.kards.com/images/card/v54/zh-Hans/" + (j.get("image") or ""),
        })
    ensure_off()
    with open(SNAPSHOT, "w", encoding="utf-8") as f:
        json.dump({"version": 54, "source": KARSENAL, "fetched": "2026-11-25", "cards": cards}, f, ensure_ascii=False, indent=1)
    with open(CARDS_CSV, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(cards[0].keys()))
        w.writeheader()
        w.writerows(cards)
    print("snapshot", len(cards), "->", SNAPSHOT)
    return cards


def load_karsenal():
    with open(SNAPSHOT, encoding="utf-8") as f:
        return json.load(f)["cards"]


def load_index():
    with open(INDEX, encoding="utf-8") as f:
        return json.load(f)["cards"]


def official_keywords(c):
    out = []
    for a in c.get("attrs") or []:
        if a == "OnlySpawnable" or a.startswith("BecomesVeteran:") or a.startswith("VeteranOf:"):
            continue
        if a in ATTR:
            out.append(ATTR[a])
    return list(dict.fromkeys(out))


def score(db, k):
    s = 0
    if FACTION.get(db["country"]) == k["faction"]:
        s += 5
    if norm(db["name"]) == norm(k["zh"]):
        s += 10
    else:
        s += 4 * SequenceMatcher(None, norm(db["name"]), norm(k["zh"])).ratio()
    if int(db["cost"]) == int(k["cost"] or 0):
        s += 3
    if TYPE.get(db["type"]) == k["type"]:
        s += 3
    if RARITY.get(db["rarity"]) == k["rarity"]:
        s += 2
    if db.get("is_unit"):
        if db.get("act") == k.get("act"):
            s += 1
        if db.get("atk") == k.get("atk"):
            s += 2
        if db.get("def") == k.get("def"):
            s += 2
    return s


def map_cards():
    ks = load_karsenal()
    db = load_index()
    used = set()
    rows = []
    # 第一遍：同阵营 + 同名
    for d in db:
        f = FACTION.get(d["country"])
        cands = [k for k in ks if k["faction"] == f and norm(k["zh"]) == norm(d["name"]) and k["cardId"] not in used]
        if len(cands) > 1:
            cands.sort(key=lambda k: score(d, k), reverse=True)
        if cands:
            k = cands[0]
            used.add(k["cardId"])
            rows.append({"db": d, "k": k, "match": "exact", "score": score(d, k)})
    # 第二遍：同阵营 + 费用/类型/稀有度/攻防
    for d in db:
        if any(r["db"]["id"] == d["id"] for r in rows):
            continue
        f = FACTION.get(d["country"])
        cands = [k for k in ks if k["faction"] == f and k["cardId"] not in used
                 and int(k["cost"] or 0) == int(d["cost"])
                 and k["type"] == TYPE.get(d["type"]) and k["rarity"] == RARITY.get(d["rarity"])
                 and (not d.get("is_unit") or (k.get("atk") == d.get("atk") and k.get("def") == d.get("def")))]
        if cands:
            cands.sort(key=lambda k: score(d, k), reverse=True)
            k = cands[0]
            used.add(k["cardId"])
            rows.append({"db": d, "k": k, "match": "stats", "score": score(d, k)})
    # 第三遍：跨阵营同名（借调/同名版本），只在高分时接受
    for d in db:
        if any(r["db"]["id"] == d["id"] for r in rows):
            continue
        cands = [k for k in ks if k["cardId"] not in used and norm(k["zh"]) == norm(d["name"])]
        if cands:
            cands.sort(key=lambda k: score(d, k), reverse=True)
            k = cands[0]
            used.add(k["cardId"])
            rows.append({"db": d, "k": k, "match": "cross_faction", "score": score(d, k)})
    # 第四遍：剩余全部人工，不自动猜
    manual = []
    for d in db:
        if any(r["db"]["id"] == d["id"] for r in rows):
            continue
        cands = [k for k in ks if k["cardId"] not in used]
        cands.sort(key=lambda k: score(d, k), reverse=True)
        top = cands[:5]
        manual.append((d, top))
        rows.append({"db": d, "k": None, "match": "manual", "score": 0})
    ensure_off()
    payload = []
    for r in rows:
        d, k = r["db"], r["k"]
        payload.append({
            "db_id": d["id"], "db_path": d.get("rel"), "db_name": d["name"], "db_country": d["country"],
            "db_cost": d["cost"], "db_type": d["type"], "db_rarity": d["rarity"],
            "db_atk": d.get("atk"), "db_def": d.get("def"),
            "match": r["match"], "score": round(r["score"], 2),
            "cardId": k["cardId"] if k else "", "importId": k["importId"] if k else "",
            "official_zh": k["zh"] if k else "", "official_en": k["en"] if k else "",
            "official_faction": k["faction"] if k else "", "official_set": k["set"] if k else "",
            "official_rarity": k["rarity"] if k else "", "official_type": k["type"] if k else "",
            "official_cost": k["cost"] if k else "", "official_image": k["image"] if k else "",
            "official_url": k["official_image_url"] if k else "", "reserved": k["reserved"] if k else "",
        })
    with open(MAP_JSON, "w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=1)
    with open(MANUAL_CSV, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(["db_id", "db_name", "db_country", "db_cost", "db_type", "db_atk", "db_def",
                    "candidate1_cardId", "candidate1_zh", "candidate1_faction", "candidate1_cost", "candidate1_importId",
                    "candidate2_cardId", "candidate2_zh", "candidate2_faction", "candidate2_cost", "candidate2_importId",
                    "candidate3_cardId", "candidate3_zh", "candidate3_faction", "candidate3_cost", "candidate3_importId",
                    "decision", "chosen_cardId", "note"])
        for d, top in manual:
            row = [d["id"], d["name"], d["country"], d["cost"], d["type"], d.get("atk"), d.get("def")]
            for k in (top + [None, None, None])[:3]:
                row += [k["cardId"] if k else "", k["zh"] if k else "", k["faction"] if k else "", k["cost"] if k else "", k["importId"] if k else ""]
            row += ["", "", ""]
            w.writerow(row)
    print("mapped", len(rows), "exact", sum(1 for r in rows if r["match"] == "exact"),
          "stats", sum(1 for r in rows if r["match"] == "stats"),
          "cross", sum(1 for r in rows if r["match"] == "cross_faction"),
          "manual", sum(1 for r in rows if r["match"] == "manual"),
          "candidates", len(manual))


def parse_md(path):
    with open(path, encoding="utf-8") as f:
        t = f.read()
    parts = t.split("---", 2)
    fm = {}
    body = ""
    if len(parts) >= 3:
        for line in parts[1].splitlines():
            if ":" in line:
                k, v = line.split(":", 1)
                fm[k.strip()] = v.strip().strip('"')
        body = parts[2]
    body = re.sub(r"^# .*$", "", body, flags=re.M)
    body = body.split("## 卡牌评价", 1)[0]
    body = body.replace("**", "")
    lines = [x.strip() for x in body.splitlines() if x.strip() and x.strip() != "-"]
    kws = []
    m = re.search(r"^关键词:\s*\[(.*)\]\s*$", parts[1] if len(parts) >= 3 else "", re.M)
    if m:
        kws = [x.strip() for x in m.group(1).split(",") if x.strip()]
    kwline = [x for x in lines if norm(x) == norm(",".join(kws))] if kws else []
    rules = [x for x in lines if x not in kwline]
    return fm, rules, kws


def audit():
    ks = {k["cardId"]: k for k in load_karsenal()}
    with open(MAP_JSON, encoding="utf-8") as f:
        mp = json.load(f)
    # md by source file
    md_by_src = {}
    for root, dirs, files in os.walk(DB):
        dirs[:] = [d for d in dirs if d != ".obsidian"]
        for fn in files:
            if not fn.endswith(".md") or fn.endswith("索引.md") or fn in ("转录报告.md", "卡牌数据控制.md"):
                continue
            p = os.path.join(root, fn)
            fm, rules, kws = parse_md(p)
            if fm.get("来源文件"):
                md_by_src[fm["来源文件"]] = (p, fm, rules, kws)
    rows = []
    by_nation = {}
    for r in mp:
        k = ks.get(r["cardId"]) if r["cardId"] else None
        if not k:
            continue
        src = r["db_id"] + ".jpg"
        md = md_by_src.get(src)
        if not md:
            continue
        p, fm, rules, kws = md
        old_body = "".join(rules)
        new_body = k.get("text") or ""
        body_same = norm(old_body) == norm(new_body)
        old_kw = sorted(set(kws), key=lambda x: norm(x))
        new_kw = sorted(set(official_keywords(k)), key=lambda x: norm(x))
        kw_same = [norm(x) for x in old_kw] == [norm(x) for x in new_kw]
        status = "一致" if body_same and kw_same else ("正文差异" if not body_same and kw_same else ("关键词差异" if body_same and not kw_same else "正文+关键词差异"))
        rows.append({
            "db_id": r["db_id"], "db_name": r["db_name"], "db_country": r["db_country"],
            "official_zh": r["official_zh"], "official_faction": r["official_faction"],
            "cardId": r["cardId"], "importId": r["importId"], "status": status,
            "old_body": " / ".join(rules), "new_body": new_body,
            "old_kw": ",".join(old_kw), "new_kw": ",".join(new_kw),
            "old_path": os.path.relpath(p, DB),
        })
        by_nation.setdefault(r["db_country"], {"total": 0, "body": 0, "kw": 0, "same": 0})
        by_nation[r["db_country"]]["total"] += 1
        if not body_same:
            by_nation[r["db_country"]]["body"] += 1
        if not kw_same:
            by_nation[r["db_country"]]["kw"] += 1
        if body_same and kw_same:
            by_nation[r["db_country"]]["same"] += 1
    with open(AUDIT_CSV, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()) if rows else ["db_id"])
        w.writeheader()
        w.writerows(rows)
    total = len(rows)
    same = sum(1 for r in rows if r["status"] == "一致")
    body = sum(1 for r in rows if "正文" in r["status"])
    kw = sum(1 for r in rows if "关键词" in r["status"])
    lines = ["# 官方对账", "", "- 生成时间: 2026-11-25", "- 官方版本: v54 / zh-Hans", "- 已映射: %d 张" % total,
             "- 一致: %d 张 / 正文差异: %d 张 / 关键词差异: %d 张" % (same, body, kw), "",
             "## 按国家", "", "| 国家 | 已映射 | 一致 | 正文差异 | 关键词差异 |", "|---|---|---|---|---|"]
    for n in sorted(by_nation):
        v = by_nation[n]
        lines.append("| %s | %d | %d | %d | %d |" % (n, v["total"], v["same"], v["body"], v["kw"]))
    lines += ["", "## 差异样例", ""]
    for r in rows:
        if r["status"] != "一致":
            lines.append("- %s | %s | %s" % (r["db_country"], r["db_name"], r["status"]))
            if len(lines) > 80:
                lines.append("- …")
                break
    with open(REPORT, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print("audit", total, "same", same, "body", body, "kw", kw)
    for n in sorted(by_nation):
        print(n, by_nation[n])


def apply_manual():
    with open(MAP_JSON, encoding="utf-8") as f:
        mp = json.load(f)
    with open(MANUAL_CSV.replace("manual_map.csv", "manual_decisions.csv"), encoding="utf-8-sig", newline="") as f:
        decisions = list(csv.DictReader(f))
    ks = {k["cardId"]: k for k in load_karsenal()}
    by_id = {r["db_id"]: r for r in mp}
    for d in decisions:
        r = by_id.get(d["db_id"])
        if not r:
            print("MISSING db_id", d["db_id"])
            continue
        k = ks.get(d["chosen_cardId"])
        if not k:
            print("MISSING cardId", d["chosen_cardId"])
            continue
        r.update({
            "match": "manual_decided", "score": 100,
            "cardId": k["cardId"], "importId": k["importId"],
            "official_zh": k["zh"], "official_en": k["en"],
            "official_faction": k["faction"], "official_set": k["set"],
            "official_rarity": k["rarity"], "official_type": k["type"],
            "official_cost": k["cost"], "official_image": k["image"],
            "official_url": k["official_image_url"], "reserved": k["reserved"],
            "action": d["action"], "note": d.get("note", ""),
        })
    for r in mp:
        r.setdefault("action", "keep")
    with open(MAP_JSON, "w", encoding="utf-8") as f:
        json.dump(mp, f, ensure_ascii=False, indent=1)
    print("decisions", len(decisions), "merge", sum(1 for r in mp if r.get("action") == "merge"),
          "replace", sum(1 for r in mp if r.get("action") == "replace"))

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["snapshot", "map", "audit", "apply_manual"])
    a = ap.parse_args()
    if a.cmd == "snapshot":
        fetch_karsenal()
    elif a.cmd == "map":
        map_cards()
    elif a.cmd == "audit":
        audit()
    elif a.cmd == "apply_manual":
        apply_manual()


if __name__ == "__main__":
    main()