# -*- coding: utf-8 -*-
import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hq


class HqTest(unittest.TestCase):
    def test_official_count(self):
        hs = hq.all_hqs()
        self.assertEqual(len(hs), 15)
        self.assertEqual(len([h for h in hs if h.get("is_default")]), 5)

    def test_default(self):
        self.assertEqual(hq.default_hq("04苏联")["name"], "布良斯克")
        self.assertEqual(hq.default_hq("03日本")["name"], "特鲁克")

    def test_generic(self):
        h, errs = hq.make_generic("DIY-测试", "通用总部", "GENERIC HQ")
        self.assertEqual(errs, [])
        self.assertTrue(h["code"].startswith("GEN-HQ-"))

    def test_diy_roundtrip(self):
        h, errs = hq.upsert_diy_hq({"code": "TEST", "nation": "DIY-测试", "name": "测试总部",
                                    "en": "TEST HQ", "defense": 20,
                                    "image": "02_卡牌图片库/DIY/总部/_占位图.jpg"})
        self.assertEqual(errs, [])
        self.assertIsNotNone(hq.get_hq("DIY-HQ-TEST"))
        self.assertTrue(hq.delete_diy_hq("DIY-HQ-TEST"))
        self.assertIsNone(hq.get_hq("DIY-HQ-TEST"))


if __name__ == "__main__":
    unittest.main()
