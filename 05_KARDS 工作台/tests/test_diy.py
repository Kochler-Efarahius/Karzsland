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

    def test_suffix_increment_stays_base36(self):
        # 复现：兜底递增（diy.py 的冲突后 24 次随机全撞分支）旧实现用 format(n,"04X")
        # 十六进制输出，解析却按 36 进制——含 G-Z 的后缀（如 "ZZ9Z"）会产出 6 位
        # 十六进制，拼出 22 位码，破坏 16 位契约。修复后统一 base36 输出。
        for s in ("ZZ9Z", "ZZZZ", "00YG", "0MFC"):
            n = int(s, 36)
            out = diy._base36(n)
            self.assertEqual(len(out), 4, s)
            self.assertRegex(out, r"^[0-9A-Z]{4}$")
            self.assertEqual(int(out, 36), n)
        self.assertEqual(diy._base36(0), "0000")
        self.assertEqual(diy._base36(9), "0009")
        self.assertEqual(diy._base36(35), "000Z")
        self.assertEqual(diy._base36(36), "0010")
        self.assertEqual(diy._base36(int("ZZ9Z", 36) + 1), "ZZA0")
        self.assertEqual(diy._base36(36 ** 4 - 1), "ZZZZ")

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
        raw = diy.export_zip()
        self._wipe()
        res = diy.import_zip(raw)
        self.assertEqual(res["imported"], 1)
        got = diy.list_cards()[0]
        self.assertTrue(got["thumb"], got)
        self.assertTrue((loc.USER_IMAGES / "diy" / (got["id"] + "_thumb.png")).exists())



