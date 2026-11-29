# -*- coding: utf-8 -*-
import os, sys, unittest
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kards_code as kc
import deck as dk

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
SAMPLE = os.path.join(ROOT, "01_卡牌数据库", "卡组", "宇 宙 苏.txt")
CODE = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;"


class DeckToolsTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cards = kc.load_cards()
        with open(SAMPLE, encoding="utf-8") as f:
            cls.text = f.read()
        cls.deck = kc.parse_text(cls.text, cls.cards)

    def test_example_parse(self):
        self.assertEqual(self.deck["mainNation"], "04苏联")
        self.assertEqual(self.deck["allyNation"], "05美国")
        self.assertEqual(self.deck["hq"]["name"], "布良斯克")
        self.assertEqual(sum(self.deck["counts"].values()), 39)
        self.assertEqual(self.deck["errors"], [])

    def test_code_roundtrip(self):
        code, err = kc.build_code(self.deck, self.cards)
        self.assertEqual(err, [])
        self.assertEqual(code, CODE)

    def test_validate_example(self):
        r = dk.validate(self.deck, self.cards)
        self.assertEqual(r["errors"], [])
        self.assertEqual(r["allyCount"], 12)
        self.assertEqual(r["hq"]["name"], "布良斯克")

    def test_total_40_invalid(self):
        bad = {"mainNation": self.deck["mainNation"], "allyNation": self.deck["allyNation"],
               "hq": self.deck["hq"], "counts": dict(self.deck["counts"])}
        bad["counts"]["asw_patrol"] = 4
        r = dk.validate(bad, self.cards)
        self.assertTrue(any("40" in e or "39" in e for e in r["errors"]))

    def test_code_only(self):
        code_data, err = kc.parse_code(CODE, self.cards)
        self.assertEqual(err, [])
        self.assertEqual(sum(code_data["counts"].values()), 39)


if __name__ == "__main__":
    unittest.main()