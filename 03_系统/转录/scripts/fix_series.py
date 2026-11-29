# -*- coding: utf-8 -*-
"""修正 系列：澳新军团 -> 澳新风暴；无 -> 衍生物；B-24D 按官方归为衍生物。"""
import json, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, IMAGES, OFFICIAL, TRANSCRIPTS

FIELDS = os.path.join(OFFICIAL, "card_fields.json")
OV = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups", "official_v54.json")
MAP = os.path.join(OFFICIAL, "official_map.json")

FIX = [
    # old image filename -> new image filename, fields override
    ("1k_澳新军团_德国_铜卡_指令_装甲楔形阵.jpg", "1k_澳新风暴_德国_铜卡_指令_装甲楔形阵.jpg", {}),
    ("3k_澳新军团_德国_银卡_步兵_单位_第 14 装甲掷弹兵团_闪击_3135.jpg", "3k_澳新风暴_德国_银卡_步兵_单位_第 14 装甲掷弹兵团_闪击_3135.jpg", {"aliases": []}),
    ("7k_无_美国_衍生物_轰炸机_单位_B-24D_闪击_重甲1_7365.jpg", "7k_衍生物_美国_银卡_轰炸机_单位_B-24D_闪击_重甲1_7365.jpg",
     {"category": "衍生物", "playable": False, "pool": "衍生", "variant": "无"}),
]


def find_img(old):
    for dp, ds, fs in os.walk(IMAGES):
        if old in fs:
            return os.path.join(dp, old)
    return None


def main():
    fields = json.load(open(FIELDS, encoding="utf-8"))
    ov = json.load(open(OV, encoding="utf-8"))
    recs = {r["id"]: r for r in ov["records"]}
    for old, new, patch in FIX:
        img = find_img(old)
        if not img:
            print("MISSING IMAGE", old)
            continue
        newp = os.path.join(os.path.dirname(img), new)
        shutil.move(img, newp)
        f = fields.pop(old, None)
        if f:
            f.update(patch)
            fields[new] = f
        if old[:-4] in recs:
            r = recs.pop(old[:-4]); r["id"] = new[:-4]; recs[new[:-4]] = r
        print("FIX", old, "->", new)
    json.dump(fields, open(FIELDS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"sheet": "official_v54", "records": list(recs.values())}, open(OV, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    # map db_id for consistency
    if os.path.exists(MAP):
        mp = json.load(open(MAP, encoding="utf-8"))
        for r in mp:
            for old, new, _ in FIX:
                if r.get("db_id", "").endswith(old[:-4]):
                    r["db_id"] = new[:-4]
        json.dump(mp, open(MAP, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("done")


if __name__ == "__main__":
    main()
