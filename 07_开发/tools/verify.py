# -*- coding: utf-8 -*-
"""07_开发/tools/verify.py —— 只读基线校验（交接 / 改完代码后的第一件事）。

做三件事，任何一项失败都以非 0 退出码结束：
  1) 数据层：00_AI速读 / 04_导出 的数量、ID 完整性、关系端点、可构筑标记、标签覆盖、导入码格式
  2) 软件层：跑 05_KARDS 工作台 的 unittest（默认 90 项）
  3) 运行层：可选。给了 --url 就探活 /api/health，核对版本与官方库计数

只读：不写 01/00/04，不碰 data/user.db（单测自带临时目录隔离，见 tests/support.py）。
用法：
    python "07_开发/tools/verify.py"
    python "07_开发/tools/verify.py" --url http://127.0.0.1:8787
    python "07_开发/tools/verify.py" --skip-tests      # 只想体检数据
改完数据或代码后跑一遍，把输出贴进 docs/progress/。
"""
import argparse
import json
import sqlite3
import subprocess
import sys
import urllib.request
from collections import Counter
from pathlib import Path

try:  # Windows 控制台默认 GBK，中文会炸
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
except Exception:
    pass

DEV = Path(__file__).resolve().parents[1]
ROOT = DEV.parent
AI = ROOT / "00_AI速读"
EXPORT = ROOT / "04_导出"
WB = ROOT / "05_KARDS 工作台"

# 交接时确认过的基线；数据有意变更时同步改这里，并在 progress 里写明原因
EXPECT = {
    "cards": 1646,
    "official": 1517,
    "veteran": 44,
    "derivative": 85,
    "playable": 1561,
    "relations": 382,
    "hqs": 15,
    "tests": 90,
}

RESULTS = []


def record(name, ok, detail=""):
    RESULTS.append((name, ok, detail))
    print(("  [PASS] " if ok else "  [FAIL] ") + name + ((" — " + detail) if detail else ""))


def load_jsonl(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(x) for x in f if x.strip()]


