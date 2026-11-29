# -*- coding: utf-8 -*-
"""P7 DIY：导入码、CRUD、图片、zip 导入导出。"""
import base64
import io
import re
import sys
import unittest
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import diy  # noqa: E402
import locations as loc  # noqa: E402
from support import TempStore  # noqa: E402

PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
    "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
)


class DiyTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def test_code_format_and_unique(self):
        a = diy.next_code()
        b = diy.next_code()
        self.assertEqual(len(a), 16)
        self.assertRegex(a, r"^[0-9A-Z]{16}$")
        self.assertNotEqual(a, b)

    def test_crud_image_and_zip(self):
        data_url = "data:image/png;base64," + base64.b64encode(PNG).decode()
        card = diy.save_card({
            "name": "P7 测试卡", "template": "unit", "type": "坦克单位", "nation": "04苏联",
            "cost": 5, "attack": 4, "defense": 5, "rarity": "精英", "series": "基础",
            "text": "闪击。", "keywords": ["闪击"], "image": data_url,
        })
        self.assertEqual(len(card["id"]), 16)
        self.assertEqual(card["name"], "P7 测试卡")
        self.assertTrue(card["image"].startswith("/user-images/diy/"))
        self.assertEqual(diy.get_card(card["id"])["keywords"], ["闪击"])
        items = diy.list_cards()
        self.assertTrue(any(x["id"] == card["id"] for x in items))
        raw = diy.export_zip()
        z = zipfile.ZipFile(io.BytesIO(raw))
        self.assertIn("cards.json", z.namelist())
        self.assertIn("manifest.json", z.namelist())
        self.assertTrue(any(n.startswith("images/") for n in z.namelist()))
        imported = diy.import_zip(raw)
        self.assertTrue(imported["ok"])
        self.assertGreaterEqual(imported["imported"], 1)
        self.assertNotEqual(list(imported["mapping"].values())[0], card["id"])
        self.assertTrue(diy.delete_card(card["id"])["ok"])
        self.assertIsNone(diy.get_card(card["id"]))

    def test_hq_and_validation(self):
        card = diy.save_card({
            "name": "P7 总部", "template": "location", "type": "指令", "nation": "05美国",
            "hqDefense": 22, "rarity": "特殊", "series": "基础",
        })
        self.assertEqual(card["template"], "location")
        self.assertEqual(card["hqDefense"], 22)
        with self.assertRaises(ValueError):
            diy.save_card({"name": ""})
        with self.assertRaises(ValueError):
            diy.save_card({"name": "x", "template": "bad"})
        diy.delete_card(card["id"])


if __name__ == "__main__":
    unittest.main()
