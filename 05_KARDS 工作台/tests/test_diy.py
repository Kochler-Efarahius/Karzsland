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


class DiyImportTest(unittest.TestCase):
    """导入的两种主路径：换机（目标库为空）与重入（码冲突）。"""

    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def _wipe(self):
        for item in diy.list_cards():
            diy.delete_card(item["id"])
        from support import store  # noqa: F401  （TempStore 已重定向）
        import store as store_mod
        with store_mod.transaction() as conn:
            conn.execute("DELETE FROM diy_versions")
            conn.execute("DELETE FROM diy_codes")
            conn.execute("DELETE FROM diy_cards")

    def test_import_into_empty_library_keeps_codes(self):
        self._wipe()
        a = diy.save_card({"name": "迁移卡A", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        b = diy.save_card({"name": "迁移卡B", "template": "order", "type": "指令", "nation": "03日本", "cost": 2})
        raw = diy.export_zip()
        self._wipe()
        self.assertEqual(len(diy.list_cards()), 0)
        res = diy.import_zip(raw)
        self.assertEqual(res["imported"], 2, res)
        ids = {c["id"] for c in diy.list_cards()}
        self.assertIn(a["id"], ids)
        self.assertIn(b["id"], ids)
        self.assertEqual(res["mapping"].get(a["id"]), a["id"])

    def test_import_conflict_reissues_code(self):
        self._wipe()
        a = diy.save_card({"name": "冲突卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        raw = diy.export_zip()
        res = diy.import_zip(raw)
        self.assertEqual(res["imported"], 1, res)
        self.assertIn(a["id"], res["mapping"])
        self.assertNotEqual(res["mapping"][a["id"]], a["id"])
        self.assertIn(a["id"], res["reasons"])   # reasons 以「旧码」为键

    def test_thumb_saved_and_reported(self):
        png = bytes.fromhex(
            "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
            "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
        )
        self._wipe()
        card = diy.save_card({"name": "缩略卡", "thumb": "data:image/png;base64," + base64.b64encode(png).decode()})
        self.assertTrue(card["thumb"].startswith("/user-images/diy/"))
        self.assertTrue((loc.USER_IMAGES / "diy" / (card["id"] + "_thumb.png")).exists())


if __name__ == "__main__":
    unittest.main()
