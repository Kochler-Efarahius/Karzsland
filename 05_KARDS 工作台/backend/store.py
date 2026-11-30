# -*- coding: utf-8 -*-
"""store.py —— user.db 建库、迁移、事务、每日备份。

原则：官方库只读；所有用户数据只写 data/user.db。
每个连接单独打开（请求线程各自持有），写操作经 transaction() 串行。
"""
import json
import math
import os
import sqlite3
import threading
from contextlib import contextmanager
from datetime import datetime

import locations as loc

SCHEMA_VERSION = 6

_WRITE_LOCK = threading.RLock()
_INIT_LOCK = threading.Lock()
_initialized = False

SCHEMA_SQL = """
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS schema_migrations (
  version INTEGER PRIMARY KEY,
  applied_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS decks (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  mode TEXT NOT NULL DEFAULT 'official',
  main_nation TEXT,
  ally_nation TEXT,
  hq_code TEXT,
  format TEXT,
  code TEXT,
  notes TEXT,
  highlighted INTEGER NOT NULL DEFAULT 0,
  main_cap INTEGER,
  ally_cap INTEGER,
  ally_gold_allowed INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  deleted_at TEXT
);
CREATE TABLE IF NOT EXISTS deck_cards (
  deck_id TEXT NOT NULL,
  card_id TEXT NOT NULL,
  count INTEGER NOT NULL,
  missing INTEGER NOT NULL DEFAULT 0,
  cart_order INTEGER,
  PRIMARY KEY (deck_id, card_id)
);
CREATE TABLE IF NOT EXISTS boards (
  id TEXT PRIMARY KEY,
  type TEXT,
  title TEXT,
  data_json TEXT,
  sort_order INTEGER,
  created_at TEXT,
  updated_at TEXT,
  deleted_at TEXT
);
CREATE TABLE IF NOT EXISTS board_links (
  id TEXT PRIMARY KEY,
  board_id TEXT,
  from_note TEXT,
  to_note TEXT,
  bidirectional INTEGER,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS board_assets (
  id TEXT PRIMARY KEY,
  board_id TEXT,
  kind TEXT,
  ref TEXT,
  sha256 TEXT,
  path TEXT,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS analysis_states (
  deck_id TEXT PRIMARY KEY,
  params_json TEXT,
  updated_at TEXT
);
CREATE TABLE IF NOT EXISTS diy_cards (
  id TEXT PRIMARY KEY,
  name TEXT,
  nation TEXT,
  cost REAL,
  action_cost REAL,
  attack REAL,
  defense REAL,
  hq_defense REAL,
  rarity TEXT,
  type TEXT,
  series TEXT,
  "text" TEXT,
  keywords_json TEXT,
  triggers_json TEXT,
  effects_json TEXT,
  targets_json TEXT,
  playable INTEGER,
  image_path TEXT,
  template TEXT,
  english_name TEXT,
  set_icon TEXT,
  flash_color TEXT,
  flash_branch TEXT,
  flash_text TEXT DEFAULT 'white',
  show_number INTEGER DEFAULT 1,
  offset_x REAL DEFAULT 0,
  offset_y REAL DEFAULT 0,
  symbol_height REAL DEFAULT 1,
  overall_height REAL DEFAULT 1,
  art_scale REAL DEFAULT 1,
  art_height REAL DEFAULT 1,
  layout_version INTEGER DEFAULT 2,
  name_size REAL DEFAULT 72,
  name_color TEXT DEFAULT 'light',
  name_dday INTEGER DEFAULT 1,
  name_latin_offset REAL DEFAULT 0,
  text_size REAL DEFAULT 62,
  text_custom INTEGER DEFAULT 0,
  text_offset REAL DEFAULT 0,
  text_latin_offset REAL DEFAULT 4,
  keyword_height REAL DEFAULT 0,
  cost_offset REAL DEFAULT 0,
  action_offset REAL DEFAULT 0,
  stat_offset REAL DEFAULT 0,
  show_country INTEGER DEFAULT 1,
  country_scale REAL DEFAULT 1,
  country_offset_x REAL DEFAULT 0,
  country_offset_y REAL DEFAULT 0,
  show_category INTEGER DEFAULT 1,
  category_scale REAL DEFAULT 1,
  category_offset_x REAL DEFAULT 0,
  category_offset_y REAL DEFAULT 0,
  set_icon_scale REAL DEFAULT 1.25,
  set_icon_offset_x REAL DEFAULT 0,
  set_icon_offset_y REAL DEFAULT 0,
  bar_show INTEGER DEFAULT 0,
  bar_rgb TEXT DEFAULT '',
  show_footer INTEGER DEFAULT 0,
  footer_text TEXT DEFAULT '',
  footer_size REAL DEFAULT 16,
  footer_offset_x REAL DEFAULT 0,
  footer_offset_y REAL DEFAULT 0,
  type_image_path TEXT,
  corner_image_path TEXT,
  version INTEGER,
  created_at TEXT,
  updated_at TEXT,
  deleted_at TEXT
);
CREATE TABLE IF NOT EXISTS diy_codes (
  code TEXT PRIMARY KEY,
  card_id TEXT,
  issued_at TEXT,
  note TEXT
);
CREATE TABLE IF NOT EXISTS diy_versions (
  id TEXT PRIMARY KEY,
  card_id TEXT,
  version INTEGER,
  fields_json TEXT,
  created_at TEXT
);
CREATE TABLE IF NOT EXISTS diy_templates (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  name TEXT,
  image_path TEXT,
  color_rgb TEXT,
  offset_x REAL DEFAULT 0,
  offset_y REAL DEFAULT 0,
  scale REAL DEFAULT 1,
  text TEXT,
  created_at TEXT,
  updated_at TEXT
);
CREATE TABLE IF NOT EXISTS diy_nations (
  code TEXT PRIMARY KEY,
  name TEXT,
  color TEXT,
  icon_path TEXT,
  is_official INTEGER
);
CREATE TABLE IF NOT EXISTS diy_keywords (
  key TEXT PRIMARY KEY,
  definition TEXT,
  kind TEXT,
  icon_path TEXT
);
CREATE TABLE IF NOT EXISTS diy_packs (
  id TEXT PRIMARY KEY,
  name TEXT,
  author TEXT,
  version TEXT,
  schema_version INTEGER,
  imported_at TEXT,
  manifest_json TEXT
);
CREATE TABLE IF NOT EXISTS trash (
  id TEXT PRIMARY KEY,
  entity_type TEXT,
  entity_id TEXT,
  snapshot_json TEXT,
  deleted_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_decks_mode ON decks(mode, deleted_at);
CREATE INDEX IF NOT EXISTS idx_decks_nation ON decks(main_nation, ally_nation);
CREATE INDEX IF NOT EXISTS idx_decks_highlight ON decks(highlighted, updated_at);
CREATE INDEX IF NOT EXISTS idx_deck_cards_deck ON deck_cards(deck_id);
CREATE INDEX IF NOT EXISTS idx_boards_sort ON boards(deleted_at, sort_order);
CREATE INDEX IF NOT EXISTS idx_board_links_board ON board_links(board_id);
CREATE INDEX IF NOT EXISTS idx_board_assets_board ON board_assets(board_id, sha256);
CREATE INDEX IF NOT EXISTS idx_trash_entity ON trash(entity_type, entity_id);
"""


