# -*- coding: utf-8 -*-
"""kards_code.py —— KARDS 卡组代码/文本卡表解析与生成。"""
import argparse, json, os, re, sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = os.path.dirname(os.path.dirname(HERE))
EXPORT = os.path.join(ROOT, "04_导出")
DATA = os.path.join(ROOT, "03_系统", "数据")

NATION_BY_CODE = {"1": "01德国", "2": "02英国", "3": "03日本", "4": "04苏联", "5": "05美国",
                  "6": "06法国", "7": "07意大利", "8": "08波兰", "9": "09芬兰", "a": "10澳新"}
CODE_BY_NATION = {v: k for k, v in NATION_BY_CODE.items()}
NATION_EN = {"Germany": "01德国", "Britain": "02英国", "Soviet": "04苏联", "USA": "05美国",
             "Japan": "03日本", "France": "06法国", "Italy": "07意大利", "Poland": "08波兰",
             "Finland": "09芬兰", "Anzac": "10澳新", "Neutral": "11中立"}
EN_BY_NATION = {v: k for k, v in NATION_EN.items()}


def load_cards():
    path = os.path.join(EXPORT, "cards.jsonl")
    out = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                out.append(json.loads(line))
    return out


def load_hqs():
    import hq
    return hq.all_hqs()


def norm(s):
    return re.sub(r"\s+", "", str(s or "")).lower()


def resolve(name, cost=None, nation=None, cards=None):
    cards = cards or load_cards()
    name = name.strip()
    cands = [c for c in cards if c["name"] == name or c.get("officialName") == name]
    if not cands:
        nc = norm(name)
        cands = [c for c in cards if norm(c["name"]) == nc or norm(c.get("officialName")) == nc]
    if nation:
        cands = [c for c in cands if c["nation"] == nation]
    if cost is not None:
        cands = [c for c in cands if int(c["cost"]) == int(cost)]
    if len(cands) == 1:
        return cands[0], []
    return None, cands


def parse_code(code, cards=None):
    cards = cards or load_cards()
    m = re.search(r"%%([0-9a-z])([0-9a-z])\|([^\s]+)", code.strip(), re.I)
    if not m:
        return None, ["未找到 %% 卡组代码"]
    main = NATION_BY_CODE.get(m.group(1).lower())
    ally = NATION_BY_CODE.get(m.group(2).lower())
    regions = m.group(3).split(";")
    errors = []
    by_code = {}
    for c in cards:
        if c.get("importCode"):
            by_code.setdefault(c["importCode"], []).append(c)
    counts = {}
    for i, region in enumerate(regions[:4]):
        region = region.strip()
        if not region:
            continue
        if len(region) % 2 != 0:
            errors.append("区域 %d 长度不是偶数: %s" % (i + 1, region))
        for j in range(0, len(region) - 1, 2):
            code2 = region[j:j+2]
            cands = by_code.get(code2, [])
            if not cands:
                errors.append("未知导入码: " + code2)
                continue
            playable = [c for c in cands if c.get("playable")]
            c = playable[0] if playable else None
            if not c:
                errors.append("不可构筑或未知导入码: " + code2)
                continue
            counts[c["id"]] = counts.get(c["id"], 0) + (i + 1 if i < 3 else 4)
    return {"mainNation": main, "allyNation": ally, "counts": counts,
            "code": "%%" + m.group(1) + m.group(2) + "|" + m.group(3), "errors": errors,
            "cards": cards}, errors


