# -*- coding: utf-8 -*-
"""hq_check.py —— 校验官方/DIY 总部数据、默认值与图片。"""
import json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hq

REPORT = os.path.join(hq.ROOT, "01_卡牌数据库", "总部报告.md")


def main():
    hqs, errs = hq.validate_all()
    official = [h for h in hqs if h["source"] == "official"]
    diy = [h for h in hqs if h["source"] == "diy"]
    defaults = [h for h in hqs if h.get("is_default")]
    lines = ["# 总部报告", "", "- 总部数：%d（官方 %d / DIY %d）" % (len(hqs), len(official), len(diy)),
             "- 默认 HQ：%d" % len(defaults), "- 错误：%d" % len(errs), "", "## 错误", ""]
    lines += ["- %s | %s" % e for e in errs] or ["- 无"]
    open(REPORT, "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("hqs", len(hqs), "official", len(official), "diy", len(diy), "defaults", len(defaults), "errors", len(errs))
    for e in errs[:20]:
        print(e)
    return 1 if errs else 0


if __name__ == "__main__":
    sys.exit(main())