def _now():
    return datetime.now().strftime("%Y-%m-%dT%H:%M:%S")


def connect():
    """打开一个 user.db 连接（调用方负责关闭）。"""
    conn = sqlite3.connect(str(loc.USER_DB), timeout=5.0)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA foreign_keys = ON")
    conn.execute("PRAGMA busy_timeout = 5000")
    return conn


@contextmanager
def transaction():
    """写事务：串行 + 失败回滚 + 自动关闭。"""
    with _WRITE_LOCK:
        conn = connect()
        try:
            yield conn
            conn.commit()
        except Exception:
            conn.rollback()
            raise
        finally:
            conn.close()


def query(sql, args=()):
    conn = connect()
    try:
        return [dict(r) for r in conn.execute(sql, args).fetchall()]
    finally:
        conn.close()


def one(sql, args=()):
    conn = connect()
    try:
        row = conn.execute(sql, args).fetchone()
        return dict(row) if row else None
    finally:
        conn.close()


def _ensure_columns(conn, table, columns):
    """给已存在的表补列（幂等）。迁移只做 ADD COLUMN，不动旧数据。"""
    have = {r["name"] for r in conn.execute("PRAGMA table_info(" + table + ")")}
    for name, decl in columns:
        if name not in have:
            conn.execute("ALTER TABLE " + table + " ADD COLUMN " + name + " " + decl)


