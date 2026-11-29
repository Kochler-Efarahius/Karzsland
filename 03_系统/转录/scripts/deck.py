# -*- coding: utf-8 -*-
"""deck.py —— 卡组校验/统计。"""
import argparse, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kards_code as kc

LIMIT = {"铁卡": 4, "铜卡": 3, "银卡": 2, "金卡": 1}


def validate(deck, cards=None):
    cards = cards or kc.load_cards()
    hqs = kc.load_hqs()
    by_id = {c["id"]: c for c in cards}
    main = deck.get("mainNation"); ally = deck.get("allyNation")
    counts = {k: int(v) for k, v in (deck.get("counts") or {}).items()}
    errors, warnings = [], []
    if not main:
        errors.append("缺少主国")
    if not ally:
        errors.append("缺少盟国")
    if main and ally and main == ally:
        errors.append("主国与盟国相同")
    hq = deck.get("hq")
    if not hq and main:
        hq = next((h for h in hqs if h["nation"] == main and h.get("is_default")), None)
        if not hq:
            hq = next((h for h in hqs if h["nation"] == main), None)
    if hq and main and hq.get("nation") != main:
        errors.append("HQ 不属于主国: %s" % hq.get("name"))
    if not hq:
        warnings.append("未指定 HQ，且主国没有默认 HQ")
    total = sum(counts.values())
    if total != 39:
        errors.append("主卡应为 39 张（+1 HQ=40），实际 %d" % total)
    ally_count = 0
    for cid, n in counts.items():
        c = by_id.get(cid)
        if not c:
            errors.append("未知卡: " + cid); continue
        if not c.get("playable"):
            errors.append("不可构筑: %s" % c["name"]); continue
        if n <= 0:
            errors.append("张数非法: %s" % c["name"]); continue
        if c["nation"] not in (main, ally, "11中立"):
            errors.append("不属于主国/盟国/中立: %s (%s)" % (c["name"], c["nation"]))
        if c["nation"] == ally:
            ally_count += n
            if c.get("rarity") == "金卡":
                errors.append("盟国金卡: %s" % c["name"])
        lim = LIMIT.get(c.get("rarity"), 4)
        if n > lim:
            errors.append("同名超限: %s %d/%d" % (c["name"], n, lim))
    if ally_count > 12:
        errors.append("盟国卡超过 12 张: %d" % ally_count)
    # 统计
    curve = {}
    types = {}
    rarities = {}
    for cid, n in counts.items():
        c = by_id.get(cid)
        if not c: continue
        curve[str(c["cost"])] = curve.get(str(c["cost"]), 0) + n
        types[c["type"]] = types.get(c["type"], 0) + n
        rarities[c["rarity"]] = rarities.get(c["rarity"], 0) + n
    return {"mainNation": main, "allyNation": ally, "hq": hq, "total": total,
            "allyCount": ally_count, "curve": curve, "types": types, "rarities": rarities,
            "errors": errors, "warnings": warnings}


def report(deck, cards=None):
    cards = cards or kc.load_cards()
    r = validate(deck, cards)
    by_id = {c["id"]: c for c in cards}
    code, code_err = kc.build_code(deck, cards)
    lines = ["# 卡组校验", "",
             "- 主国：%s" % (r["mainNation"] or ""),
             "- 盟国：%s" % (r["allyNation"] or ""),
             "- HQ：%s" % (r["hq"]["name"] if r["hq"] else "未指定"),
             "- 主卡：%d / 39；盟国：%d / 12" % (r["total"], r["allyCount"]),
             "- 代码：%s" % (code or "无法生成"),
             "- 错误：%d；警告：%d" % (len(r["errors"]), len(r["warnings"])), ""]
    lines += ["## 错误", ""] + (["- " + e for e in r["errors"]] or ["- 无"]) + [""]
    lines += ["## 警告", ""] + (["- " + e for e in r["warnings"]] or ["- 无"]) + [""]
    lines += ["## 曲线", ""] + ["- %sK：%d" % (k, r["curve"][k]) for k in sorted(r["curve"], key=lambda x: int(x))]
    return "\n".join(lines) + "\n", r


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--file", default="")
    ap.add_argument("--json", default="")
    ap.add_argument("--out", default="")
    a = ap.parse_args()
    cards = kc.load_cards()
    if a.file:
        deck = kc.parse_text(open(a.file, encoding="utf-8").read(), cards)
    elif a.json:
        deck = json.load(open(a.json, encoding="utf-8"))
        deck["cards"] = cards
    else:
        ap.error("需要 --file 或 --json")
    text, r = report(deck, cards)
    if a.out:
        open(a.out, "w", encoding="utf-8").write(text)
    print(text)
    return 1 if r["errors"] else 0


if __name__ == "__main__":
    sys.exit(main())
