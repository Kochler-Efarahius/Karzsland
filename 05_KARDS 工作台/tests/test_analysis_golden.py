# -*- coding: utf-8 -*-
"""引擎金样回归：DP 化改造（2026-12-04）前后结果逐值一致。

fixtures/analysis_golden.json 由改造前引擎（指数枚举版）生成，
本文件断言新实现（按种类卷积 DP）输出与金样在 1e-9 相对容差内一致。
另有 DP 后新能力用例：n=5/6（旧引擎被 4 种上限拒绝）。
"""
import json
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys_path = HERE.parent / "backend"

import sys  # noqa: E402

sys.path.insert(0, str(sys_path))

import analysis  # noqa: E402

FIXTURE = HERE / "fixtures" / "analysis_golden.json"

CASES = {
    "n1_y4_c2": ([4], [2], {}),
    "n2_k2b1": ([3, 2], [1, 2], {"k": 2, "b": 1}),
    "n3_q95_t6_old": ([4, 3, 1], [2, 1, 1], {"q": 0.95, "tstar": 6, "strategy": "old"}),
    "n3_none": ([2, 2, 2], [1, 1, 1], {"strategy": "none"}),
    "n4_retrieval": ([4, 4, 2, 1], [1, 1, 1, 1], {"retrievalEnabled": True, "ts": 2, "j": 0}),
    "n4_routes3": ([2, 3, 2, 1], [1, 2, 1, 1], {"routesEnabled": True, "routeCount": 3,
                                                "routes": [[1, 2, 1, 1], [2, 1, 1, 0], [1, 1, 2, 1]]}),
    "n4_c_clamp": ([4, 4, 2, 1], [5, 1, 1, 1], {}),
    "n4_c_max": ([4, 4, 2, 1], [4, 4, 2, 1], {}),
    "y_gt_m": ([4, 4], [2, 2], {"M": 5}),
    "n4_k3b2_second": ([3, 3, 2, 1], [2, 1, 1], {"k": 3, "b": 2, "p": "second", "t": 3}),
    # T23 阶段一（2026-12-06）扩充：覆盖 y 混合张数 / c>1 / 抽牌引擎 / 检索+路线组合 / 旧策略后手 / n=8
    # 注意：这 6 例由 T23 改造后引擎录值，属「回归锁」而非新旧等价证据——
    # 等价性由旧 10 例（改造前引擎生成）+ 随机对拍承担。
    "n6_y_mix": ([1, 2, 1, 2, 1, 2], [1, 1, 1, 1, 1, 1], {}),
    "n6_c2_mix": ([3, 2, 1, 2, 1, 2], [2, 1, 1, 1, 1, 1], {}),
    "n7_k2_y123": ([1, 2, 3, 1, 2, 3, 1], [1, 1, 1, 1, 1, 1, 1], {"k": 2}),
    "n5_ret_routes": ([2, 2, 1, 1, 1], [1, 1, 1, 1, 1], {"retrievalEnabled": True, "ts": 2, "j": 0,
                                                         "routesEnabled": True, "routeCount": 2,
                                                         "routes": [[1, 1, 1, 1, 1], [1, 1, 1, 0, 0]]}),
    "n6_old_second": ([2] * 6, [1] * 6, {"strategy": "old", "p": "second", "t": 3}),
    "n8_y2": ([2] * 8, [1] * 8, {}),
    # T23 阶段二 E3-P1：钉住检索 d0 钳制语义——draw_of(ts)=3 > deck_left=M−H=1 时
    # 旧引擎 search 序列恒 0（自相矛盾），现与 baseline 口径一致（E3 建议保留新行为）
    "n2_ret_d0clamp": ([4, 2], [1, 1], {"retrievalEnabled": True, "ts": 3, "j": 0,
                                          "M": 6, "k": 1, "b": 0, "ep": 1}),
}