def init():
    """建库 + 迁移 + 每日备份。可重复调用。"""
    global _initialized
    with _INIT_LOCK:
        if _initialized:
            return
        loc.ensure_dirs()
        conn = connect()
        try:
            conn.execute("PRAGMA journal_mode = WAL")
            conn.execute("PRAGMA synchronous = NORMAL")
            conn.executescript(SCHEMA_SQL)
            row = conn.execute("SELECT MAX(version) AS v FROM schema_migrations").fetchone()
            current = row["v"] or 0
            if current < 1:
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (1, ?)",
                    (_now(),),
                )
            if current < 2:
                # v2：DIY 版式字段落库（英文名/角标/闪卡颜色兵种/卡号开关/偏移/符号与整体高度）
                _ensure_columns(conn, "diy_cards", [
                    ("english_name", "TEXT"),
                    ("set_icon", "TEXT"),
                    ("flash_color", "TEXT"),
                    ("flash_branch", "TEXT"),
                    ("flash_text", "TEXT DEFAULT 'white'"),
                    ("show_number", "INTEGER DEFAULT 1"),
                    ("offset_x", "REAL DEFAULT 0"),
                    ("offset_y", "REAL DEFAULT 0"),
                    ("symbol_height", "REAL DEFAULT 1"),
                    ("overall_height", "REAL DEFAULT 1"),
                ])
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (2, ?)",
                    (_now(),),
                )
            if current < 3:
                # v3：插画自由缩放
                _ensure_columns(conn, "diy_cards", [("art_scale", "REAL DEFAULT 1")])
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (3, ?)",
                    (_now(),),
                )
            if current < 4:
                # v4：原版版式字段 + 模板预设表 + 旧卡统一迁移
                _ensure_columns(conn, "diy_cards", [
                    ("layout_version", "INTEGER DEFAULT 0"),
                    ("art_height", "REAL DEFAULT 1"),
                    ("name_size", "REAL DEFAULT 72"),
                    ("name_color", "TEXT DEFAULT 'dark'"),
                    ("name_dday", "INTEGER DEFAULT 1"),
                    ("name_latin_offset", "REAL DEFAULT 0"),
                    ("text_size", "REAL DEFAULT 62"),
                    ("text_custom", "INTEGER DEFAULT 0"),
                    ("text_offset", "REAL DEFAULT 0"),
                    ("text_latin_offset", "REAL DEFAULT 4"),
                    ("keyword_height", "REAL DEFAULT 0"),
                    ("cost_offset", "REAL DEFAULT 0"),
                    ("action_offset", "REAL DEFAULT 0"),
                    ("stat_offset", "REAL DEFAULT 0"),
                    ("show_country", "INTEGER DEFAULT 1"),
                    ("country_scale", "REAL DEFAULT 1"),
                    ("country_offset_x", "REAL DEFAULT 0"),
                    ("country_offset_y", "REAL DEFAULT 0"),
                    ("show_category", "INTEGER DEFAULT 1"),
                    ("category_scale", "REAL DEFAULT 1"),
                    ("category_offset_x", "REAL DEFAULT 0"),
                    ("category_offset_y", "REAL DEFAULT 0"),
                    ("set_icon_scale", "REAL DEFAULT 1.25"),
                    ("set_icon_offset_x", "REAL DEFAULT 0"),
                    ("set_icon_offset_y", "REAL DEFAULT 0"),
                    ("flash_text", "TEXT DEFAULT 'white'"),
                    ("bar_show", "INTEGER DEFAULT 0"),
                    ("bar_rgb", "TEXT DEFAULT ''"),
                    ("show_footer", "INTEGER DEFAULT 0"),
                    ("footer_text", "TEXT DEFAULT ''"),
                    ("footer_size", "REAL DEFAULT 16"),
                    ("footer_offset_x", "REAL DEFAULT 0"),
                    ("footer_offset_y", "REAL DEFAULT 0"),
                    ("type_image_path", "TEXT"),
                    ("corner_image_path", "TEXT"),
                ])
                rows = conn.execute("SELECT * FROM diy_cards").fetchall()
                for row in rows:
                    d = dict(row)
                    def _pct(v):
                        try:
                            return round(max(-100.0, min(100.0, (float(v) - 1.0) * 100.0)), 4)
                        except (TypeError, ValueError):
                            return 0.0
                    sym = _pct(d.get("symbol_height"))
                    try:
                        art_h = max(0.2, min(3.0, float(d.get("overall_height") or 1)))
                    except (TypeError, ValueError):
                        art_h = 1.0
                    conn.execute(
                        "UPDATE diy_cards SET symbol_height=?, overall_height=0, art_height=?, layout_version=2 WHERE id=?",
                        (sym, round(art_h, 4), d["id"]),
                    )
                    snap = dict(d)
                    conn.execute(
                        "INSERT OR IGNORE INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                        (d["id"] + "-v0", d["id"], 0, json.dumps(snap, ensure_ascii=False), _now()),
                    )
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (4, ?)",
                    (_now(),),
                )
            if current < 5:
                # v5：闪卡字色（v4 已上线的库补列）
                _ensure_columns(conn, "diy_cards", [("flash_text", "TEXT DEFAULT 'white'")])
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (5, ?)",
                    (_now(),),
                )
            if current < 6:
                # v6：把旧 overall_height 的“插画纵向拉伸”拆到 art_height，overall_height 归 0（正文偏移）
                _ensure_columns(conn, "diy_cards", [("art_height", "REAL DEFAULT 1")])
                # v5 库（跑过 v4/v5）里 overall_height 还是 v4 写入的百分比；backfill 到 art_height
                conn.execute(
                    "UPDATE diy_cards SET art_height = max(0.2, min(3.0, 1.0 + overall_height / 100.0)),"
                    " overall_height = 0 WHERE layout_version = 2 AND overall_height IS NOT NULL AND overall_height != 0"
                )
                conn.execute(
                    "INSERT OR IGNORE INTO schema_migrations(version, applied_at) VALUES (6, ?)",
                    (_now(),),
                )
            conn.commit()
        finally:
            conn.close()
        _initialized = True
        try:
            backup_daily()
        except Exception:
            pass


