# -*- coding: utf-8 -*-
"""T23 子进程池：池内 compute 与同步一致、空闲取消返回 False、在途任务可取消。"""
import threading
import time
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

    def test_cancel_inflight_task(self):
        deck = make_deck([2] * 9)  # n=9/y2 秒级耗时，足够捕获在途窗口
        params = make_params(9)
        worker = analysis_pool.AnalysisWorker()
        try:
            box = {}

            def job():
                try:
                    box["r"] = worker.compute(deck, params)
                except Exception as exc:  # noqa: BLE001 - 断言异常类型
                    box["r"] = exc

            th = threading.Thread(target=job)
            th.start()
            deadline = time.time() + 15
            while time.time() < deadline and not worker._busy:
                time.sleep(0.05)
            self.assertTrue(worker._busy, "任务未进入在途状态")
            self.assertTrue(worker.cancel())
            th.join(timeout=20)
            r = box.get("r")
            self.assertIsInstance(r, analysis_pool.AnalysisCancelled)
            # 取消后池可继续使用
            again = worker.compute(make_deck([2, 2]), make_params(2))
            self.assertTrue(again.get("ok"))
        except analysis_pool.AnalysisUnavailable:
            self.skipTest("子进程在本环境不可用")


if __name__ == "__main__":
    unittest.main()
