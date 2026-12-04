# -*- coding: utf-8 -*-
"""build_ai_pack.py —— 生成 00_AI速读：cards.index/text/relations/schema/counts/keywords/tags/paths。"""
import json, os, sys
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