def check_data():
    print("\n[1/3] 数据层")
    cards = load_jsonl(AI / "cards.index.jsonl")
    texts = load_jsonl(AI / "cards.text.jsonl")
    rels = load_jsonl(AI / "relations.jsonl")
    counts = json.load(open(AI / "counts.json", encoding="utf-8"))
    hqs = json.load(open(AI / "hqs.json", encoding="utf-8"))
    hq_items = hqs.get("items") or hqs.get("hqs") or []

    record("cards.index 行数 = %d" % EXPECT["cards"], len(cards) == EXPECT["cards"], "实际 %d" % len(cards))
    record("cards.text 行数", len(texts) == len(cards), "实际 %d" % len(texts))

    ids = [c["id"] for c in cards]
    record("id 唯一", len(ids) == len(set(ids)), "重复 %d" % (len(ids) - len(set(ids))))
    record("text 与 index 的 id 一一对应", set(ids) == {t["id"] for t in texts})

    cat = Counter(c["category"] for c in cards)
    for key, label in (("official", "官方"), ("veteran", "老兵"), ("derivative", "衍生物")):
        record("类别 %s = %d" % (label, EXPECT[key]), cat.get(label, 0) == EXPECT[key], "实际 %d" % cat.get(label, 0))
    record("counts.json 与索引一致", counts.get("cards") == len(cards) and counts.get("relations") == len(rels))

    playable = sum(1 for c in cards if c.get("playable"))
    record("可构筑 = %d" % EXPECT["playable"], playable == EXPECT["playable"], "实际 %d" % playable)
    bad_flag = [c["id"] for c in cards if c["category"] == "衍生物" and c.get("playable")]
    record("衍生物均不可构筑", not bad_flag, "违规 %d 张" % len(bad_flag))

    idset = set(ids)
    broken = [r for r in rels if r.get("source") not in idset or r.get("target") not in idset]
    record("关系 = %d 且端点都存在" % EXPECT["relations"], len(rels) == EXPECT["relations"] and not broken,
           "断头 %d 条" % len(broken))
    types = Counter(r.get("type") for r in rels)
    print("        关系类型: " + ", ".join("%s=%d" % (k, v) for k, v in types.most_common()))

    no_tags = [c["id"] for c in cards if not c.get("triggers") or not c.get("effects") or not c.get("targets")]
    record("每卡都有 triggers/effects/targets", not no_tags, "缺标签 %d 张" % len(no_tags))

    # 可构筑卡必须能进卡组代码：解析器只认 2 字符导入码（kards_code.py:169）
    bad_code = [c["id"] for c in cards if c.get("playable") and len(str(c.get("importCode") or "")) != 2]
    record("可构筑卡导入码均为 2 字符", not bad_code, "异常 %d 张: %s" % (len(bad_code), bad_code[:3]))
    deriv_short = [c["id"] for c in cards if c["category"] == "衍生物" and len(str(c.get("importCode") or "")) != 2]
    if deriv_short:
        print("        注意：%d 张衍生物导入码不是 2 字符（不可构筑，不进代码）: %s"
              % (len(deriv_short), deriv_short[:5]))

    record("总部 = %d" % EXPECT["hqs"], len(hq_items) == EXPECT["hqs"], "实际 %d" % len(hq_items))
    per_nation = Counter(h.get("nation") for h in hq_items)
    record("每个主权国至少 1 个默认总部",
           all(any(h.get("nation") == n and h.get("is_default") for h in hq_items) for n in per_nation),
           "涉及 %d 个国家" % len(per_nation))

    db_path = EXPORT / "kards.sqlite"
    conn = sqlite3.connect(str(db_path))
    try:
        tables = {r[0] for r in conn.execute("select name from sqlite_master where type='table'")}
        record("kards.sqlite 有 cards/card_relations",
               {"cards", "card_relations"} <= tables, "表: %s" % ",".join(sorted(tables)))
        n_cards = conn.execute("select count(*) from cards").fetchone()[0]
        n_rel = conn.execute("select count(*) from card_relations").fetchone()[0]
        record("sqlite cards = %d" % EXPECT["cards"], n_cards == EXPECT["cards"], "实际 %d" % n_cards)
        record("sqlite card_relations = %d" % EXPECT["relations"], n_rel == EXPECT["relations"], "实际 %d" % n_rel)
    finally:
        conn.close()

    rows = load_jsonl(EXPORT / "cards.jsonl")
    record("04_导出/cards.jsonl 行数", len(rows) == EXPECT["cards"], "实际 %d" % len(rows))
    record("04_导出/cards.jsonl 含 pool/tagSource 字段", "pool" in rows[0] and "tagSource" in rows[0])

    # 索引是 04_导出 的派生品：字段值必须一致，否则 AI 读到的是旧数据（B-29 费用 15 就曾这样漏过）
    by_id = {r["id"]: r for r in rows}
    fields = ("name", "nation", "cost", "type", "category", "variant", "playable", "importCode")
    mismatch = []
    for c in cards:
        src = by_id.get(c["id"])
        if src is None:
            mismatch.append((c["id"], "04_导出 缺该卡"))
            continue
        for f in fields:
            if c.get(f) != src.get(f):
                mismatch.append((c["id"], "%s: 索引=%r 导出=%r" % (f, c.get(f), src.get(f))))
    record("索引与 04_导出 字段一致", not mismatch, "%d 处不一致" % len(mismatch))
    for item in mismatch[:5]:
        print("        %s %s" % item)

    # DIY 单独一套（export_diy.py 产物；数据来自工作台 user.db，条数随用户增减，只查结构一致性）
    diy_exp_path = EXPORT / "cards_diy.jsonl"
    diy_ai_path = AI / "cards.diy.jsonl"
    if not diy_exp_path.exists() and not diy_ai_path.exists():
        # 公开仓库不含个人 DIY 导出（见 .gitignore）；本地未生成时视为「不适用」，不算失败
        record("DIY 索引与导出存在", True, "无 DIY 导出，跳过（本地跑 export_diy.py 后会自动校验）")
    elif not diy_exp_path.exists() or not diy_ai_path.exists():
        record("DIY 索引与导出存在", False, "缺 %s" % (diy_exp_path if not diy_exp_path.exists() else diy_ai_path))
    else:
        diy_exp = load_jsonl(diy_exp_path)
        diy_ai = load_jsonl(diy_ai_path)
        bad = [r["id"] for r in diy_exp if not str(r.get("id", "")).startswith("DIY-")]
        nocode = [r["id"] for r in diy_exp if r.get("playable") and not r.get("importCode")]
        counts_json = json.load(open(AI / "counts.json", encoding="utf-8"))
        record("cards_diy.jsonl 每行 id 带 DIY- 前缀", not bad, "异常 %d" % len(bad))
        record("cards_diy.jsonl 可构筑卡均有发号", not nocode, "缺发号 %d" % len(nocode))
        record("cards.diy.jsonl 与导出行数一致", len(diy_ai) == len(diy_exp),
               "索引 %d / 导出 %d" % (len(diy_ai), len(diy_exp)))
        record("counts.json diy_cards 一致", counts_json.get("diy_cards") == len(diy_exp),
               "counts %s / 导出 %d" % (counts_json.get("diy_cards"), len(diy_exp)))


