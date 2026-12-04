# -*- coding: utf-8 -*-
"""P6 概率引擎自检：F1–F19 自检用例 + F20/F21/F30 + 扩展模式。"""
import math
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "backend"))

import analysis  # noqa: E402


class AnalysisEngineTest(unittest.TestCase):
    def test_case_a_matches_spec(self):
        m = analysis.core_for_hand(12, 4, [4], [2], 4, 0, 1, 0)
        self.assertEqual(m["Z_D"], 7)
        self.assertAlmostEqual(m["E_D"], 1.561543, 6)
        self.assertAlmostEqual(m["S"][1], 0.762424, 6)
        self.assertAlmostEqual(m["S"][4], 0.951148, 6)
        self.assertAlmostEqual(m["S"][7], 1.0, 9)
        self.assertAlmostEqual(m["E_Zs"], 4.561543, 6)
        self.assertAlmostEqual(m["sigma"], 1.200538, 6)
        self.assertAlmostEqual(m["CV"], 0.768815, 6)
        self.assertAlmostEqual(m["CTE"], 4.076923, 6)
        # F20: E[Z_s] = E[D] + H - 1（k=1,b=0,先手）
        self.assertAlmostEqual(m["E_Zs"], m["E_D"] + 4 - 1, 9)
        self.assertAlmostEqual(sum(m["f"][1:]), 1.0, 9)

    def test_case_b_and_c(self):
        b = analysis.core_for_hand(12, 5, [3, 2], [1, 1], 4, 0, 1, 0)
        self.assertEqual(b["Z_D"], 8)
        self.assertAlmostEqual(b["E_D"], 1.803318, 6)
        self.assertAlmostEqual(b["S"][4], 0.910741, 6)
        c = analysis.core_for_hand(15, 7, [4, 3], [2, 1], 5, 0, 1, 0)
        self.assertEqual(c["Z_D"], 9)
        self.assertAlmostEqual(c["E_D"], 2.081913, 6)
        self.assertAlmostEqual(c["S"][4], 0.877862, 6)

    def test_compute_and_extensions(self):
        deck = {
            "cards": [
                {"cardId": "a", "count": 4, "card": {"name": "A"}},
                {"cardId": "b", "count": 2, "card": {"name": "B"}},
                {"cardId": "c", "count": 2, "card": {"name": "C"}},
            ],
            "counts": {"a": 4, "b": 2, "c": 2, "x": 4},
            "hqCode": "hq",
            "validation": {"totalWithHq": 13},
        }
        params = {
            "targets": [{"cardId": "a", "c": 1}, {"cardId": "b", "c": 1}],
            "x_s": 4, "h_s": 4, "M": 13, "k": 1, "b": 0, "q": 0.9, "tstar": 4,
            "retrievalEnabled": True, "ts": 3, "j": 0,
            "routesEnabled": True, "routes": [[1, 1], [1, 0]],
        }
        out = analysis.compute(deck, params)
        self.assertTrue(out["ok"])
        self.assertEqual(out["M"], 13)
        self.assertEqual(out["n"], 2)
        self.assertEqual(len(out["series"]["first"]["S"]), out["kpi"]["first"]["Z_D"])
        self.assertTrue(all(0 <= x <= 1 for x in out["series"]["first"]["S"]))
        self.assertEqual(len(out["strategies"]["first"]), 3)
        self.assertIn("retrieval", out)
        self.assertTrue(out["retrieval"]["enabled"])
        self.assertIsNotNone(out["routes"])
        self.assertEqual(out["routes"]["C_ref"], 1)
        self.assertFalse(out["warnings"])

    def test_variable_speed_and_no_targets(self):
        m = analysis.core_for_hand(12, 5, [3, 2], [1, 1], 4, 0, 2, 1)
        self.assertGreater(m["E_D"], 0)
        self.assertAlmostEqual(sum(m["f"][1:]), 1.0, 9)
        out = analysis.compute({"cards": [], "counts": {}, "hqCode": None}, {"targets": []})
        self.assertFalse(out["ok"])
        self.assertEqual(out["code"], "no_targets")


    def test_window_bounds_and_k_gt1_warning(self):
        m = analysis.core_for_hand(11, 6, [4, 2], [1, 1], 4, 0, 3, 5, t1=20, t2=25)
        self.assertGreaterEqual(m["window_prob"], 0.0)
        deck = {
            "cards": [
                {"cardId": "a", "count": 4, "card": {"name": "A"}},
                {"cardId": "b", "count": 2, "card": {"name": "B"}},
            ],
            "counts": {"a": 4, "b": 2, "x": 5}, "hqCode": "hq",
            "validation": {"totalWithHq": 12},
        }
        out = analysis.compute(deck, {"targets": [{"cardId": "a", "c": 1}, {"cardId": "b", "c": 1}],
                                      "M": 11, "x_s": 4, "h_s": 4, "k": 3, "b": 5, "t1": 20, "t2": 25})
        self.assertTrue(out["ok"])
        self.assertEqual(out["warnings"], [])

    def test_target_limits_and_clamp(self):
        # c_i 定义域 1≤c_i≤y_i：超出按公式截断（不报错）
        deck = {"cards": [{"cardId": "a", "count": 2, "card": {"name": "A"}}],
                "counts": {"a": 2}, "hqCode": "hq", "validation": {"totalWithHq": 3}}
        out = analysis.compute(deck, {"targets": [{"cardId": "a", "c": 9}], "M": 3, "x_s": 4, "h_s": 4})
        self.assertTrue(out["ok"])
        self.assertEqual(out["cs"], [2])
        # n 无上限（2026-12-04 需求方修订，原 n≤4 拒绝已移除）：5 种目标牌正常计算
        deck5 = {"cards": [{"cardId": "k%d" % i, "count": 2, "card": {"name": "K%d" % i}} for i in range(5)],
                 "counts": {"k%d" % i: 2 for i in range(5)}, "hqCode": "hq",
                 "validation": {"totalWithHq": 11}}
        five = analysis.compute(deck5, {"targets": [{"cardId": "k%d" % i, "c": 1} for i in range(5)]})
        self.assertTrue(five["ok"])
        self.assertEqual(len(five["targets"]), 5)

if __name__ == "__main__":
    unittest.main()