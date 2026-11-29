# -*- coding: utf-8 -*-
"""hq.py —— 总部通用接口：官方 / DIY / 通用临时 HQ。"""
import argparse, json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
DATA = os.path.join(ROOT, "03_系统", "数据")
OFFICIAL = os.path.join(DATA, "hqs.json")
DIY = os.path.join(DATA, "diy_hqs.json")
NATIONS = os.path.join(DATA, "nations.json")
IMAGES = os.path.join(ROOT, "02_卡牌图片库")
PLACEHOLDER = "02_卡牌图片库/DIY/总部/_占位图.jpg"


def load_json(path, default):
    if not os.path.exists(path):
        return default
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def save_json(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(obj, f, ensure_ascii=False, indent=1)


def nations():
    d = load_json(NATIONS, {})
    return d.get("official", []) + d.get("diy", [])


def norm(h, source):
    d = dict(h)
    d.setdefault("source", source)
    d.setdefault("en", "")
    d.setdefault("defense", 20)
    d.setdefault("is_default", False)
    d.setdefault("image_status", "placeholder")
    d.setdefault("note", "")
    if not d.get("image"):
        d["image"] = PLACEHOLDER
    return d


def all_hqs(include_generic=False):
    out = []
    for h in load_json(OFFICIAL, {"hqs": []}).get("hqs", []):
        out.append(norm(h, "official"))
    for h in load_json(DIY, {"hqs": []}).get("hqs", []):
        out.append(norm(h, "diy"))
    return out


def get_hq(code):
    for h in all_hqs():
        if h["code"] == code:
            return h
    return None


def list_hqs(nation=None, source=None):
    out = all_hqs()
    if nation:
        out = [h for h in out if h["nation"] == nation]
    if source:
        out = [h for h in out if h["source"] == source]
    return out


def default_hq(nation):
    hs = [h for h in all_hqs() if h["nation"] == nation]
    for h in hs:
        if h.get("is_default"):
            return h
    return hs[0] if hs else None


def validate_hq(h, codes=None):
    errs = []
    h = norm(h, h.get("source", "diy"))
    for k in ("code", "nation", "name", "defense", "source", "image"):
        if not h.get(k):
            errs.append("缺字段 " + k)
    if not re.match(r"^(HQ|DIY-HQ|GEN-HQ)-[A-Za-z0-9_-]+$", h.get("code", "")):
        errs.append("code 格式应为 HQ-/DIY-HQ-/GEN-HQ-")
    ns = {n["name"] for n in nations()}
    if h.get("nation") not in ns and not str(h.get("nation", "")).startswith("DIY-"):
        errs.append("未知国家: " + str(h.get("nation")))
    if not isinstance(h.get("defense"), int) or h["defense"] <= 0:
        errs.append("defense 必须为正整数")
    if h.get("source") not in ("official", "diy", "generic"):
        errs.append("source 非法")
    if h.get("source") == "official" and not h.get("code", "").startswith("HQ-"):
        errs.append("官方 HQ code 必须 HQ-")
    if h.get("source") == "diy" and not h.get("code", "").startswith("DIY-HQ-"):
        errs.append("DIY HQ code 必须 DIY-HQ-")
    if h.get("source") == "generic" and not h.get("code", "").startswith("GEN-HQ-"):
        errs.append("通用 HQ code 必须 GEN-HQ-")
    codes = codes or [x["code"] for x in all_hqs()]
    if h["code"] in codes:
        errs.append("code 重复: " + h["code"])
    return errs


def validate_all():
    hqs = all_hqs()
    errs = []
    codes = [h["code"] for h in hqs]
    for h in hqs:
        other = [x for x in codes if x != h["code"]]
        for e in validate_hq(h, other):
            errs.append((h.get("name", "?"), e))
        p = os.path.join(ROOT, h.get("image", ""))
        if not os.path.exists(p):
            errs.append((h.get("name", "?"), "缺图: " + h.get("image", "")))
    # default 每国最多一个
    seen = {}
    for h in hqs:
        if h.get("is_default"):
            if h["nation"] in seen:
                errs.append((h["name"], "默认 HQ 重复: " + h["nation"]))
            seen[h["nation"]] = h["code"]
    return hqs, errs


def upsert_diy_hq(obj):
    h = norm(obj, "diy")
    h["source"] = "diy"
    if not h["code"].startswith("DIY-HQ-"):
        h["code"] = "DIY-HQ-" + re.sub(r"[^A-Za-z0-9_-]+", "-", h["code"]).strip("-")
    data = load_json(DIY, {"version": 1, "hqs": []})
    others = [x for x in data.get("hqs", []) if x["code"] != h["code"]]
    codes = [x["code"] for x in all_hqs() if x["code"] != h["code"]]
    errs = validate_hq(h, codes)
    if errs:
        return None, errs
    others.append(h)
    data["hqs"] = others
    save_json(DIY, data)
    return h, []


def delete_diy_hq(code):
    data = load_json(DIY, {"version": 1, "hqs": []})
    before = len(data.get("hqs", []))
    data["hqs"] = [x for x in data.get("hqs", []) if x["code"] != code]
    save_json(DIY, data)
    return before != len(data["hqs"])


def make_generic(nation, name, en="", defense=20, image=None):
    slug = re.sub(r"[^A-Za-z0-9_-]+", "-", (en or name)).strip("-").upper()
    h = {"code": "GEN-HQ-" + (slug or "CUSTOM"), "nation": nation, "name": name, "en": en,
         "defense": defense, "image": image or PLACEHOLDER, "is_default": False,
         "source": "generic", "image_status": "placeholder", "note": "运行时通用 HQ，不持久化"}
    return h, validate_hq(h, [x["code"] for x in all_hqs()])


def schema():
    return {"version": 1, "source": ["official", "diy", "generic"],
            "fields": ["code", "nation", "name", "en", "defense", "image", "is_default", "source", "image_status", "note"],
            "code_prefix": {"official": "HQ-", "diy": "DIY-HQ-", "generic": "GEN-HQ-"},
            "default_rule": "每个国家最多一个 is_default",
            "image": "相对库根路径；占位图 02_卡牌图片库/DIY/总部/_占位图.jpg"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["list", "show", "default", "check", "add-diy", "delete-diy", "schema"])
    ap.add_argument("arg", nargs="?")
    ap.add_argument("--nation", default="")
    ap.add_argument("--source", default="")
    ap.add_argument("--json", default="")
    a = ap.parse_args()
    if a.cmd == "list":
        print(json.dumps(list_hqs(a.nation, a.source), ensure_ascii=False, indent=1)); return 0
    if a.cmd == "show":
        h = get_hq(a.arg); print(json.dumps(h, ensure_ascii=False, indent=1) if h else "not found"); return 0 if h else 1
    if a.cmd == "default":
        h = default_hq(a.arg); print(json.dumps(h, ensure_ascii=False, indent=1) if h else "not found"); return 0 if h else 1
    if a.cmd == "check":
        hqs, errs = validate_all(); print("hqs", len(hqs), "errors", len(errs))
        for e in errs: print(e)
        return 1 if errs else 0
    if a.cmd == "schema":
        print(json.dumps(schema(), ensure_ascii=False, indent=1)); return 0
    if a.cmd == "add-diy":
        raw = open(a.json, encoding="utf-8").read() if a.json else a.arg
        h, errs = upsert_diy_hq(json.loads(raw)); print(json.dumps({"hq": h, "errors": errs}, ensure_ascii=False, indent=1)); return 1 if errs else 0
    if a.cmd == "delete-diy":
        ok = delete_diy_hq(a.arg); print("deleted" if ok else "not found"); return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())