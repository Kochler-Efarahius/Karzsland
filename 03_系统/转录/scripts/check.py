# -*- coding: utf-8 -*-
"""check.py —— 卡牌库硬性自检（国家顺序/字段/链接/导入码/图片/索引）。"""
import os, re, sys, json
from collections import Counter
from PIL import Image
from paths import ROOT, DATA, IMAGES

DB = DATA
LIB = IMAGES
COUNTRIES = ["01德国", "02英国", "03日本", "04苏联", "05美国", "06法国", "07意大利", "08波兰", "09芬兰", "10澳新", "11中立"]
TYPES = {"步兵单位", "坦克单位", "火炮单位", "战斗机单位", "轰炸机单位", "指令", "反制"}
RARITY = {"金卡", "银卡", "铜卡", "铁卡", "衍生物"}
REQ = ["卡名", "国家", "费用", "稀有度", "类型", "系列", "关键词", "来源文件", "转录", "图片",
       "官方ID", "导入代码", "卡池", "卡牌类别", "变体", "是否可构筑", "语言"]
EXPECT = {"01德国": 276, "02英国": 266, "03日本": 264, "04苏联": 277, "05美国": 284,
          "06法国": 64, "07意大利": 62, "08波兰": 60, "09芬兰": 44, "10澳新": 33, "11中立": 16}
DOCS = {"转录报告.md", "卡牌数据控制.md", "官方对账.md", "总索引.md", "关系索引.md",
        "老兵索引.md", "衍生物索引.md", "关系报告.md", "语言修订记录.md", "统计.json",
        "总部报告.md", "标签报告.md", "官方卡图报告.md"}


def parse_fm(path):
    with open(path, encoding="utf-8") as f:
        t = f.read()
    if not t.startswith("---"):
        return {}, t
    parts = t.split("---", 2)
    if len(parts) < 3:
        return {}, t
    fm = {}
    for line in parts[1].splitlines():
        if ":" in line and not line.startswith(" "):
            k, v = line.split(":", 1)
            fm[k.strip()] = v.strip().strip('"')
    return fm, parts[2]


def main():
    errs, warns = [], []
    md_paths = []
    for dp, ds, fs in os.walk(DB):
        ds[:] = [d for d in ds if d not in (".obsidian", "关键词", "系列", "类别", "DIY", "总部", "标签")]
        for f in fs:
            if not f.endswith(".md"):
                continue
            if f.endswith("索引.md") or f in DOCS:
                continue
            if os.path.normpath(dp) == os.path.normpath(DB):
                continue
            md_paths.append(os.path.join(dp, f))
    by_country = Counter()
    names = Counter()
    imports = Counter()
    oids = Counter()
    for p in md_paths:
        rel = os.path.relpath(p, DB)
        fm, body = parse_fm(p)
        for k in REQ:
            if k not in fm:
                errs.append(("字段缺失", rel, k))
        if fm.get("国家") not in COUNTRIES:
            errs.append(("国家非法", rel, fm.get("国家", "")))
        else:
            by_country[fm["国家"]] += 1
        if fm.get("类型") not in TYPES:
            errs.append(("类型非法", rel, fm.get("类型", "")))
        if fm.get("稀有度") not in RARITY:
            errs.append(("稀有度非法", rel, fm.get("稀有度", "")))
        if fm.get("卡池") not in ("活跃", "预备", "衍生"):
            errs.append(("卡池非法", rel, fm.get("卡池", "")))
        if fm.get("卡牌类别") not in ("官方", "老兵", "衍生物"):
            errs.append(("卡牌类别非法", rel, fm.get("卡牌类别", "")))
        if fm.get("是否可构筑") not in ("是", "否"):
            errs.append(("是否可构筑非法", rel, fm.get("是否可构筑", "")))
        if fm.get("语言") != "zh-Hans":
            errs.append(("语言非法", rel, fm.get("语言", "")))
        code = fm.get("导入代码", "")
        if not re.fullmatch(r"[A-Za-z0-9]{1,2}", code or ""):
            errs.append(("导入代码非法", rel, code))
        else:
            imports[code] += 1
        oid = fm.get("官方ID", "")
        if not oid:
            errs.append(("官方ID空", rel, ""))
        else:
            oids[oid] += 1
        name = fm.get("卡名", os.path.basename(p)[:-3])
        names[name] += 1
        if "[待转录]" in body:
            errs.append(("待转录", rel, ""))
        # 图片
        m = re.search(r"\[\[(.+?)\]\]", fm.get("图片", ""))
        if not m:
            errs.append(("图片链接格式错误", rel, fm.get("图片", "")))
        else:
            ip = os.path.join(ROOT, *m.group(1).split("/"))
            if not os.path.exists(ip):
                errs.append(("图片不存在", rel, m.group(1)))
            else:
                try:
                    im = Image.open(ip)
                    if im.size != (416, 585):
                        warns.append(("图片尺寸异常", rel, str(im.size)))
                except Exception as e:
                    errs.append(("图片无法打开", rel, str(e)))
        # 来源文件
        src = fm.get("来源文件", "")
        if src:
            sp = os.path.join(LIB, fm.get("国家", ""), rel.split(os.sep)[1] if os.sep in rel else "", fm.get("卡名", ""), src)
            if not os.path.exists(sp):
                # 用索引目录定位更稳：图片链接的目录
                if m:
                    sp = os.path.join(os.path.dirname(os.path.join(ROOT, *m.group(1).split("/"))), src)
            if not os.path.exists(sp):
                errs.append(("来源文件不存在", rel, src))
    for c in COUNTRIES:
        if by_country[c] != EXPECT[c]:
            errs.append(("国家卡数不符", c, "%d != %d" % (by_country[c], EXPECT[c])))
    for code, n in imports.items():
        if n > 1:
            errs.append(("导入代码重复", code, str(n)))
    for oid, n in oids.items():
        if n > 1:
            errs.append(("官方ID重复", oid, str(n)))
    # 索引页链接
    ambiguous = 0
    idx_count = 0
    for c in COUNTRIES:
        p = os.path.join(DB, c, c + "索引.md")
        if not os.path.exists(p):
            errs.append(("索引缺失", c, p))
            continue
        idx_count += 1
        t = open(p, encoding="utf-8").read()
        for link in re.findall(r"\[\[([^\]|]+)(?:\|[^\]]*)?\]\]", t):
            if not link.startswith("01_卡牌数据库/"):
                errs.append(("索引裸链接", c, link))
            else:
                target = os.path.join(ROOT, *link.split("/")) + ".md"
                if not os.path.exists(target):
                    errs.append(("索引链接失效", c, link))
    # 图片总数与空目录
    imgs = []
    for dp, ds, fs in os.walk(LIB):
        ds[:] = [d for d in ds if d not in (".obsidian", "DIY", "总部")]
        for f in fs:
            if f.lower().endswith(".jpg"):
                imgs.append(os.path.join(dp, f))
    if len(imgs) != len(md_paths):
        warns.append(("图片数与md数不符", str(len(imgs)), str(len(md_paths))))
    dup_names = [(n, c) for n, c in names.items() if c > 1]
    print("cards", len(md_paths), "images", len(imgs), "indexes", idx_count)
    print("by_country", dict(by_country))
    print("duplicate_names", dup_names)
    print("errors", len(errs), "warnings", len(warns))
    for t, a, b in errs[:50]:
        print("ERR", t, a, b)
    for t, a, b in warns[:20]:
        print("WARN", t, a, b)
    return 1 if errs else 0


if __name__ == "__main__":
    sys.exit(main())