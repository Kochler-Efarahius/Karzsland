# -*- coding: utf-8 -*-
"""parse.py —— 扫描卡图目录，把文件名解析成结构化元数据 index.json。

用法:
    python parse.py [--src <卡图根目录>] [--out data/index.json]
"""
import argparse, json, os, re, sys
from paths import IMAGES, TRANSCRIPTS, OFFICIAL

DEFAULT_SRC = IMAGES
DEFAULT_OUT = os.path.join(TRANSCRIPTS, "data", "index.json")
# 卡图文件名是来源 ID（不改名），个别文件的稀有度段/费用段写错时在 card_fields.json 里
# 用 "rarity" / "cost" 覆盖；parse 与 ingest 都按它出数，保证 index/md/导出 一致。
FIELDS = os.path.join(OFFICIAL, "card_fields.json")
OVERRIDE_FIELDS = ("rarity", "cost")

UNIT_TYPES = ("步兵", "坦克", "火炮", "战斗机", "轰炸机")
CARD_TYPES = ("指令", "反制")


def country_of(dirname: str) -> str:
    """01德国卡 -> 01德国；01德国 -> 01德国（保留序号，去掉『卡』字）"""
    return re.sub(r"卡$", "", dirname)


def stats_from(tok: str):
    """数字串 -> (费用, 行动花费, 攻击, 防御)；非单位卡返回 None。"""
    if "-" in tok:
        parts = tok.split("-")
    elif re.fullmatch(r"\d{4}", tok):
        parts = list(tok)
    elif re.fullmatch(r"\d{3}", tok):
        # 极少见：防御 10 以上被压缩，按 4 位右对齐补前导缺失处理
        parts = [tok[0], tok[1], tok[2], "0"]
    else:
        return None
    if len(parts) != 4 or not all(p.isdigit() for p in parts):
        return None
    return tuple(int(p) for p in parts)


def parse_one(dirname: str, filename: str):
    stem = filename[:-4]
    t = stem.split("_")
    if len(t) < 6:
        raise ValueError("段数不足")
    m = re.fullmatch(r"(\d+)k", t[0])
    if not m:
        raise ValueError("费用段非法: " + t[0])
    cost = int(m.group(1))
    rec = {
        "id": stem,
        "file": filename,
        "dir": dirname,
        "country": country_of(dirname),
        "cost": cost,
        "series": t[1],
        "rarity": t[3],
        "type": t[4],
        "is_unit": False,
        "name": t[5],
        "keywords": [],
        "act": None, "atk": None, "def": None,
    }
    if len(t) >= 7 and t[5] == "单位":
        rec["is_unit"] = True
        rec["name"] = t[6]
        # 末尾的 _2 之类是同一张卡的重复文件（如 工兵第 329 营_烟幕_1404_2.jpg）
        dup_note = None
        if re.fullmatch(r"\d", t[-1]) and stats_from(t[-2]) is not None:
            dup_note = "重复文件：与 " + "_".join(t[:-1]) + " 为同一张卡"
            t = t[:-1]
        st = stats_from(t[-1])
        if st is None:
            raise ValueError("数字串非法: " + t[-1])
        rec["cost"], rec["act"], rec["atk"], rec["def"] = st
        kws = [k for k in t[7:-1] if k and k != "无"]
        rec["keywords"] = kws
        if dup_note:
            rec["note"] = dup_note
    else:
        rec["is_unit"] = False
    return rec


def apply_card_overrides(cards):
    """card_fields.json 写了 rarity / cost 的卡以它为准；返回 {字段: 覆盖数}。"""
    counts = {}
    if not os.path.exists(FIELDS):
        return counts
    with open(FIELDS, encoding="utf-8") as f:
        fields = json.load(f)
    for c in cards:
        fld = fields.get(c["file"]) or {}
        for key in OVERRIDE_FIELDS:
            if key in fld and fld[key] != c.get(key):
                c[key] = fld[key]
                counts[key] = counts.get(key, 0) + 1
    return counts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--src", default=DEFAULT_SRC)
    ap.add_argument("--out", default=DEFAULT_OUT)
    a = ap.parse_args()

    cards, errors, warnings = [], [], []
    # 结构：Kards丨卡牌库/{国家}/{费用}/{卡名}/{文件名}.jpg
    for root, dirs, files in os.walk(a.src):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("DIY", "总部")]
        for fn in sorted(files):
            if not fn.lower().endswith(".jpg") or fn.startswith("_"):
                continue
            full = os.path.join(root, fn)
            rel = os.path.relpath(full, a.src).replace("\\", "/")
            parts = rel.split("/")
            if len(parts) < 2:
                errors.append({"file": rel, "error": "不在国家目录下"})
                continue
            try:
                rec = parse_one(parts[0], fn)
            except Exception as e:  # noqa: BLE001
                errors.append({"file": rel, "error": str(e)})
                continue
            rec["dir"] = "/".join(parts[:-1])
            rec["rel"] = rel
            rec["path"] = os.path.join(a.src, *rec["dir"].split("/"))
            # 费用目录与文件名费用不一致时给出警告（仍以文件名为准）
            if len(parts) >= 4:
                folder = parts[1]
                want = "0费" if rec["cost"] == 0 else ("%d费" % rec["cost"] if rec["cost"] <= 10 else "11费以上")
                if folder != want:
                    warnings.append({"file": rel, "error": "费用目录 %s 与文件名费用不符（应为 %s）" % (folder, want)})
            cards.append(rec)

    overrides = apply_card_overrides(cards)
    os.makedirs(os.path.dirname(a.out), exist_ok=True)
    payload = {"src": a.src, "total": len(cards), "errors": errors, "warnings": warnings, "cards": cards}
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(payload, f, ensure_ascii=False, indent=1)

    by_country = {}
    for c in cards:
        by_country[c["country"]] = by_country.get(c["country"], 0) + 1
    print("total", len(cards), "errors", len(errors), "warnings", len(warnings), "overrides", overrides)
    for k in sorted(by_country):
        print(k, by_country[k])


if __name__ == "__main__":
    main()
