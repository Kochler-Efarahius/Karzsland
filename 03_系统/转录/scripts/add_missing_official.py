# -*- coding: utf-8 -*-
"""add_missing_official.py —— 补齐 karsenal 全量 131 张：3 官方 + 44 老兵 + 84 衍生物。"""
import csv, io, json, os, re, sys, urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
from PIL import Image, ImageDraw, ImageOps
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, IMAGES, OFFICIAL, TRANSCRIPTS

FULL = os.path.join(OFFICIAL, "karsenal_full_v54_2026-11-26.json")
FIELDS = os.path.join(OFFICIAL, "card_fields.json")
OVERRIDE = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups", "official_v54.json")
REL = os.path.join(OFFICIAL, "relations.json")
NEW_CSV = os.path.join(OFFICIAL, "missing_cards_added.csv")

FACTION = {
    "Germany": ("01德国", "德国"), "Britain": ("02英国", "英国"), "Japan": ("03日本", "日本"),
    "Soviet": ("04苏联", "苏联"), "USA": ("05美国", "美国"), "France": ("06法国", "法国"),
    "Italy": ("07意大利", "意大利"), "Poland": ("08波兰", "波兰"), "Finland": ("09芬兰", "芬兰"),
    "Anzac": ("10澳新", "澳新"), "Neutral": ("11中立", "中立"),
}
SERIES = {"Base": "基础", "Allegiance": "忠诚", "Breakthrough": "突破", "Legions": "军团",
          "WorldAtWar": "世纪大战", "CovertOps": "秘密行动", "NavalWarfare": "海战",
          "WinterWar": "冬季战争", "OceaniaStorm": "澳新风暴", "Homefront": "国土阵线",
          "TheatersOfWar": "战区", "BrothersInArms": "战友", "BloodAndIron": "血与铁"}
RARITY = {"Standard": "铁卡", "Limited": "铜卡", "Special": "银卡", "Elite": "金卡"}
TYPE = {"infantry": ("步兵", "步兵单位"), "tank": ("坦克", "坦克单位"), "artillery": ("火炮", "火炮单位"),
        "fighter": ("战斗机", "战斗机单位"), "bomber": ("轰炸机", "轰炸机单位"),
        "order": ("", "指令"), "countermeasure": ("", "反制")}
ATTR = {"blitz": "闪击", "fury": "奋战", "smokescreen": "烟幕", "pincer": "钳击", "salvage": "收缴",
        "guard": "守护", "heavyArmor1": "重甲 1", "heavyArmor2": "重甲 2", "heavyArmor3": "重甲 3",
        "alpine": "山地", "mobilize": "动员", "covert": "隐蔽", "shock": "冲击", "bond": "协力",
        "ambush": "伏击", "intel1": "情报 1", "intel2": "情报 2", "intel3": "情报 3",
        "veteran": "老兵"}


def cost_dir(cost):
    cost = int(cost)
    if cost == 0:
        return "0费"
    if 1 <= cost <= 10:
        return "%d费" % cost
    return "11费以上"


def keywords(c):
    out = []
    for a in c.get("attrs") or []:
        if a == "OnlySpawnable" or a.startswith("BecomesVeteran:") or a.startswith("VeteranOf:"):
            continue
        if a in ATTR:
            out.append(ATTR[a])
    return list(dict.fromkeys(out))


def split_rules(text):
    text = (text or "").replace("\r\n", "\n").strip()
    if not text:
        return []
    if "\n" in text:
        return [x.strip() for x in text.split("\n") if x.strip()]
    return [x.strip() for x in re.split(r"(?<=[。！？])", text) if x.strip()]


def build_filename(c, name, series, nation_cn):
    rarity = RARITY.get(c["rarity"], c["rarity"])
    corps, _ = TYPE.get(c["type"], ("", c["type"]))
    if c["type"] in ("order", "countermeasure"):
        kind = "指令" if c["type"] == "order" else "反制"
        return "%dk_%s_%s_%s_%s_%s.jpg" % (c["cost"], series, nation_cn, rarity, kind, name)
    kws = keywords(c)
    kw = "_".join(kws) if kws else "无"
    digits = "%d%d%d%d" % (c["cost"], c.get("act") or 0, c.get("atk") or 0, c.get("def") or 0)
    return "%dk_%s_%s_%s_%s_单位_%s_%s_%s.jpg" % (c["cost"], series, nation_cn, rarity, corps, name, kw, digits)


