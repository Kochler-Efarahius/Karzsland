# -*- coding: utf-8 -*-
"""卡组库压缩包（方案 §10.2）：导出/导入往返、同名改名、DIY 跳过、坏包、HTTP 两端点。"""
import base64
import json
import sys
import threading
import unittest
import urllib.error
import urllib.request
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import decks  # noqa: E402
import packs  # noqa: E402
import server  # noqa: E402
import store  # noqa: E402
from support import TempStore  # noqa: E402


class PackTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def setUp(self):
        with store.transaction() as conn:
            conn.execute("DELETE FROM deck_cards")
            conn.execute("DELETE FROM decks")
            conn.execute("DELETE FROM trash")

    # ---------- helpers ----------
    def _deck(self, name=None, main="04苏联", ally="05美国", mode="official", cards=None):
        payload = {"mode": mode, "mainNation": main, "allyNation": ally}
        if name:
            payload["name"] = name
        deck = decks.create_deck(payload)
        if cards:
            deck = decks.save_deck(deck["id"], {"cards": [{"cardId": c, "count": n} for c, n in cards.items()]})
        return deck

    def _zip_names(self, raw):
        with zipfile.ZipFile(__import__("io").BytesIO(raw)) as z:
            return set(z.namelist())

    # ---------- 导出 / 导入 ----------
    def test_export_import_roundtrip(self):
        deck = self._deck(name="测试苏美", cards={"war_production": 4})
        decks.save_deck(deck["id"], {"highlighted": True, "mainCap": 30, "allyCap": 10})
        raw = packs.export_zip()
        self.assertTrue(raw.startswith(b"PK"))
        self.assertTrue({"manifest.json", "decks.json", "README.md"} <= self._zip_names(raw))

        with zipfile.ZipFile(__import__("io").BytesIO(raw)) as z:
            manifest = json.loads(z.read("manifest.json").decode("utf-8"))
            entries = json.loads(z.read("decks.json").decode("utf-8"))
        self.assertEqual(manifest["kind"], "decks")
        self.assertEqual(manifest["count"], 1)
        self.assertEqual(len(entries), 1)
        self.assertTrue(entries[0]["code"].startswith("%%45|"))
        self.assertTrue(entries[0]["highlighted"])

        # 模拟「拿到别的库导入」：清空本库再导入，名字应原样保留
        with store.transaction() as conn:
            conn.execute("DELETE FROM deck_cards")
            conn.execute("DELETE FROM decks")

        result = packs.import_zip(raw)
        self.assertTrue(result["ok"])
        self.assertEqual(result["imported"], 1)
        self.assertEqual(result["skipped"], [])
        imported = decks.get_deck(result["decks"][0]["id"])
        self.assertEqual(imported["counts"], {"war_production": 4})
        self.assertEqual(imported["highlighted"], True)
        self.assertEqual(imported["mainCap"], 30)
        self.assertEqual(imported["name"], "测试苏美")

    def test_duplicate_name_is_bumped(self):
        self._deck(name="同名卡组", cards={"war_production": 2})
        raw = packs.export_zip()
        packs.import_zip(raw)
        second = packs.import_zip(raw)
        self.assertEqual(second["imported"], 1)
        names = [d["name"] for d in decks.list_decks({})["items"]]
        self.assertIn("同名卡组", names)
        self.assertIn("同名卡组 (2)", names)

    def test_diy_deck_is_skipped(self):
        self._deck(name="官方卡组", cards={"war_production": 1})
        self._deck(name="DIY 卡组", mode="diy", cards={"war_production": 1})
        raw = packs.export_zip()
        with zipfile.ZipFile(__import__("io").BytesIO(raw)) as z:
            entries = json.loads(z.read("decks.json").decode("utf-8"))
            manifest = json.loads(z.read("manifest.json").decode("utf-8"))
        self.assertEqual(len(entries), 1)
        self.assertEqual(entries[0]["name"], "官方卡组")
        self.assertEqual(len(manifest["skipped"]), 1)
        self.assertIn("DIY", manifest["skipped"][0]["reason"])

    def test_import_rejects_bad_zip(self):
        with self.assertRaises(ValueError):
            packs.import_zip(b"not a zip")
        import io
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr("manifest.json", "{}")
        with self.assertRaises(ValueError):
            packs.import_zip(buf.getvalue())

    def test_import_skips_entries_without_code(self):
        import io
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr("decks.json", json.dumps([{"name": "空"}, {"name": "DIY", "code": "%%45|aa|DIY|aa"}]))
        result = packs.import_zip(buf.getvalue())
        self.assertEqual(result["imported"], 0)
        self.assertEqual(len(result["skipped"]), 2)

    def test_images_are_optional(self):
        deck = self._deck(name="带图", cards={"war_production": 1})
        raw_no = packs.export_zip()
        raw_yes = packs.export_zip(include_images=True)
        self.assertFalse(any(n.startswith("images/") for n in self._zip_names(raw_no)))
        with zipfile.ZipFile(__import__("io").BytesIO(raw_yes)) as z:
            images = [n for n in z.namelist() if n.startswith("images/")]
        self.assertEqual(len(images), 1)
        self.assertTrue(images[0].endswith(".png"))
        self.assertIsNotNone(decks.get_deck(deck["id"]))


class PackApiTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()
        cls.httpd = server.create_server(0)
        cls.port = cls.httpd.server_address[1]
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()
        cls.ctx.__exit__(None, None, None)

    def _request(self, path, method="GET", body=None):
        data = None
        headers = {"Connection": "close"}
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request("http://127.0.0.1:%d%s" % (self.port, path),
                                     data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=10) as resp:
                return resp.status, resp.headers, resp.read()
        except urllib.error.HTTPError as exc:
            return exc.code, exc.headers, exc.read()

    def test_export_then_import_over_http(self):
        with store.transaction() as conn:
            conn.execute("DELETE FROM deck_cards")
            conn.execute("DELETE FROM decks")
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国",
                                  "name": "HTTP 卡组"})
        decks.save_deck(deck["id"], {"cards": [{"cardId": "war_production", "count": 3}]})

        status, headers, raw = self._request("/api/export/decks")
        self.assertEqual(status, 200)
        self.assertIn("zip", headers.get("Content-Type", ""))
        self.assertIn("kards-decks-", headers.get("Content-Disposition", ""))
        self.assertTrue(raw.startswith(b"PK"))

        payload = {"data": base64.b64encode(raw).decode()}
        status, _, body = self._request("/api/import/decks", "POST", payload)
        self.assertEqual(status, 200)
        data = json.loads(body.decode("utf-8"))
        self.assertTrue(data["ok"])
        self.assertEqual(data["imported"], 1)

        status, _, body = self._request("/api/import/decks", "POST", {"data": "不是base64"})
        self.assertEqual(status, 400)
        self.assertIn("error", json.loads(body.decode("utf-8")))


if __name__ == "__main__":
    unittest.main()
