# -*- coding: utf-8 -*-
"""修复 official_v54 覆盖记录：从官方快照回填 text/attributes，避免空正文。"""
import json, os, re

from paths import OFFICIAL, TRANSCRIPTS

OFF = OFFICIAL
FIELDS = os.path.join(OFF, "card_fields.json")
SNAP = os.path.join(OFF, "karsenal_v54_2026-11-25.json")
OV = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups", "official_v54.json")
ATTR = {"blitz": "闪击", "fury": "奋战", "smokescreen": "烟幕", "pincer": "钳击", "salvage": "收缴",
        "guard": "守护", "heavyArmor1": "重甲 1", "heavyArmor2": "重甲 2", "heavyArmor3": "重甲 3",
        "alpine": "山地", "mobilize": "动员", "covert": "隐蔽", "shock": "冲击", "bond": "协力",
        "ambush": "伏击", "intel1": "情报 1", "intel2": "情报 2", "intel3": "情报 3",
        "veteran": "老兵"}


def kws(c):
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


def main():
    fields = json.load(open(FIELDS, encoding="utf-8"))
    snap = {c["cardId"]: c for c in json.load(open(SNAP, encoding="utf-8"))["cards"]}
    ov = json.load(open(OV, encoding="utf-8"))
    fixed = 0
    for r in ov["records"]:
        f = fields.get(r["id"] + ".jpg")
        if not f:
            continue
        c = snap.get(f["officialId"])
        if not c:
            continue
        r["kw"] = ",".join(kws(c))
        r["rules"] = split_rules(c["text"])
        fixed += 1
    json.dump(ov, open(OV, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("fixed", fixed, "records", len(ov["records"]))


if __name__ == "__main__":
    main()
