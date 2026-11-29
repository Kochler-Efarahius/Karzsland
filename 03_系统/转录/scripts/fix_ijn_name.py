# -*- coding: utf-8 -*-
"""把 UN 御蔵号 纠正为 IJN 御藏号（不保留别名）。"""
import json, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import DATA, IMAGES, OFFICIAL, TRANSCRIPTS

DB = DATA
LIB = IMAGES
FIELDS = os.path.join(OFFICIAL, "card_fields.json")
OV = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups", "official_v54.json")
OLD = "UN 御蔵号"
NEW = "IJN 御藏号"


def main():
    # DB md
    md_dir = os.path.join(DB, "03日本", "1费")
    old_md = os.path.join(md_dir, OLD + ".md")
    new_md = os.path.join(md_dir, NEW + ".md")
    if os.path.exists(old_md):
        shutil.move(old_md, new_md)
        print("md", old_md, "->", new_md)
    # image
    img_dir = os.path.join(LIB, "03日本", "1费", OLD)
    new_img_dir = os.path.join(LIB, "03日本", "1费", NEW)
    old_img = os.path.join(img_dir, "1k_海战_日本_铁卡_指令_UN 御蔵号.jpg")
    new_img = os.path.join(new_img_dir, "1k_海战_日本_铁卡_指令_IJN 御藏号.jpg")
    if os.path.exists(old_img):
        os.makedirs(new_img_dir, exist_ok=True)
        shutil.move(old_img, new_img)
        try: os.rmdir(img_dir)
        except OSError: pass
        print("img", old_img, "->", new_img)
    # fields key + no aliases
    fields = json.load(open(FIELDS, encoding="utf-8"))
    old_key = os.path.basename(old_img)
    new_key = os.path.basename(new_img)
    if old_key in fields:
        f = fields.pop(old_key)
        f["aliases"] = []
        f["officialName"] = NEW
        f["officialStatus"] = "已替换"
        fields[new_key] = f
        print("field", old_key, "->", new_key)
    json.dump(fields, open(FIELDS, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    # transcript id
    ov = json.load(open(OV, encoding="utf-8"))
    old_id = old_key[:-4]
    new_id = new_key[:-4]
    n = 0
    for r in ov["records"]:
        if r.get("id") == old_id:
            r["id"] = new_id
            n += 1
    json.dump(ov, open(OV, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("transcripts", n)


if __name__ == "__main__":
    main()
