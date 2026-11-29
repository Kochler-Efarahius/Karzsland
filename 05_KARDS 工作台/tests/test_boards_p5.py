# -*- coding: utf-8 -*-
"""P5 白板后端：画布数据保存/读取、图片素材上传/去重/删除。"""
import base64
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import boards  # noqa: E402
import locations as loc  # noqa: E402
from support import TempStore  # noqa: E402

PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
    "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
)
DATA_URL = "data:image/png;base64," + base64.b64encode(PNG).decode()


class BoardP5Test(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def test_save_and_load_canvas_data(self):
        created = boards.create_board(title="P5 数据测试")
        bid = created["board"]["id"]
        data = {"version": "5.3.0", "objects": [{"type": "rect", "left": 10, "top": 20, "kind": "shape"}]}
        saved = boards.save_board(bid, {"data": data})
        self.assertIsNotNone(saved)
        self.assertEqual(saved["data"]["objects"][0]["kind"], "shape")
        loaded = boards.get_board(bid)
        self.assertEqual(len(loaded["data"]["objects"]), 1)

    def test_titles_validation(self):
        created = boards.create_board(title="P5 标题测试")
        bid = created["board"]["id"]
        with self.assertRaises(ValueError):
            boards.save_board(bid, {"title": ""})
        saved = boards.save_board(bid, {"title": "新标题"})
        self.assertEqual(saved["title"], "新标题")

    def test_image_upload_dedupe_and_delete(self):
        created = boards.create_board(title="P5 图片测试")
        bid = created["board"]["id"]
        first = boards.upload_asset(bid, {"filename": "a.png", "mime": "image/png", "data": DATA_URL})
        self.assertIsNotNone(first)
        path = first["asset"]["url"]
        self.assertTrue(path.startswith("/user-images/" + bid + "/"))
        self.assertTrue((loc.USER_IMAGES / bid / path.rsplit("/", 1)[1]).exists())
        second = boards.upload_asset(bid, {"filename": "b.png", "data": DATA_URL})
        self.assertEqual(first["asset"]["id"], second["asset"]["id"])
        self.assertEqual(len(boards.get_board(bid)["imageAssets"]), 1)
        deleted = boards.delete_asset(bid, first["asset"]["id"])
        self.assertTrue(deleted["ok"])
        self.assertEqual(len(boards.get_board(bid)["imageAssets"]), 0)
        self.assertFalse((loc.USER_IMAGES / bid / path.rsplit("/", 1)[1]).exists())

    def test_invalid_image(self):
        created = boards.create_board(title="P5 非法图片")
        bid = created["board"]["id"]
        with self.assertRaises(ValueError):
            boards.upload_asset(bid, {"filename": "x.txt", "data": "data:text/plain;base64,aGVsbG8="})


if __name__ == "__main__":
    unittest.main()
