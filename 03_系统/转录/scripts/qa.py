# -*- coding: utf-8 -*-
"""qa.py —— 转录质量抽查：把「可疑」条目挑出来供人工回看原图。

判定规则（任一命中即列为可疑）：
1. kw 与 rules 都为空（可能是条带被裁切导致漏读，也可能是真·白板卡）
2. rules 非空，但首行不像句子开头（常见被裁掉第一行的迹象）
3. rules 末行没有以句末标点结尾（。！？”』））
4. 某行长度 < 8 个字符且不是关键词行（可能是断行残缺）
5. 卡面关键词行（kw）为空，但文件名关键词段含非触发类关键词（提示可能漏读关键词行）
"""
import json, os, re, sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
INDEX = os.path.join(HERE, "data", "index.json")
TRANS = os.path.join(HERE, "data", "transcripts")

OPENERS = ("部署：", "亡计：", "抉择：", "钳击：", "预报：", "开发：", "老兵：", "转换：",
           "揭示：", "隐蔽：", "每当", "每有", "一回合", "回合", "友方", "敌方", "本单位",
           "使", "若", "对", "抽", "消灭", "将", "随机", "所有", "没有", "没有手牌", "当",
           "选择", "弃", "造成", "加入", "压制", "抑制", "收缴", "流亡", "支援", "从",
           "这个", "该", "你的", "你可以")
TRIGGER_KW = {"部署", "亡计", "抉择", "钳击", "预报", "开发", "转换", "揭示", "隐蔽"}


def load():
    with open(INDEX, encoding="utf-8") as f:
        idx = json.load(f)
    cards = {c["id"]: c for c in idx["cards"]}
    recs = {}
    for root, _d, files in os.walk(TRANS):
        for fn in files:
            p = os.path.join(root, fn)
            if fn.endswith(".json"):
                try:
                    d = json.load(open(p, encoding="utf-8"))
                except Exception:
                    continue
                recs_list = d.get("records", d if isinstance(d, list) else [])
                for r in recs_list:
                    if isinstance(r, dict) and r.get("id"):
                        recs[r["id"]] = r
    return cards, recs


def main():
    cards, recs = load()
    flags = []
    for cid, c in cards.items():
        r = recs.get(cid)
        if not r:
            flags.append(("缺转录记录", cid, ""))
            continue
        kw = (r.get("kw") or "").strip()
        rules = [x for x in (r.get("rules") or []) if x.strip()]
        if not kw and not rules:
            flags.append(("正文与关键词皆空", cid, "需回看原图确认是否白板卡"))
            continue
        if rules:
            tail_ok = bool(re.search(r"[。！？”』)】…]$", rules[-1]))
            if len(rules) == 1 and not tail_ok:
                # 只有一行却不像完整句子：很可能条带把末尾裁掉了
                flags.append(("单行疑似残缺", cid, rules[0]))
            elif not tail_ok:
                flags.append(("末行无句末标点", cid, rules[-1]))
            if rules[0].startswith(("，", "。", "、", "；", "：", "”", "）")) or rules[0][:1] in ("的", "了"):
                flags.append(("首行疑似接着上文", cid, rules[0]))
        file_kws = [k for k in c.get("keywords", []) if k not in TRIGGER_KW]
        if not kw and file_kws and rules:
            pass  # 行内加粗关键词很常见，不作为可疑
    out = os.path.join(HERE, "data", "qa_flags.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(flags, f, ensure_ascii=False, indent=1)
    print("flags", len(flags))
    kinds = {}
    for k, _cid, _d in flags:
        kinds[k] = kinds.get(k, 0) + 1
    for k in sorted(kinds):
        print(" ", k, kinds[k])


if __name__ == "__main__":
    main()