def health():
    try:
        conn = connect()
        try:
            tables = [
                r[0]
                for r in conn.execute(
                    "SELECT name FROM sqlite_master WHERE type='table' ORDER BY name"
                )
            ]
            version = conn.execute(
                "SELECT MAX(version) AS v FROM schema_migrations"
            ).fetchone()["v"]
        finally:
            conn.close()
        daily = sorted(loc.BACKUPS.glob("user-*.db")) if loc.BACKUPS.exists() else []
        manual = sorted(loc.BACKUPS.glob("backup-*.db")) if loc.BACKUPS.exists() else []
        return {
            "exists": loc.USER_DB.exists(),
            "version": version or 0,
            "tables": tables,
            "backup": {
                "lastDaily": daily[-1].name if daily else None,
                "dailyCount": len(daily),
                "manualCount": len(manual),
            },
        }
    except Exception as exc:  # pragma: no cover - health 不应抛错
        return {"path": str(loc.USER_DB), "exists": False, "version": 0, "error": str(exc)}


def _backup_to(path):
    """原子备份：先写 .tmp，校验可打开后 replace，避免半成品被当成有效备份。"""
    tmp = path.with_name(path.name + ".tmp")
    src = connect()
    dst = sqlite3.connect(str(tmp))
    try:
        with dst:
            src.backup(dst)
        # 备份要是单文件：切回 DELETE 日志模式以合并 WAL
        dst.execute("PRAGMA journal_mode=DELETE")
        dst.commit()
    finally:
        dst.close()
        src.close()
    for side in (tmp.with_name(tmp.name + "-wal"), tmp.with_name(tmp.name + "-shm")):
        try:
            side.unlink()
        except OSError:
            pass
    check = sqlite3.connect(str(tmp))
    try:
        check.execute("PRAGMA schema_version").fetchone()
    finally:
        check.close()
    os.replace(tmp, path)


