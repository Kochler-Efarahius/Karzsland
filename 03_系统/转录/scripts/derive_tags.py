# -*- coding: utf-8 -*-
"""derive_tags.py —— 从卡牌正文派生触发/效果/目标标签（启发式，可人工覆盖）。"""
import json, os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
EXPORT = os.path.join(ROOT, "04_导出")
DATA = os.path.join(ROOT, "03_系统", "数据")
AI = os.path.join(ROOT, "00_AI速读")

TRIGGERS = ["部署", "亡计", "抉择", "钳击", "揭示", "回合开始", "回合结束", "攻击", "被攻击", "消灭", "弃牌", "移动", "其他"]
EFFECTS = ["伤害", "抽牌", "治疗", "抑制", "压制", "消灭", "召唤", "增益", "减益", "资源", "移动", "冻结", "弃牌", "开发", "其他"]
TARGETS = ["敌方单位", "友方单位", "敌方总部", "友方总部", "全体", "手牌", "牌堆", "自身", "其他"]


def tags_for(c):
    text = (c.get("textFlat") or "") + " " + " ".join(c.get("keywords") or [])
    kws = c.get("keywords") or []
    trig = []
    def add(lst, x):
        if x not in lst:
            lst.append(x)
    if "亡计" in text: add(trig, "亡计")
    if "部署" in text: add(trig, "部署")
    if "抉择" in text: add(trig, "抉择")
    if "钳击" in text: add(trig, "钳击")
    if "揭示" in text: add(trig, "揭示")
    if "回合开始时" in text: add(trig, "回合开始")
    if "回合结束时" in text: add(trig, "回合结束")
    if "攻击时" in text: add(trig, "攻击")
    if "被攻击" in text: add(trig, "被攻击")
    if "消灭时" in text or "被消灭" in text: add(trig, "消灭")
    if "弃牌时" in text: add(trig, "弃牌")
    if "移动时" in text: add(trig, "移动")
    if not trig: trig = ["其他"]

    eff = []
    if re.search(r"造成|伤害", text): add(eff, "伤害")
    if re.search(r"抽|抽取", text): add(eff, "抽牌")
    if re.search(r"恢复|治疗", text): add(eff, "治疗")
    if "抑制" in text: add(eff, "抑制")
    if "压制" in text: add(eff, "压制")
    if re.search(r"消灭|摧毁", text): add(eff, "消灭")
    if "召唤" in text: add(eff, "召唤")
    if re.search(r"获得\s*\+|\+\d|\+\d\+\d", text): add(eff, "增益")
    if re.search(r"获得\s*-|-\d-\d|降低", text): add(eff, "减益")
    if re.search(r"费用|行动花费|克雷迪特|K\b|获得.*费|指挥点", text): add(eff, "资源")
    if re.search(r"移动|撤退|拉回|返回手牌|返回|移回", text): add(eff, "移动")
    if "冻结" in text: add(eff, "冻结")
    if re.search(r"弃牌|弃置", text): add(eff, "弃牌")
    if re.search(r"开发|发现", text): add(eff, "开发")
    if not eff: eff = ["其他"]

    tgt = []
    if re.search(r"所有|全体|每个", text): add(tgt, "全体")
    if re.search(r"敌方总部|敌方\s*HQ", text): add(tgt, "敌方总部")
    if re.search(r"友方总部|友方\s*HQ", text): add(tgt, "友方总部")
    if re.search(r"敌方", text) and re.search(r"单位|敌军", text): add(tgt, "敌方单位")
    if re.search(r"友方", text) and re.search(r"单位|友军", text): add(tgt, "友方单位")
    if "手牌" in text: add(tgt, "手牌")
    if re.search(r"牌堆|卡组", text): add(tgt, "牌堆")
    if re.search(r"自身|本单位|该单位", text): add(tgt, "自身")
    if not tgt: tgt = ["其他"]
    return {"triggers": trig, "effects": eff, "targets": tgt, "tagSource": "规则"}


def main():
    cards = [json.loads(x) for x in open(os.path.join(EXPORT, "cards.jsonl"), encoding="utf-8") if x.strip()]
    overrides = json.load(open(os.path.join(DATA, "tag_overrides.json"), encoding="utf-8")).get("overrides", {})
    by_oid = {}
    for c in cards:
        oid = c.get("officialId") or c.get("id")
        if oid:
            t = tags_for(c)
            if oid in overrides:
                t.update(overrides[oid]); t["tagSource"] = "人工"
            by_oid[oid] = t
    fields_path = os.path.join(ROOT, "03_系统", "转录", "data", "official", "card_fields.json")
    fields = json.load(open(fields_path, encoding="utf-8"))
    hit = 0
    for k, f in fields.items():
        oid = f.get("officialId")
        if oid and oid in by_oid:
            f.update(by_oid[oid]); hit += 1
    json.dump(fields, open(fields_path, "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump(by_oid, open(os.path.join(DATA, "card_tags.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    defs = {"version": 1, "definitions": {"trigger": TRIGGERS, "effect": EFFECTS, "target": TARGETS},
            "counts": {"cards": len(cards), "trigger": {}, "effect": {}, "target": {}}}
    for t in by_oid.values():
        for key, field in (("trigger", "triggers"), ("effect", "effects"), ("target", "targets")):
            for v in t[field]:
                defs["counts"][key][v] = defs["counts"][key].get(v, 0) + 1
    json.dump(defs, open(os.path.join(DATA, "tags.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    json.dump(defs, open(os.path.join(AI, "tags.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("cards", len(cards), "tagged", len(by_oid), "fields", hit)
    for key in ("trigger", "effect", "target"):
        print(key, defs["counts"][key])


if __name__ == "__main__":
    main()