def download(c):
    url = "https://www.kards.com/images/card/v54/zh-Hans/" + c["image"]
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = r.read()
    im = Image.open(io.BytesIO(raw)).convert("RGB")
    return ImageOps.fit(im, (416, 585), method=Image.LANCZOS)


def placeholder(name):
    im = Image.new("RGB", (416, 585), (60, 60, 55))
    d = ImageDraw.Draw(im)
    d.text((20, 20), "KARDS", fill=(230, 220, 190))
    d.text((20, 60), name[:24], fill=(230, 220, 190))
    return im


def main():
    raw = json.load(open(FULL, encoding="utf-8"))["cards"]
    cards = []
    for c in raw:
        j = c.get("json") or {}
        cards.append({
            "id": c.get("cardId") or j.get("id"),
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
            "importId": c.get("importId") or j.get("import_id"),
            "canCreate": j.get("can_create") or [],
        })
    by_id = {c["id"]: c for c in cards}
    fields = json.load(open(FIELDS, encoding="utf-8"))
    # 现有字段补齐默认
    for f in fields.values():
        f.setdefault("category", "官方")
        f.setdefault("variant", "无")
        f.setdefault("playable", True)
        f.setdefault("baseCard", "")
        f.setdefault("language", "zh-Hans")
        f.setdefault("fromRelations", [])
        f.setdefault("toRelations", [])
        f.setdefault("relationSource", "")
        f.setdefault("cardName", f.get("officialName") or "")
    have = {f.get("officialId") for f in fields.values() if f.get("officialId")}
    missing = [c for c in cards if c["id"] not in have]
    print("missing", len(missing))

    # 现有卡名，用于避免同国同费同名
    used = set()
    for dp, ds, fs in os.walk(DATA):
        ds[:] = [d for d in ds if d != ".obsidian"]
        for f in fs:
            if f.endswith(".md") and not f.endswith("索引.md"):
                rel = os.path.relpath(os.path.join(dp, f), DATA).split(os.sep)
                if len(rel) >= 3:
                    used.add((rel[0], rel[1], f[:-3]))
    new_rows = []
    jobs = []
    for c in missing:
        nation, nation_cn = FACTION[c["faction"]]
        cat = "老兵" if c["set"] == "Special" else ("衍生物" if c["set"] == "OnlySpawnable" else "官方")
        variant = "老兵" if cat == "老兵" else "无"
        playable = cat != "衍生物"
        if cat == "老兵":
            base_id = ""
            for a in c["attrs"]:
                if a.startswith("VeteranOf:"):
                    base_id = a.split(":", 1)[1]
                    break
            base = by_id.get(base_id)
            series = SERIES.get(base["set"], "老兵") if base else "老兵"
            name = c["zh"] + "（老兵）"
        elif cat == "衍生物":
            series = "中立" if c["faction"] == "Neutral" else "衍生物"
            name = c["zh"] + "（衍生物）"
        else:
            series = SERIES.get(c["set"], c["set"])
            name = c["zh"]
        base_name = name
        k = 2
        while (nation, cost_dir(c["cost"]), name) in used:
            name = c["zh"] + "（%s-%s）" % (cat, c.get("importId") or c["id"])
            if k > 2:
                name = c["zh"] + "（%s-%s-%d）" % (cat, c.get("importId") or c["id"], k)
            k += 1
        used.add((nation, cost_dir(c["cost"]), name))
        fn = build_filename(c, name, series, nation_cn)
        folder = os.path.join(IMAGES, nation, cost_dir(c["cost"]), name)
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, fn)
        jobs.append((c, path, name))
        new_rows.append({"officialId": c["id"], "name": name, "nation": nation, "cost": c["cost"],
                         "category": cat, "file": fn, "path": os.path.relpath(path, DATA)})

    def work(item):
        c, path, name = item
        if os.path.exists(path) and os.path.getsize(path) > 10000:
            return c["id"], "exists"
        try:
            im = download(c)
        except Exception:
            im = placeholder(name)
        im.save(path, "JPEG", quality=92, optimize=True)
        return c["id"], "ok"

    with ThreadPoolExecutor(max_workers=6) as ex:
        for f in as_completed([ex.submit(work, j) for j in jobs]):
            print("IMG", f.result())

    ov = json.load(open(OVERRIDE, encoding="utf-8")) if os.path.exists(OVERRIDE) else {"sheet": "official_v54", "records": []}
    recs = {r["id"]: r for r in ov.get("records", [])}
    for c, path, name in jobs:
        fn = os.path.basename(path)
        cat = "老兵" if c["set"] == "Special" else ("衍生物" if c["set"] == "OnlySpawnable" else "官方")
        variant = "老兵" if cat == "老兵" else "无"
        playable = cat != "衍生物"
        base_id = ""
        if cat == "老兵":
            for a in c["attrs"]:
                if a.startswith("VeteranOf:"):
                    base_id = a.split(":", 1)[1]
                    break
        fields[fn] = {
            "officialId": c["id"], "officialName": c["zh"], "cardName": name,
            "importCode": str(c.get("importId") or ""),
            "pool": "衍生" if cat == "衍生物" else ("预备" if c["reserved"] else "活跃"),
            "english": c["en"], "version": "官方v54", "officialStatus": "新建",
            "category": cat, "variant": variant, "playable": playable, "baseCard": base_id,
            "language": "zh-Hans", "aliases": [], "fromRelations": [], "toRelations": [],
            "relationSource": "",
        }
        recs[fn[:-4]] = {"id": fn[:-4], "kw": ",".join(keywords(c)), "rules": split_rules(c["text"]),
                         "status": "ok", "note": "官方v54新增：" + cat}

    json.dump(fields, open(FIELDS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"sheet": "official_v54", "records": list(recs.values())}, open(OVERRIDE, "w", encoding="utf-8"), ensure_ascii=False, indent=1)

    # 关系图
    display = {f["officialId"]: f.get("cardName") or f.get("officialName") for f in fields.values() if f.get("officialId")}
    edges = set()
    for c in cards:
        for t in c.get("canCreate") or []:
            target = by_id.get(t)
            typ = "衍生物" if target and target["set"] == "OnlySpawnable" else "衍生"
            edges.add((c["id"], t, typ))
        for a in c["attrs"]:
            if a.startswith("BecomesVeteran:"):
                edges.add((c["id"], a.split(":", 1)[1], "老兵"))
            if a.startswith("VeteranOf:"):
                edges.add((a.split(":", 1)[1], c["id"], "老兵"))
    # 惩戒池：karsenal 没给 canCreate，人工补“开发”关系
    ret = [c["id"] for c in cards if c["id"].startswith("retribution")]
    for target in ret:
        for parent in ("outrage", "yank"):
            if parent in by_id:
                edges.add((parent, target, "衍生物"))
    for target in ret:
        if target != "retribution_g":
            edges.add(("retribution_g", target, "衍生物"))
    from_map = defaultdict(list)
    to_map = defaultdict(list)
    edge_rows = []
    for s, t, typ in sorted(edges):
        sn = display.get(s, s)
        tn = display.get(t, t)
        from_map[t].append("%s|%s|%s" % (sn, s, typ))
        to_map[s].append("%s|%s|%s" % (tn, t, typ))
        edge_rows.append({"source": s, "target": t, "type": typ, "sourceName": sn, "targetName": tn})
    for f in fields.values():
        oid = f.get("officialId")
        if not oid:
            continue
        f["fromRelations"] = sorted(set(from_map.get(oid, [])))
        f["toRelations"] = sorted(set(to_map.get(oid, [])))
        f["relationSource"] = "karsenal canCreate/VeteranOf + 人工" if (from_map.get(oid) or to_map.get(oid)) else ""
    json.dump(fields, open(FIELDS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"edges": edge_rows}, open(REL, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    if new_rows:
        with open(NEW_CSV, "w", encoding="utf-8-sig", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(new_rows[0].keys()))
            w.writeheader()
            w.writerows(new_rows)
    print("new", len(new_rows), "fields", len(fields), "edges", len(edge_rows))


if __name__ == "__main__":
    main()