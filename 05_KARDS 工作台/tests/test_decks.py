# -*- coding: utf-8 -*-
"""P4 卡组后端：默认命名、校验、代码往返、克隆/回收站、导出图片、HQ、卡图裁切。"""
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import cards  # noqa: E402
import deck_image  # noqa: E402
import decks  # noqa: E402
import hqs  # noqa: E402
from support import TempStore  # noqa: E402


class DeckBackendTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def setUp(self):
        # 每个用例从空库开始
        import store
        with store.transaction() as conn:
            conn.execute("DELETE FROM deck_cards")
            conn.execute("DELETE FROM decks")
            conn.execute("DELETE FROM trash")

    def test_create_defaults_and_name_sequence(self):
        a = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        self.assertEqual(a["name"], "苏联卡组 1")
        self.assertEqual(a["hqName"], "布良斯克")
        b = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "02英国"})
        self.assertEqual(b["name"], "苏联卡组 2")

    def test_reject_invalid_nations(self):
        with self.assertRaises(ValueError):
            decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "04苏联"})
        with self.assertRaises(ValueError):
            decks.create_deck({"mode": "official", "mainNation": "99未知", "allyNation": "05美国"})

    def test_save_cards_and_validation(self):
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        saved = decks.save_deck(deck["id"], {"cards": [{"cardId": "war_production", "count": 4}]})
        self.assertEqual(saved["counts"]["war_production"], 4)
        self.assertTrue(any("39" in e for e in saved["validation"]["errors"]))
        patched = decks.patch_cards(deck["id"], {"cardId": "war_production", "delta": -1})
        self.assertEqual(patched["counts"]["war_production"], 3)
        zero = decks.patch_cards(deck["id"], {"cardId": "war_production", "delta": -3})
        self.assertNotIn("war_production", zero["counts"])

    def test_code_roundtrip_import(self):
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        deck = decks.save_deck(deck["id"], {"cards": [{"cardId": "war_production", "count": 4}]})
        exported = decks.export_deck(deck["id"], "code")
        self.assertTrue(exported["content"].startswith("%%45|"))
        result = decks.import_deck(exported["content"])
        self.assertTrue(result["ok"])
        self.assertEqual(result["deck"]["counts"], {"war_production": 4})
        bad = decks.import_deck("这不是卡组代码")
        self.assertFalse(bad["ok"])
        self.assertTrue(bad["errors"])

    def test_clone_highlight_and_delete_restore(self):
        deck = decks.create_deck({"mode": "official", "mainNation": "01德国", "allyNation": "02英国"})
        decks.save_deck(deck["id"], {"cards": [{"cardId": "war_production", "count": 1}], "highlighted": True})
        clone = decks.clone_deck(deck["id"])
        self.assertNotEqual(clone["id"], deck["id"])
        self.assertEqual(clone["counts"]["war_production"], 1)
        self.assertIn("德国卡组", clone["name"])
        self.assertTrue(decks.soft_delete(deck["id"])["ok"])
        self.assertIsNone(decks.get_deck(deck["id"]))
        self.assertEqual(decks.list_trash()["total"], 1)
        restored = decks.restore_deck(deck["id"])
        self.assertIsNotNone(restored)
        self.assertEqual(decks.list_trash()["total"], 0)

    def test_list_filters(self):
        decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        decks.create_deck({"mode": "official", "mainNation": "01德国", "allyNation": "02英国", "name": "装甲测试"})
        data = decks.list_decks({"main": ["04苏联"]})
        self.assertEqual(data["total"], 1)
        data = decks.list_decks({"q": ["装甲"]})
        self.assertEqual(data["total"], 1)

    def test_export_text_and_image(self):
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国"})
        deck = decks.save_deck(deck["id"], {"cards": [{"cardId": "war_production", "count": 2}]})
        text = decks.export_deck(deck["id"], "text")
        self.assertIn("Major power", text["content"])
        png = deck_image.render(deck)
        self.assertTrue(png.startswith(b"\x89PNG"))
        from PIL import Image
        import io
        image = Image.open(io.BytesIO(png))
        self.assertEqual(image.size, (1620, 974))

    def test_hqs(self):
        items = hqs.list_hqs("04苏联")
        self.assertEqual(len(items), 3)
        self.assertEqual(hqs.default_hq("04苏联")["name"], "布良斯克")

    def test_art_crop_and_missing(self):
        path = cards.art_crop("war_production")
        self.assertIsNotNone(path)
        self.assertTrue(Path(path).exists())
        self.assertIsNone(cards.art_crop("__no_such_card__"))


    def test_pool_filter_and_inverse(self):
        active = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国", "name": "现役测试"})
        reserve = decks.create_deck({"mode": "official", "mainNation": "01德国", "allyNation": "02英国", "name": "预备测试"})
        decks.save_deck(active["id"], {"cards": [{"cardId": "kv1_1939", "count": 1}]})
        decks.save_deck(reserve["id"], {"cards": [{"cardId": "war_production", "count": 1}]})
        data = decks.list_decks({"pool": ["活跃"]})
        self.assertEqual([x["name"] for x in data["items"]], ["现役测试"])
        data = decks.list_decks({"pool": ["预备"]})
        self.assertEqual([x["name"] for x in data["items"]], ["预备测试"])
        data = decks.list_decks({"pool": ["预备"], "inverse": ["1"]})
        self.assertEqual([x["name"] for x in data["items"]], ["现役测试"])

if __name__ == "__main__":
    unittest.main()