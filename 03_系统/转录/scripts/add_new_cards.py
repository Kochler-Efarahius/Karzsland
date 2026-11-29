# -*- coding: utf-8 -*-
"""add_new_cards.py —— 下载并加入 33 张缺失卡（官方 v54 卡图 + 官方文本）。"""
import csv, io, json, os, re, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor, as_completed
from PIL import Image, ImageOps

from paths import ROOT, IMAGES, OFFICIAL, TRANSCRIPTS

LIB = IMAGES
OFF = OFFICIAL
SNAP = os.path.join(OFF, "karsenal_v54_2026-11-25.json")
FIELDS = os.path.join(OFF, "card_fields.json")
OVERRIDE = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups", "official_v54.json")
NEW_CSV = os.path.join(OFF, "new_cards.csv")

FACTION = {"Germany": ("01德国", "德国"), "Britain": ("02英国", "英国"), "Japan": ("03日本", "日本"),
           "Soviet": ("04苏联", "苏联"), "USA": ("05美国", "美国"), "Italy": ("07意大利", "意大利")}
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
NAMES = ["低空扫射", "潜在危险", "秘密特工", "M10 狼獾", "先锋", "女武神的骑行", "安森", "意大利皇家海军",
         "潜在力量", "第 2 伞兵营 C 连", "统治天空", "闪电征服", "Bf 109 G", "Fi 156 鹳式", "M24 霞飞",
         "关键防御", "女子辅助军", "第 1 空降旅", "俄罗斯母亲", "哈德逊 Mk III", "帝国进击", "第 5 医疗营",
         "钢铁条约", "P-61 黑寡妇", "突发交战", "第 158 蝮蛇步兵团", "A6M2 零战二一型", "F4U-1D 海盗",
         "义重如山", "假装撤退", "合作关系", "恪尽职守", "战略规划"]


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


def filename(c):
    country, nation = FACTION[c["faction"]]
    series = SERIES.get(c["set"], c["set"])
    rarity = RARITY.get(c["rarity"], c["rarity"])
    corps, _label = TYPE.get(c["type"], ("", c["type"]))
    name = c["zh"]
    if c["type"] in ("order", "countermeasure"):
        kind = "指令" if c["type"] == "order" else "反制"
        return "%dk_%s_%s_%s_%s_%s.jpg" % (c["cost"], series, nation, rarity, kind, name)
    kws = keywords(c)
    kw = "_".join(kws) if kws else "无"
    digits = "%d%d%d%d" % (c["cost"], c.get("act") or 0, c.get("atk") or 0, c.get("def") or 0)
    return "%dk_%s_%s_%s_%s_单位_%s_%s_%s.jpg" % (c["cost"], series, nation, rarity, corps, name, kw, digits)


def download(c):
    url = c["official_image_url"]
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        raw = r.read()
    im = Image.open(io.BytesIO(raw)).convert("RGB")
    im = ImageOps.fit(im, (416, 585), method=Image.LANCZOS)
    return im


def main():
    snap = json.load(open(SNAP, encoding="utf-8"))["cards"]
    by_name = {c["zh"]: c for c in snap}
    fields = json.load(open(FIELDS, encoding="utf-8")) if os.path.exists(FIELDS) else {}
    ov = json.load(open(OVERRIDE, encoding="utf-8")) if os.path.exists(OVERRIDE) else {"sheet": "official_v54", "records": []}
    records = {r["id"]: r for r in ov.get("records", [])}
    rows = []
    jobs = []
    for n in NAMES:
        c = by_name.get(n)
        if not c:
            print("NOT FOUND", n)
            continue
        country, _ = FACTION[c["faction"]]
        cdir = cost_dir(c["cost"])
        fn = filename(c)
        folder = os.path.join(LIB, country, cdir, c["zh"])
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, fn)
        jobs.append((c, path))
        rows.append({"name": c["zh"], "cardId": c["cardId"], "importId": c["importId"], "faction": c["faction"],
                     "country": country, "cost": c["cost"], "type": c["type"], "rarity": c["rarity"],
                     "set": c["set"], "file": fn, "path": os.path.relpath(path, ROOT), "reserved": c["reserved"]})
    def work(item):
        c, path = item
        if os.path.exists(path) and os.path.getsize(path) > 10000:
            return c["zh"], "exists"
        im = download(c)
        im.save(path, "JPEG", quality=92, optimize=True)
        return c["zh"], "ok"
    with ThreadPoolExecutor(max_workers=6) as ex:
        futs = [ex.submit(work, j) for j in jobs]
        for f in as_completed(futs):
            try:
                print("IMG", f.result())
            except Exception as e:
                print("IMG ERR", repr(e))
    for r in rows:
        c = by_name[r["name"]]
        fields[r["file"]] = {"officialId": c["cardId"], "officialName": c["zh"], "importCode": str(c["importId"]),
                             "pool": "预备" if c["reserved"] else "活跃", "english": c["en"],
                             "version": "官方v54", "officialStatus": "新建", "aliases": []}
        records[r["file"][:-4]] = {"id": r["file"][:-4], "kw": ",".join(keywords(c)),
                                   "rules": split_rules(c["text"]), "status": "ok", "note": "官方v54新增"}
    json.dump(fields, open(FIELDS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"sheet": "official_v54", "records": list(records.values())}, open(OVERRIDE, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    with open(NEW_CSV, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(rows)
    print("new", len(rows), "fields", len(fields), "records", len(records))


if __name__ == "__main__":
    main()