def check_tests():
    print("\n[2/3] 软件层（unittest，cwd=%s）" % WB.name)
    proc = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", "tests", "-q"],
        cwd=str(WB), capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    out = (proc.stdout or "") + (proc.stderr or "")
    tail = [line for line in out.strip().splitlines() if line.strip()][-2:]
    ran = None
    for line in out.splitlines():
        if line.startswith("Ran ") and " test" in line:
            try:
                ran = int(line.split()[1])
            except (IndexError, ValueError):
                pass
    ok = proc.returncode == 0 and ran == EXPECT["tests"]
    record("unittest 通过且 = %d 项" % EXPECT["tests"], ok, "实际 %s 项，退出码 %d" % (ran, proc.returncode))
    for line in tail:
        print("        " + line)


def check_runtime(url):
    print("\n[3/3] 运行层（%s）" % url)
    try:
        with urllib.request.urlopen(url.rstrip("/") + "/api/health", timeout=5) as resp:
            data = json.loads(resp.read().decode("utf-8"))
    except Exception as exc:  # noqa: BLE001
        record("GET /api/health", False, "%s: %s" % (type(exc).__name__, exc))
        return
    app = data.get("app") or {}
    official = data.get("official") or {}
    record("health 200 + ok", bool(data.get("ok")), "版本 %s/%s" % (app.get("version"), app.get("stage")))
    record("在线官方库计数 1646/382",
           official.get("cards") == EXPECT["cards"] and official.get("relations") == EXPECT["relations"],
           "实际 %s/%s" % (official.get("cards"), official.get("relations")))
    print("        提示：进程早于代码启动时这里仍显示旧版本号，改完代码请重启 run.ps1")


def main(argv=None):
    ap = argparse.ArgumentParser(description="卡兹大陆 只读基线校验")
    ap.add_argument("--url", help="可选，本地服务地址，如 http://127.0.0.1:8787")
    ap.add_argument("--skip-tests", action="store_true", help="跳过 unittest")
    args = ap.parse_args(argv)

    print("仓库: %s" % ROOT)
    check_data()
    if not args.skip_tests:
        check_tests()
    if args.url:
        check_runtime(args.url)

    failed = [r for r in RESULTS if not r[1]]
    print("\n" + "=" * 60)
    print("结果: %d 项通过, %d 项失败" % (len(RESULTS) - len(failed), len(failed)))
    if failed:
        for name, _, detail in failed:
            print("  失败: %s %s" % (name, ("— " + detail) if detail else ""))
        return 1
    print("基线正常。下一步看 docs/plan.md 的「进行中」。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