def make_deck(ys):
    cards = [{"cardId": "c%03d" % i, "count": y, "card": {"name": "牌%03d" % i}} for i, y in enumerate(ys)]
    return {"id": "g", "name": "金样", "cards": cards,
            "counts": {"c%03d" % i: y for i, y in enumerate(ys)},
            "hq": {}, "hqCode": None, "validation": {"totalWithHq": sum(ys) + 1}}


def run_case(name, ys, cs, extra):
    deck = make_deck(ys)
    params = {"targets": [{"cardId": "c%03d" % i, "c": c} for i, c in enumerate(cs)],
              "x_s": 4, "h_s": 5, "q": 0.9, "tstar": 4, "t": 1, "t1": 2, "t2": 5,
              "strategy": "new", "p": "first"}
    params.update(extra)
    result = analysis.compute(deck, params)
    assert result.get("ok"), (name, result.get("code"))
    return result


def close(a, b):
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return abs(a - b) <= 1e-9 * max(1.0, abs(b))
    return a == b


def close_deep(a, b):
    """递归数值容差比较（dict/list 结构严格一致，数值走 1e-9 相对容差）。"""
    if isinstance(a, dict) and isinstance(b, dict):
        return sorted(a.keys()) == sorted(b.keys()) and all(close_deep(a[kk], b[kk]) for kk in b)
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(close_deep(x, y) for x, y in zip(a, b))
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) \
            and not isinstance(a, bool) and not isinstance(b, bool):
        return close(a, b)
    return a == b


class GoldenTest(unittest.TestCase):
    def test_golden_matrix_matches(self):
        golden = json.loads(FIXTURE.read_text(encoding="utf-8"))
        for name, (ys, cs, extra) in CASES.items():
            with self.subTest(case=name):
                g = golden[name]
                r = run_case(name, ys, cs, extra)
                self.assertEqual((r["M"], r["Y"]), (g["M"], g["Y"]))
                self.assertEqual(r["targets"], g["targets"])
                for p in ("first", "second"):
                    for key, val in g["kpi"][p].items():
                        self.assertTrue(close(r["kpi"][p].get(key), val), "%s kpi.%s.%s" % (name, p, key))
                    # T23 阶段二起引擎求和顺序改变（单趟 DP），断言从逐字节放宽为
                    # 1e-9 相对容差——容差值已随方案报备（docs/04_计划/T23 方案）
                    self.assertTrue(close_deep(r["series"][p]["S"], g["series"][p]["S"]),
                                    "%s series.%s.S" % (name, p))
                    self.assertTrue(close_deep(r["series"][p]["f"], g["series"][p]["f"]),
                                    "%s series.%s.f" % (name, p))
                    for blk in ("strategies", "margins"):
                        self.assertTrue(close_deep(r[blk][p], g[blk][p]), "%s %s" % (name, blk))
                if "retrieval" in g:
                    self.assertTrue(close_deep(r["retrieval"], g["retrieval"]), "%s retrieval" % name)
                if "routes_series" in g:
                    for p in ("first", "second"):
                        self.assertTrue(close_deep(r["routes"]["series"][p]["S"], g["routes_series"][p]),
                                        "%s routes.%s" % (name, p))

    def test_more_than_four_kinds_now_supported(self):
        # 旧引擎 n>4 直接拒绝（too_many_targets）；DP 改造后应正常计算
        for n in (5, 6, 7):
            r = run_case("n%d" % n, [4] * n, [1] * n, {})
            self.assertTrue(r.get("ok"), n)
            self.assertGreater(r["kpi"]["first"]["S_tstar"], 0.0)

    def test_c_above_y_gets_warning_and_clamped(self):
        r = run_case("clamp_warn", [4, 3], [7, 1], {})
        self.assertEqual([t["c"] for t in r["targets"]], [4, 1])
        self.assertTrue(any("截断" in w for w in r.get("warnings", [])))

    def test_y_over_m_gets_warning(self):
        r = run_case("ym_warn", [4, 4], [2, 2], {"M": 5})
        self.assertEqual(r["M"], 8)
        self.assertTrue(any("抬升" in w for w in r.get("warnings", [])))


if __name__ == "__main__":
    unittest.main()