class DiyV4Test(unittest.TestCase):
    """v4：新版式字段、模板预设、旧 v0 快照回滚。"""

    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def _wipe(self):
        from support import store  # noqa: F401
        import store as store_mod
        with store_mod.transaction() as conn:
            conn.execute("DELETE FROM diy_versions")
            conn.execute("DELETE FROM diy_codes")
            conn.execute("DELETE FROM diy_templates")
            conn.execute("DELETE FROM diy_cards")

    def test_v4_fields_roundtrip(self):
        self._wipe()
        card = diy.save_card({
            "name": "V4 卡", "template": "unit", "type": "坦克单位", "nation": "04苏联",
            "cost": 5, "symbolHeight": -20, "overallHeight": 10,
            "nameSize": 80, "nameColor": "light", "nameDday": False, "nameLatinOffset": 3,
            "textSize": 64, "textCustom": True, "textOffset": 8, "textLatinOffset": 5,
            "keywordHeight": 4, "costOffset": 2, "actionOffset": 3, "statOffset": 4,
            "showCountry": False, "countryScale": 1.2, "countryOffsetX": 5, "countryOffsetY": 6,
            "showCategory": False, "categoryScale": 1.3, "categoryOffsetX": 7, "categoryOffsetY": 8,
            "setIconScale": 1.4, "setIconOffsetX": 9, "setIconOffsetY": 10,
            "barShow": True, "barRgb": "1,2,3",
            "showFooter": True, "footerText": "作者", "footerSize": 18,
            "footerOffsetX": 11, "footerOffsetY": 12,
        })
        self.assertEqual(card["layoutVersion"], 2)
        self.assertAlmostEqual(card["nameSize"], 80)
        self.assertEqual(card["nameColor"], "light")
        self.assertFalse(card["nameDday"])
        self.assertTrue(card["textCustom"])
        self.assertFalse(card["showCountry"])
        self.assertTrue(card["barShow"])
        self.assertEqual(card["barRgb"], "1,2,3")
        self.assertTrue(card["showFooter"])
        self.assertEqual(card["footerText"], "作者")
        got = diy.get_card(card["id"])
        self.assertAlmostEqual(got["setIconScale"], 1.4)
        diy.delete_card(card["id"])

    def test_side_images_copy(self):
        self._wipe()
        png = "data:image/png;base64," + base64.b64encode(PNG).decode()
        card = diy.save_card({"name": "侧图卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1, "cornerImage": png, "typeImage": png})
        self.assertTrue(card["cornerImage"].startswith("/user-images/diy/"))
        self.assertTrue(card["typeImage"].startswith("/user-images/diy/"))
        self.assertTrue((loc.USER_IMAGES / card["cornerImage"][len("/user-images/"):]).exists())
        self.assertTrue((loc.USER_IMAGES / card["typeImage"][len("/user-images/"):]).exists())
        diy.delete_card(card["id"])

    def test_templates_and_zip(self):
        self._wipe()
        png = "data:image/png;base64," + base64.b64encode(PNG).decode()
        tpl = diy.save_template({"kind": "corner", "name": "测试角标", "image": png, "offsetX": 5, "offsetY": 6, "scale": 1.5})
        self.assertEqual(tpl["kind"], "corner")
        self.assertTrue(tpl["image"].startswith("/user-images/diy/templates/"))
        raw = diy.export_zip()
        z = zipfile.ZipFile(io.BytesIO(raw))
        self.assertIn("templates.json", z.namelist())
        self.assertIn("template-images/" + tpl["image"].split("/")[-1], z.namelist())
        diy.delete_template(tpl["id"])
        res = diy.import_zip(raw)
        self.assertEqual(res["templatesImported"], 1)
        self.assertEqual(len(diy.list_templates("corner")), 1)
        diy.delete_template(tpl["id"])

    def test_v4_migration_from_v3(self):
        self._wipe()
        card = diy.save_card({"name": "迁移旧卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        import store as store_mod
        with store_mod.transaction() as conn:
            conn.execute("UPDATE diy_cards SET symbol_height=1.5, overall_height=0.8, layout_version=1 WHERE id=?", (card["id"],))
            conn.execute("DELETE FROM schema_migrations WHERE version>=4")
        store_mod._initialized = False
        store_mod.init()
        got = diy.get_card(card["id"])
        self.assertAlmostEqual(got["symbolHeight"], 50)
        self.assertAlmostEqual(got["overallHeight"], 0)
        self.assertAlmostEqual(got["artHeight"], 0.8)
        self.assertEqual(got["layoutVersion"], 2)
        snap = store_mod.one("SELECT * FROM diy_versions WHERE card_id=? AND version=0", (card["id"],))
        self.assertIsNotNone(snap)
        diy.delete_card(card["id"])

    def test_import_old_zip_maps_overall_to_art_height(self):
        import json, zipfile, io
        for schema, overall, expect in ((2, 50, 1.5), (1, 1.5, 1.5)):
            self._wipe()
            manifest = {"schema_version": schema, "kind": "diy"}
            cards = [{"id": "AAAAAAAAAAAAAAAA", "name": "旧包卡", "template": "unit",
                      "type": "步兵单位", "nation": "04苏联", "cost": 1,
                      "overallHeight": overall, "symbolHeight": 0, "layoutVersion": 2}]
            buf = io.BytesIO()
            with zipfile.ZipFile(buf, "w") as z:
                z.writestr("manifest.json", json.dumps(manifest))
                z.writestr("cards.json", json.dumps(cards))
            res = diy.import_zip(buf.getvalue())
            self.assertEqual(res["imported"], 1, res)
            got = diy.list_cards()[0]
            self.assertAlmostEqual(got["artHeight"], expect)
            self.assertAlmostEqual(got["overallHeight"], 0)
            diy.delete_card(got["id"])

    def test_import_schema3_keeps_art_height(self):
        import json, zipfile, io
        self._wipe()
        manifest = {"schema_version": 3, "kind": "diy"}
        cards = [{"id": "BBBBBBBBBBBBBBBB", "name": "新包卡", "template": "unit",
                  "type": "步兵单位", "nation": "04苏联", "cost": 1,
                  "artHeight": 1.5, "overallHeight": 20, "layoutVersion": 2}]
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr("manifest.json", json.dumps(manifest))
            z.writestr("cards.json", json.dumps(cards))
        res = diy.import_zip(buf.getvalue())
        self.assertEqual(res["imported"], 1, res)
        got = diy.list_cards()[0]
        self.assertAlmostEqual(got["artHeight"], 1.5)
        self.assertAlmostEqual(got["overallHeight"], 20)
        diy.delete_card(got["id"])

    def test_revert_v4_snapshot_maps_art_height(self):
        import json
        import store as store_mod
        self._wipe()
        card = diy.save_card({"name": "快照卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        with store_mod.transaction() as conn:
            row = store_mod.one("SELECT * FROM diy_cards WHERE id=?", (card["id"],))
            fields = dict(row)
            fields.pop("art_height", None)
            fields["overall_height"] = 50
            conn.execute(
                "INSERT INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                ("ver-test", card["id"], 2, json.dumps(fields, ensure_ascii=False), "2026-11-30T00:00:00"),
            )
        got = diy.revert_version(card["id"], 2)
        self.assertAlmostEqual(got["artHeight"], 1.5)
        self.assertAlmostEqual(got["overallHeight"], 0)
        diy.delete_card(card["id"])

    def test_revert_v0_baseline_pct_snapshot(self):
        import json
        import store as store_mod
        self._wipe()
        card = diy.save_card({"name": "v0 pct 卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        with store_mod.transaction() as conn:
            row = store_mod.one("SELECT * FROM diy_cards WHERE id=?", (card["id"],))
            fields = dict(row)
            fields.pop("art_height", None)
            fields["layout_version"] = 0
            fields["symbol_height"] = 50
            fields["overall_height"] = 50
            conn.execute(
                "INSERT INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                ("ver-v0-pct", card["id"], 3, json.dumps(fields, ensure_ascii=False), "2026-11-30T00:00:00"),
            )
        got = diy.revert_version(card["id"], 3)
        self.assertAlmostEqual(got["symbolHeight"], 50)
        self.assertAlmostEqual(got["artHeight"], 1.5)
        self.assertAlmostEqual(got["overallHeight"], 0)
        diy.delete_card(card["id"])

    def test_v6_backfill_art_height(self):
        self._wipe()
        card = diy.save_card({"name": "v5 卡", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        import store as store_mod
        with store_mod.transaction() as conn:
            conn.execute("UPDATE diy_cards SET overall_height=50, art_height=1, layout_version=2 WHERE id=?", (card["id"],))
            conn.execute("DELETE FROM schema_migrations WHERE version>=6")
        store_mod._initialized = False
        store_mod.init()
        got = diy.get_card(card["id"])
        self.assertAlmostEqual(got["artHeight"], 1.5)
        self.assertAlmostEqual(got["overallHeight"], 0)
        diy.delete_card(card["id"])

    def test_revert_v0_maps_old_scale(self):
        self._wipe()
        card = diy.save_card({"name": "旧快照", "template": "unit", "type": "步兵单位", "nation": "04苏联", "cost": 1})
        import store as store_mod
        with store_mod.transaction() as conn:
            conn.execute(
                "INSERT INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                (card["id"] + "-v0", card["id"], 0, '{"name":"旧快照","symbol_height":1.5,"overall_height":0.8}', "2026-01-01T00:00:00"),
            )
        got = diy.revert_version(card["id"], 0)
        self.assertAlmostEqual(got["symbolHeight"], 50)
        self.assertAlmostEqual(got["overallHeight"], 0)
        self.assertAlmostEqual(got["artHeight"], 0.8)
        diy.delete_card(card["id"])


if __name__ == "__main__":
    unittest.main()