def parse_text(text, cards=None):
    cards = cards or load_cards()
    hqs = load_hqs()
    main = ally = hq = None
    section = None
    entries = []
    code_line = None
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        m = re.match(r"Major power:\s*(.+)", line, re.I)
        if m:
            main = NATION_EN.get(m.group(1).strip(), main); continue
        m = re.match(r"Ally:\s*(.+)", line, re.I)
        if m:
            ally = NATION_EN.get(m.group(1).strip(), ally); continue
        m = re.match(r"HQ:\s*(.+)", line, re.I)
        if m:
            hq = m.group(1).strip(); continue
        if line.startswith("%%"):
            code_line = line; continue
        if line.endswith(":"):
            section = NATION_EN.get(line[:-1].strip(), section); continue
        m = re.match(r"(\d+)\s*[x×]\s*\(\s*(\d+)\s*K\s*\)\s*(.+)", line, re.I)
        if m:
            n = int(m.group(1)); cost = int(m.group(2)); name = m.group(3).strip()
            c, cands = resolve(name, cost, section, cards)
            entries.append({"count": n, "cost": cost, "name": name, "nation": section,
                            "card": c, "candidates": cands})
    errors = []
    if code_line:
        code_data, code_err = parse_code(code_line, cards)
        if code_data:
            main = code_data["mainNation"] or main
            ally = code_data["allyNation"] or ally
            errors += code_err
            # 代码优先：用代码的卡牌计数；文本用于 HQ/展示
            counts = dict(code_data["counts"])
        else:
            errors += code_err
            counts = {}
            for e in entries:
                if not e["card"]:
                    errors.append("无法匹配: %s (%dK)" % (e["name"], e["cost"])); continue
                counts[e["card"]["id"]] = counts.get(e["card"]["id"], 0) + e["count"]
    else:
        counts = {}
        for e in entries:
            if not e["card"]:
                errors.append("无法匹配: %s (%dK)" % (e["name"], e["cost"])); continue
            counts[e["card"]["id"]] = counts.get(e["card"]["id"], 0) + e["count"]
    hq_obj = None
    if hq:
        hq_obj = next((x for x in hqs if x["name"] == hq), None)
        if not hq_obj:
            errors.append("未知 HQ: " + hq)
    return {"mainNation": main, "allyNation": ally, "hq": hq_obj, "hqName": hq,
            "counts": counts, "errors": errors, "code": code_line, "cards": cards,
            "textEntries": entries}


def build_code(deck, cards=None):
    cards = cards or load_cards()
    by_id = {c["id"]: c for c in cards}
    main = deck.get("mainNation"); ally = deck.get("allyNation")
    mc = CODE_BY_NATION.get(main); ac = CODE_BY_NATION.get(ally)
    if not mc or not ac:
        return None, ["主国/盟国代码无效"]
    counts = deck.get("counts") or {}
    regions = ["", "", "", ""]
    for cid, n in counts.items():
        c = by_id.get(cid)
        if not c:
            return None, ["未知卡: " + cid]
        if not c.get("playable"):
            return None, ["不可构筑: " + c["name"]]
        code = c.get("importCode") or ""
        if len(code) != 2:
            return None, ["导入码无效: %s (%s)" % (c["name"], code)]
        n = int(n)
        q, r = divmod(n, 4)
        if r:
            regions[r - 1] += code
        regions[3] += code * q
    return "%%" + mc + ac + "|" + ";".join(regions), []


def format_text(deck, include_hq=True, include_code=True, include_cards=True):
    cards = deck.get("cards") or load_cards()
    by_id = {c["id"]: c for c in cards}
    counts = deck.get("counts") or {}
    main = deck.get("mainNation"); ally = deck.get("allyNation")
    lines = ["Major power: " + EN_BY_NATION.get(main, main or ""),
             "Ally: " + EN_BY_NATION.get(ally, ally or "")]
    if include_hq and deck.get("hq"):
        lines.append("HQ: " + deck["hq"]["name"])
    lines.append("")
    for nation in (main, ally):
        if not nation:
            continue
        lines.append(EN_BY_NATION.get(nation, nation) + ":")
        for cid, n in counts.items():
            c = by_id.get(cid)
            if c and c["nation"] == nation:
                lines.append("%dx (%dK) %s" % (n, c["cost"], c["name"]))
        lines.append("")
    if include_code:
        code, err = build_code(deck, cards)
        if code:
            lines.append(code)
    return "\n".join(lines).rstrip() + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["parse", "build", "text"])
    ap.add_argument("--file", default="")
    ap.add_argument("--text", default="")
    ap.add_argument("--json", default="")
    ap.add_argument("--out", default="")
    a = ap.parse_args()
    cards = load_cards()
    raw = a.text
    if a.file:
        raw = open(a.file, encoding="utf-8").read()
    if a.cmd == "parse":
        deck = parse_text(raw, cards)
        print(json.dumps({k: v for k, v in deck.items() if k not in ("cards", "textEntries")}, ensure_ascii=False, indent=1, default=str))
        return 1 if deck["errors"] else 0
    if a.cmd == "build":
        deck = json.loads(raw) if raw else {"counts": {}}
        deck["cards"] = cards
        code, err = build_code(deck, cards)
        print(code or json.dumps(err, ensure_ascii=False))
        return 1 if err else 0
    if a.cmd == "text":
        deck = parse_text(raw, cards)
        deck["cards"] = cards
        print(format_text(deck, include_hq=True, include_code=True, include_cards=True))
        return 1 if deck["errors"] else 0


if __name__ == "__main__":
    sys.exit(main())