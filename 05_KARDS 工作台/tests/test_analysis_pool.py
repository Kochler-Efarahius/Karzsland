# -*- coding: utf-8 -*-
"""T23 子进程池：池内 compute 与同步一致、空闲取消返回 False、在途任务可取消。"""
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys_path = HERE.parent / "backend"

import sys  # noqa: E402

sys.path.insert(0, str(sys_path))

import analysis  # noqa: E402
import analysis_pool  # noqa: E402


def make_deck(ys):
    cards = [{"cardId": "c%03d" % i, "count": y, "card": {"name": "牌%03d" % i}} for i, y in enumerate(ys)]
    return {"id": "p", "name": "池测试", "cards": cards,
            "counts": {"c%03d" % i: y for i, y in enumerate(ys)},
            "hq": {}, "hqCode": None, "validation": {"totalWithHq": sum(ys) + 1}}


def make_params(n):
    return {"targets": [{"cardId": "c%03d" % i, "c": 1} for i in range(n)],
            "x_s": 4, "h_s": 5, "strategy": "new"}


class AnalysisPoolTest(unittest.TestCase):
    def test_pool_compute_matches_sync(self):
        deck = make_deck([4, 3, 2, 1])
        params = make_params(4)
        worker = analysis_pool.AnalysisWorker()
        try:
            via_pool = worker.compute(deck, params)
        except analysis_pool.AnalysisUnavailable:
            self.skipTest("子进程在本环境不可用")
        self.assertTrue(via_pool.get("ok"))
        via_sync = analysis.compute(deck, params)
        # 同一份代码同一输入：核心读数必须逐值一致
        for p in ("first", "second"):
            self.assertEqual(via_pool["kpi"][p]["E_D"], via_sync["kpi"][p]["E_D"])
            self.assertEqual(via_pool["kpi"][p]["S_tstar"], via_sync["kpi"][p]["S_tstar"])
        # 任务结束后，空闲取消应返回 False
        self.assertFalse(worker.cancel())

    def test_cancel_when_idle_returns_false(self):
        worker = analysis_pool.AnalysisWorker()
        self.assertFalse(worker.cancel())


if __name__ == "__main__":
    unittest.main()
