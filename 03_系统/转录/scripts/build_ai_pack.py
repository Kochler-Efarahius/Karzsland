# -*- coding: utf-8 -*-
"""build_ai_pack.py —— 生成 00_AI速读：cards.index/text/relations/schema/counts/keywords/tags/paths。"""
import json, os, re, sys
from collections import Counter
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import AI, EXPORT

CARDS = os.path.join(EXPORT, "cards.jsonl")
REL = os.path.join(EXPORT, "relations.jsonl")


def jl(path):
    return [json.loads(x) for x in open(path, encoding="utf-8") if x.strip()]


def main():
    os.makedirs(AI, exist_ok=True)
    cards = jl(CARDS)
    rel = jl(REL)
    index = []
    text = []
    kws = Counter()
    for c in cards:
        index.append({"id": c["id"], "name": c["name"], "nation": c["nation"], "cost": c["cost"],
                      "type": c["type"], "category": c["category"], "variant": c["variant"],
                      "playable": c["playable"], "keywords": c["keywords"], "triggers": c.get("triggers", []),
                      "effects": c.get("effects", []), "targets": c.get("targets", []),
                      "importCode": c["importCode"],
                      "path": "01_卡牌数据库/" + c["mdPath"].replace("\\", "/")})
        text.append({"id": c["id"], "name": c["name"], "text": c["textFlat"]})
        for k in c["keywords"]:
            kws[k] += 1
    with open(os.path.join(AI, "cards.index.jsonl"), "w", encoding="utf-8") as f:
        for x in index:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    with open(os.path.join(AI, "cards.text.jsonl"), "w", encoding="utf-8") as f:
        for x in text:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    with open(os.path.join(AI, "relations.jsonl"), "w", encoding="utf-8") as f:
        for x in rel:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    # DIY 单独一套：来自 04_导出/cards_diy.jsonl（export_diy.py 产物），不进 1646
    diy_path = os.path.join(EXPORT, "cards_diy.jsonl")
    diy = jl(diy_path) if os.path.exists(diy_path) else []
    diy_index = []
    diy_text = []
    for c in diy:
        diy_index.append({"id": c["id"], "name": c["name"], "nation": c["nation"], "cost": c["cost"],
                          "type": c["type"], "category": "DIY", "variant": "无",
                          "playable": c["playable"], "keywords": c["keywords"], "triggers": c.get("triggers", []),
                          "effects": c.get("effects", []), "targets": c.get("targets", []),
                          "importCode": c["importCode"], "image": c.get("image"),
                          "path": "04_导出/cards_diy.jsonl"})
        diy_text.append({"id": c["id"], "name": c["name"], "text": c.get("textFlat", "")})
    with open(os.path.join(AI, "cards.diy.jsonl"), "w", encoding="utf-8") as f:
        for x in diy_index:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    with open(os.path.join(AI, "cards.diy.text.jsonl"), "w", encoding="utf-8") as f:
        for x in diy_text:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    counts = Counter(c["category"] for c in cards)
    hq_path = os.path.join(EXPORT, "..", "03_系统", "数据", "hqs.json")
    hq_path = os.path.abspath(hq_path)
    hqs = json.load(open(hq_path, encoding="utf-8"))["hqs"] if os.path.exists(hq_path) else []
    diy_hq_path = os.path.join(EXPORT, "..", "03_系统", "数据", "diy_hqs.json")
    diy_hq_path = os.path.abspath(diy_hq_path)
    diy_hqs = json.load(open(diy_hq_path, encoding="utf-8"))["hqs"] if os.path.exists(diy_hq_path) else []
    nations = Counter(c["nation"] for c in cards)
    # official_version 指「文本/数据」的 karsenal 版本（v54），不代表卡图版本：
    # 卡图以 v54/zh-Hans 为主，其中 155 张为 v53/zh-Hans 中文卡面（2026-11-28 换入，
    # 见 01_卡牌数据库/官方卡图报告.md）。
    schema = {
        "version": 1, "language": "zh-Hans", "official_version": "v54",
        "card_fields": ["id", "name", "nation", "cost", "type", "category", "variant", "playable",
                        "keywords", "importCode", "path"],
        "categories": ["官方", "老兵", "衍生物", "DIY"],
        "pools": ["活跃", "预备", "衍生", "中立", "DIY"],
        "nations": ["01德国", "02英国", "03日本", "04苏联", "05美国", "06法国", "07意大利",
                    "08波兰", "09芬兰", "10澳新", "11中立"],
        "import_code": "可构筑卡 2 字符；衍生物不占卡组代码（实际 84/85 张衍生物为 2 字符，1 张为 1 字符）",
        "diy": {
            "separate": "DIY 单独一套，不进 1646 与官方卡组代码；索引在 cards.diy.jsonl / cards.diy.text.jsonl",
            "id_prefix": "DIY-",
            "import_code": "DIY 用自己的 16 位发号（diy_codes.code），不适用官方 2 字符规则",
            "source": "05_KARDS 工作台/data/user.db（export_diy.py 导出为 04_导出/cards_diy.jsonl）",
        },
        "relation_types": ["衍生物", "老兵", "衍生"],
        "tag_fields": ["triggers", "effects", "targets", "tagSource"],
        "hq_fields": ["code", "nation", "name", "en", "defense", "image", "is_default", "source", "image_status", "note"],
        "hq_count": len(hqs),
        "diy_hq_count": len(diy_hqs),
        "hq_note": "HQ 可选；不写入 %% 代码；不占 1646",
        "diy": {"folder": "01_卡牌数据库/DIY", "id_prefix": "DIY-", "not_in_deck_code": True},
    }
    json.dump(schema, open(os.path.join(AI, "schema.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump({"cards": len(cards), "relations": len(rel), "hqs": len(hqs), "diy_hqs": len(diy_hqs), "categories": dict(counts),
               "nations": dict(nations), "official_version": "v54", "diy_cards": len(diy)}, open(os.path.join(AI, "counts.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump(dict(sorted(kws.items(), key=lambda x: -x[1])), open(os.path.join(AI, "keywords.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    # AI_START_HERE.md 也由本脚本生成（T08 收口，2026-12-04 起不再手改）。
    # 要改内容就改这里的模板；数字用实际数据插值，避免口径漂移。
    ai_template = """# AI_START_HERE

> 本库的 AI 入口。任何任务先读本文件，再按需读 00_AI速读 的其他文件；不要先全库扫描。

## 数据版本

- 官方卡：@@CARDS@@ 张（官方 @@OFFICIAL@@、老兵 @@VETERAN@@、衍生物 @@DERIV@@）。
- 总部：@@HQ@@ 个，独立计数；不写入 %% 代码。
- 官方版本口径：文本/数据 = karsenal v54；卡图以官方 v54/zh-Hans 为主，其中 155 张为官方 v53/zh-Hans 中文卡面（2026-11-28 换入，见 `01_卡牌数据库/官方卡图报告.md`）。
- 全部描述中文；卡名可含型号/英文缩写。
- DIY 单独一套，不在这 @@CARDS@@ 张里。

## 读取顺序

1. 本文件。
2. 00_AI速读/counts.json（总量/分类/国家）。
3. 00_AI速读/schema.json（字段/枚举/命名）。
4. 00_AI速读/cards.index.jsonl（一行一卡，定位用）。
5. 00_AI速读/cards.text.jsonl（正文检索用）。
6. 00_AI速读/cards.diy.jsonl / cards.diy.text.jsonl（DIY 卡，单独一套，来自工作台 user.db，条数随用户增减）。
7. 00_AI速读/relations.jsonl（从属/衍生关系）。
8. 00_AI速读/hqs.json（@@HQ@@ 个总部；HQ 不进 @@CARDS@@ 和 %% 代码）。
9. 00_AI速读/deck-rules.json（40 张、盟国、同名、HQ 规则）。
10. 00_AI速读/tags.json（触发/效果/目标定义与计数）。
11. 00_AI速读/diy_hqs.json（DIY HQ；接口见 hq.py）。
12. 需要精确正文/图片时，再打开 cards.index 里的 path 对应 md。

## 不要做

- 不要 cat 整个 01_卡牌数据库 或 02_卡牌图片库。
- 不要先读 cards.jsonl（1.7MB）；先读 index/text。
- 不要把“令牌”当术语；统一叫“衍生物”。
- 不要把卡片“官方名”当别名；UN 御蔵号已纠正为 IJN 御藏号，不保留。
- 不要把衍生物算进可构筑卡；是否可构筑字段为准。
- 不要修改本目录；由 build_ai_pack.py 生成。

## 常用查询

按名字定位：

    rg '"name":"M10 狼獾"' 00_AI速读/cards.index.jsonl

按类别：

    rg '"category":"衍生物"' 00_AI速读/cards.index.jsonl

按国家 + 费用：

    rg '"nation":"04苏联","cost":2' 00_AI速读/cards.index.jsonl

按正文：

    rg '抽 2 张反制' 00_AI速读/cards.text.jsonl

按导入码：

    rg '"importCode":"dt"' 00_AI速读/cards.index.jsonl

按关系：

    rg '"source":"outrage"' 00_AI速读/relations.jsonl

用 Python 过滤：

    import json
    rows=[json.loads(x) for x in open('00_AI速读/cards.index.jsonl',encoding='utf-8')]
    out=[r for r in rows if r['nation']=='04苏联' and r['cost']<=2 and r['playable']]

## 字段约定

- id：官方ID；DIY 用 DIY- 前缀（cards.diy.jsonl，importCode 为 DIY 自己的 16 位发号，不适用官方 2 字符规则）。
- category：官方/老兵/衍生物/DIY。
- variant：无/老兵。
- playable：是否可构筑；衍生物为 false。
- pool：活跃/预备/衍生/中立/DIY；只在 04_导出/cards.jsonl，cards.index.jsonl 里没有。
- importCode：可构筑卡 2 字符；衍生物不占卡组代码（实际 84/85 张衍生物为 2 字符，1 张为 1 字符）。
- relations：source→target，type=衍生物/老兵/衍生。
- HQ：@@HQ@@ 个，独立 hqs.json；HQ 可选，文本卡表 HQ 行不写入 %% 代码。
- tags：triggers/effects/targets/tagSource（tagSource 只在 04_导出/cards.jsonl，值为“规则”）；每卡至少一个“其他”兜底；自动标签可人工覆盖。

## 备注

- 04_导出/cards.jsonl 是完整导出；00_AI速读 是给 AI 的轻量索引。
- 需要写代码/软件时，接口与字段见 00_AI速读/schema.json 和 05_KARDS 工作台/README.md。
"""
    ai_vals = {"CARDS": len(cards), "OFFICIAL": counts.get("官方", 0), "VETERAN": counts.get("老兵", 0),
               "DERIV": counts.get("衍生物", 0), "HQ": len(hqs), "DIY": len(diy)}
    ai_template = re.sub(r"@@(\w+)@@", lambda m: str(ai_vals[m.group(1)]), ai_template)
    with open(os.path.join(AI, "AI_START_HERE.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(ai_template)
    tags_path = os.path.join(EXPORT, "..", "03_系统", "数据", "tags.json")
    tags_path = os.path.abspath(tags_path)
    if os.path.exists(tags_path):
        tags = json.load(open(tags_path, encoding="utf-8"))
        json.dump(tags, open(os.path.join(AI, "tags.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    paths = {"root": ".", "ai": "00_AI速读", "data": "01_卡牌数据库", "images": "02_卡牌图片库",
             "system": "03_系统", "export": "04_导出", "software": "05_KARDS 工作台", "archive": "06_归档"}
    json.dump(paths, open(os.path.join(AI, "paths.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    open(os.path.join(AI, "DO_NOT_EDIT.md"), "w", encoding="utf-8").write("# 不要手改\n\n本目录由 03_系统/转录/scripts/build_ai_pack.py 生成。改数据请改 01_卡牌数据库 或 04_导出 后重跑。\n")
    print("ai pack", len(cards), "cards", len(rel), "relations")


if __name__ == "__main__":
    main()