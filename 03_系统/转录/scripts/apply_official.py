# -*- coding: utf-8 -*-
"""apply_official.py —— 应用官方身份决定：合并重复、重命名旧卡、生成字段/正文覆盖。

输入:
    data/official/official_map.json
    data/official/manual_decisions.csv
    data/official/官方核对清单.csv
输出:
    data/official/card_fields.json      按最终来源文件名索引的官方字段
    data/transcripts/zz_fixups/official_v54.json  正文/关键词覆盖
    归档/合并卡/...                     被合并的旧卡
    data/official/merge_report.csv
"""
import csv, json, os, re, shutil, sys

from paths import DATA, IMAGES, OFFICIAL, TRANSCRIPTS, ARCHIVE

DB = DATA
LIB = IMAGES
OFF = OFFICIAL
TRANS = os.path.join(TRANSCRIPTS, "data", "transcripts", "zz_fixups")
ARCH = os.path.join(ARCHIVE, "合并卡")
MAP = os.path.join(OFF, "official_map.json")
AUDIT = os.path.join(OFF, "官方核对清单.csv")
FIELDS = os.path.join(OFF, "card_fields.json")
OVERRIDE = os.path.join(TRANS, "official_v54.json")
MERGE_REPORT = os.path.join(OFF, "merge_report.csv")

FACTION_CN = {"Germany": "01德国", "Britain": "02英国", "Japan": "03日本", "Soviet": "04苏联",
              "USA": "05美国", "France": "06法国", "Italy": "07意大利", "Poland": "08波兰",
              "Finland": "09芬兰", "Anzac": "10澳新"}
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


def official_keywords(k):
    out = []
    for a in k.get("attrs") or []:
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
    parts = re.split(r"(?<=[。！？])", text)
    return [x.strip() for x in parts if x.strip()]


def scan_md():
    out = {}
    for root, dirs, files in os.walk(DB):
        dirs[:] = [d for d in dirs if d != ".obsidian"]
        for fn in files:
            if not fn.endswith(".md") or fn.endswith("索引.md") or fn in ("转录报告.md", "卡牌数据控制.md"):
                continue
            p = os.path.join(root, fn)
            with open(p, encoding="utf-8") as f:
                t = f.read()
            m = re.search(r"^来源文件: (.+)$", t, re.M)
            if m:
                out[m.group(1).strip().strip('"')] = p
    return out


def go():
    with open(MAP, encoding="utf-8") as f:
        mp = json.load(f)
    with open(AUDIT, encoding="utf-8-sig", newline="") as f:
        audit = {r["db_id"]: r for r in csv.DictReader(f)}
    md_by_src = scan_md()
    fields = {}
    overrides = {}
    merges = []
    os.makedirs(ARCH, exist_ok=True)
    os.makedirs(TRANS, exist_ok=True)

    for r in mp:
        src = r["db_id"] + ".jpg"
        md = md_by_src.get(src)
        if not md:
            print("MISSING md for", src)
            continue
        action = r.get("action", "keep")
        old_name = r["db_name"]
        new_name = r.get("official_zh") or old_name
        country = r["db_country"]
        cdir = cost_dir(r["db_cost"])
        image_dir = os.path.join(LIB, country, cdir, old_name)
        image_path = None
        for fn in os.listdir(image_dir) if os.path.isdir(image_dir) else []:
            if fn == os.path.basename(src):
                image_path = os.path.join(image_dir, fn)
                break
        if action == "merge":
            # 归档旧 md 与旧图，不生成新卡
            dest = os.path.join(ARCH, country, cdir, old_name)
            os.makedirs(dest, exist_ok=True)
            if os.path.exists(md):
                shutil.move(md, os.path.join(dest, os.path.basename(md)))
            if image_path and os.path.exists(image_path):
                shutil.move(image_path, os.path.join(dest, os.path.basename(image_path)))
            try:
                os.rmdir(image_dir)
            except OSError:
                pass
            merges.append({"db_id": r["db_id"], "db_name": old_name, "country": country,
                           "target_cardId": r["cardId"], "target_zh": r["official_zh"], "note": r.get("note", "")})
            print("MERGED", country, old_name, "->", r["official_zh"], r["cardId"])
            continue

        # 重命名（官方名与旧名不同）
        final_file = os.path.basename(src)
        final_name = old_name
        if action == "replace" and new_name and new_name != old_name:
            final_name = new_name
            final_file = os.path.basename(src).replace(old_name, new_name, 1)
            new_dir = os.path.join(LIB, country, cdir, new_name)
            new_md = os.path.join(DB, country, cdir, new_name + ".md")
            if os.path.abspath(new_dir) != os.path.abspath(image_dir):
                if os.path.exists(new_dir):
                    raise RuntimeError("目标卡名目录已存在: " + new_dir)
                os.makedirs(new_dir, exist_ok=True)
                if image_path and os.path.exists(image_path):
                    shutil.move(image_path, os.path.join(new_dir, final_file))
                try:
                    os.rmdir(image_dir)
                except OSError:
                    pass
            else:
                if image_path and os.path.basename(image_path) != final_file:
                    os.rename(image_path, os.path.join(image_dir, final_file))
            if os.path.abspath(new_md) != os.path.abspath(md):
                if os.path.exists(new_md):
                    raise RuntimeError("目标 md 已存在: " + new_md)
                shutil.move(md, new_md)
            print("RENAMED", old_name, "->", new_name)

        # 官方字段
        fields[final_file] = {
            "officialId": r.get("cardId", ""),
            "officialName": r.get("official_zh", ""),
            "importCode": str(r.get("importId", "")),
            "pool": "预备" if r.get("reserved") else "活跃",
            "english": r.get("official_en", ""),
            "version": "官方v54",
            "officialStatus": "已替换" if action == "replace" else "保留",
            "aliases": [old_name] if final_name != old_name else [],
        }
        # 正文/关键词覆盖
        a = audit.get(r["db_id"])
        if a and a["status"] != "一致":
            overrides[final_file[:-4]] = {
                "id": final_file[:-4],
                "kw": ",".join(official_keywords(r)),
                "rules": split_rules(r.get("text", "")),
                "status": "ok",
                "note": "官方v54核对：" + a["status"],
            }

    with open(FIELDS, "w", encoding="utf-8") as f:
        json.dump(fields, f, ensure_ascii=False, indent=1)
    with open(OVERRIDE, "w", encoding="utf-8") as f:
        json.dump({"sheet": "official_v54", "records": list(overrides.values())}, f, ensure_ascii=False, indent=1)
    with open(MERGE_REPORT, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["db_id", "db_name", "country", "target_cardId", "target_zh", "note"])
        w.writeheader()
        w.writerows(merges)
    print("fields", len(fields), "overrides", len(overrides), "merges", len(merges))


if __name__ == "__main__":
    go()
