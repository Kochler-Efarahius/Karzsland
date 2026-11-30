# -*- coding: utf-8 -*-
"""P8 数据维护：备份列表/创建/恢复、统一回收站。"""
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import decks  # noqa: E402
import locations as loc  # noqa: E402
import maintenance  # noqa: E402
from support import TempStore  # noqa: E402


class MaintenanceTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.ctx = TempStore().__enter__()

    @classmethod
    def tearDownClass(cls):
        cls.ctx.__exit__(None, None, None)

    def test_backup_create_and_list(self):
        data = maintenance.create_backup()
        self.assertTrue(data["ok"])
        self.assertTrue(data["backup"]["name"].startswith("backup-"))
        items = maintenance.list_backups()["items"]
        self.assertTrue(any(x["name"] == data["backup"]["name"] for x in items))
        info = maintenance.data_info()
        self.assertGreater(info["userDb"]["size"], 0)
        self.assertGreaterEqual(info["backups"]["count"], 1)
        # 手动备份包含图片目录；恢复时加性写回
        probe = loc.USER_IMAGES / "backup-probe" / "a.txt"
        probe.parent.mkdir(parents=True, exist_ok=True)
        probe.write_text("img", encoding="utf-8")
        data = maintenance.create_backup()
        self.assertTrue(data["backup"]["images"])
        self.assertGreater(data["backup"]["imagesSize"], 0)
        probe.unlink()
        restored = maintenance.restore_backup(data["backup"]["name"])
        self.assertEqual(restored["imagesRestored"], 1)
        self.assertTrue(probe.exists())
        probe.unlink()

    def test_trash_deck_restore_and_purge(self):
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国", "name": "回收站测试"})
        did = deck["id"]
        self.assertIsNotNone(decks.soft_delete(did))
        trash = maintenance.list_trash()
        self.assertTrue(any(x["type"] == "deck" and x["id"] == did for x in trash["items"]))
        restored = maintenance.restore_trash("deck", did)
        self.assertTrue(restored["ok"])
        self.assertIsNotNone(decks.get_deck(did))
        decks.soft_delete(did)
        purged = maintenance.purge_trash("deck", did)
        self.assertTrue(purged["ok"])
        self.assertIsNone(decks.get_deck(did))


    def test_restore_backup(self):
        backup = maintenance.create_backup()
        name = backup["backup"]["name"]
        deck = decks.create_deck({"mode": "official", "mainNation": "04苏联", "allyNation": "05美国", "name": "恢复前新建"})
        self.assertIsNotNone(decks.get_deck(deck["id"]))
        result = maintenance.restore_backup(name)
        self.assertTrue(result["ok"])
        self.assertIsNone(decks.get_deck(deck["id"]))
        self.assertTrue(result["safety"].startswith("backup-"))

if __name__ == "__main__":
    unittest.main()