def _backup_valid(path):
    if not path.exists():
        return False
    try:
        conn = sqlite3.connect("file:%s?mode=ro" % path.as_posix(), uri=True)
        try:
            conn.execute("SELECT COUNT(*) FROM schema_migrations").fetchone()
        finally:
            conn.close()
        return True
    except sqlite3.Error:
        return False


def _images_zip_path(db_path):
    return db_path.with_suffix(".images.zip")


def _zip_images(db_path):
    import zipfile
    root = loc.USER_IMAGES
    if not root.exists():
        return None
    target = _images_zip_path(db_path)
    try:
        with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as z:
            for f in root.rglob("*"):
                if f.is_file():
                    z.write(f, f.relative_to(root).as_posix())
        return target
    except OSError:
        return None


def backup_daily(keep=7):
    loc.BACKUPS.mkdir(parents=True, exist_ok=True)
    target = loc.BACKUPS / ("user-%s.db" % datetime.now().strftime("%Y%m%d"))
    if not _backup_valid(target):
        try:
            _backup_to(target)
        except (OSError, sqlite3.Error):
            return None
    if not _images_zip_path(target).exists():
        _zip_images(target)
    dailies = sorted(loc.BACKUPS.glob("user-*.db"))
    for old in dailies[:-keep]:
        try:
            old.unlink()
        except OSError:
            pass
        try:
            _images_zip_path(old).unlink()
        except OSError:
            pass
    return str(target)


def backup_now():
    loc.BACKUPS.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    target = loc.BACKUPS / ("backup-%s.db" % stamp)
    n = 1
    while target.exists():
        target = loc.BACKUPS / ("backup-%s-%d.db" % (stamp, n))
        n += 1
    _backup_to(target)
    manuals = sorted(loc.BACKUPS.glob("backup-*.db"))
    for old in manuals[:-7]:
        try:
            old.unlink()
        except OSError:
            pass
        try:
            _images_zip_path(old).unlink()
        except OSError:
            pass
    return str(target)


# ---------- settings ----------

def get_settings():
    out = {}
    for row in query("SELECT key, value FROM settings"):
        try:
            out[row["key"]] = json.loads(row["value"])
        except (ValueError, TypeError):
            out[row["key"]] = row["value"]
    return out


def put_settings(values):
    if not isinstance(values, dict):
        raise ValueError("settings payload must be an object")
    encoded = {}
    for key, value in values.items():
        try:
            encoded[str(key)] = json.dumps(value, ensure_ascii=False, allow_nan=False)
        except (TypeError, ValueError):
            raise ValueError("设置项 %s 的值不是合法 JSON" % key)
    with transaction() as conn:
        for key, raw in encoded.items():
            conn.execute(
                "INSERT INTO settings(key, value) VALUES(?, ?) "
                "ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                (key, raw),
            )
    return get_settings()


def delete_settings(keys):
    with transaction() as conn:
        for key in keys:
            conn.execute("DELETE FROM settings WHERE key=?", (str(key),))
    return get_settings()