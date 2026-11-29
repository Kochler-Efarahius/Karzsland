# -*- coding: utf-8 -*-
"""user.db 建库 / 迁移 / 设置 / 备份（临时目录隔离）。"""
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "backend"))

import store  # noqa: E402
from support import TempStore  # noqa: E402


class StoreTest(unittest.TestCase):
    def setUp(self):
        self.ctx = TempStore().__enter__()

    def tearDown(self):
        self.ctx.__exit__(None, None, None)

    def test_schema_ready(self):
        health = store.health()
        self.assertTrue(health["exists"])
        self.assertGreaterEqual(health["version"], 1)
        for table in ("settings", "decks", "deck_cards", "boards", "board_links",
                      "board_assets", "analysis_states", "diy_cards", "diy_codes",
                      "diy_versions", "diy_nations", "diy_keywords", "diy_packs", "trash"):
            self.assertIn(table, health["tables"], table)
        self.assertIn("backup", health)

    def test_settings_roundtrip(self):
        key = "test:probe"
        store.put_settings({key: {"a": 1, "b": "中文"}})
        self.assertEqual(store.get_settings().get(key), {"a": 1, "b": "中文"})
        store.delete_settings([key])
        self.assertIsNone(store.get_settings().get(key))

    def test_backup_daily_and_manual(self):
        path = store.backup_now()
        self.assertTrue(Path(path).exists())
        self.assertTrue(Path(path).name.startswith("backup-"))
        daily = store.backup_daily()
        self.assertTrue(daily and Path(daily).exists())
        self.assertTrue(Path(daily).name.startswith("user-"))
        health = store.health()
        self.assertGreaterEqual(health["backup"]["dailyCount"], 1)
        self.assertGreaterEqual(health["backup"]["manualCount"], 1)

    def test_backup_atomic_and_valid(self):
        path = store.backup_now()
        self.assertFalse(Path(path + ".tmp").exists())
        self.assertFalse(Path(path + "-wal").exists())
        self.assertFalse(Path(path + "-shm").exists())
        import sqlite3
        conn = sqlite3.connect(path)
        try:
            # 迁移条数应等于当前 SCHEMA_VERSION（v2 起不再固定为 1）
            self.assertEqual(conn.execute("SELECT COUNT(*) FROM schema_migrations").fetchone()[0], store.SCHEMA_VERSION)
        finally:
            conn.close()


if __name__ == "__main__":
    unittest.main()