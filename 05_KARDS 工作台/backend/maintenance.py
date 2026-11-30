# -*- coding: utf-8 -*-
"""maintenance.py —— P8 数据维护：备份列表/创建/恢复、统一回收站、数据信息。"""
import os
import re
import shutil
import sqlite3
import zipfile
from datetime import datetime

import cards
import locations as loc
import store

BACKUP_RE = re.compile(r"^(user|backup)-[0-9A-Za-z-]+\.db$")


def _images_zip_path(db_path):
    return db_path.with_suffix(".images.zip")


def _backup_item(path):
    st = path.stat()
    zp = _images_zip_path(path)
    return {
        "name": path.name,
        "kind": "manual" if path.name.startswith("backup-") else "daily",
        "size": st.st_size,
        "modified": datetime.fromtimestamp(st.st_mtime).strftime("%Y-%m-%dT%H:%M:%S"),
        "images": zp.exists(),
        "imagesSize": zp.stat().st_size if zp.exists() else 0,
    }


def _zip_images(db_path):
    root = loc.USER_IMAGES
    if not root.exists():
        return None
    target = _images_zip_path(db_path)
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as z:
        for f in root.rglob("*"):
            if f.is_file():
                z.write(f, f.relative_to(root).as_posix())
    return target


def list_backups():
    loc.BACKUPS.mkdir(parents=True, exist_ok=True)
    items = []
    for path in loc.BACKUPS.glob("*.db"):
        if BACKUP_RE.match(path.name) and store._backup_valid(path):
            items.append(_backup_item(path))
    items.sort(key=lambda x: x["modified"], reverse=True)
    return {"items": items, "total": len(items), "limit": len(items), "offset": 0}


def create_backup():
    path = store.backup_now()
    p = loc.BACKUPS / os.path.basename(path)
    _zip_images(p)
    return {"ok": True, "backup": _backup_item(p), "items": list_backups()["items"]}


def restore_backup(name):
    if not isinstance(name, str) or not BACKUP_RE.match(name or ""):
        raise ValueError("备份文件名非法")
    target = (loc.BACKUPS / name).resolve()
    try:
        target.relative_to(loc.BACKUPS.resolve())
    except ValueError:
        raise ValueError("备份路径非法")
    if not target.exists() or not store._backup_valid(target):
        raise ValueError("备份不存在或已损坏")
    safety_path = store.backup_now()
    safety = os.path.basename(safety_path)
    _zip_images(loc.BACKUPS / safety)
    images_zip = _images_zip_path(target)
    if images_zip.exists():
        try:
            with zipfile.ZipFile(images_zip) as z:
                if z.testzip() is not None:
                    raise ValueError("备份图片 zip 已损坏")
        except zipfile.BadZipFile:
            raise ValueError("备份图片 zip 已损坏")
    src = sqlite3.connect(str(target))
    dst = store.connect()
    try:
        src.backup(dst)
        dst.commit()
    finally:
        dst.close()
        src.close()
    # 恢复的可能是旧 schema（v3/v4）：必须重新跑迁移，否则新表/新列全 500
    store._initialized = False
    store.init()
    cards.refresh_diy()
    images_restored = 0
    image_error = ""
    images_included = images_zip.exists()
    if images_included:
        try:
            root = loc.USER_IMAGES.resolve()
            root.mkdir(parents=True, exist_ok=True)
            with zipfile.ZipFile(images_zip) as z:
                for info in z.infolist():
                    if info.is_dir() or not info.filename:
                        continue
                    dest = (root / info.filename).resolve()
                    try:
                        dest.relative_to(root)
                    except ValueError:
                        continue
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(z.read(info))
                    images_restored += 1
        except Exception as exc:  # noqa: BLE001 - 已恢复 DB，图片失败要显式报告
            image_error = str(exc)[:160]
    return {"ok": True, "restored": name, "safety": safety,
            "version": store.health().get("version"),
            "imagesIncluded": images_included, "imagesRestored": images_restored,
            "imageError": image_error}


def _deleted(row, kind, name, subtitle=""):
    return {"type": kind, "id": row["id"], "name": name or row["id"], "subtitle": subtitle,
            "deletedAt": row.get("deleted_at") or row.get("updated_at")}


def list_trash():
    items = []
    try:
        for row in store.query("SELECT id,name,main_nation,ally_nation,deleted_at FROM decks WHERE deleted_at IS NOT NULL"):
            items.append(_deleted(row, "deck", row["name"], (row.get("main_nation") or "") + ((" · " + row["ally_nation"]) if row.get("ally_nation") else "")))
    except Exception:
        pass
    try:
        for row in store.query("SELECT id,title,type,deleted_at FROM boards WHERE deleted_at IS NOT NULL"):
            items.append(_deleted(row, "board", row["title"], "白板"))
    except Exception:
        pass
    try:
        for row in store.query("SELECT id,name,template,deleted_at FROM diy_cards WHERE deleted_at IS NOT NULL"):
            items.append(_deleted(row, "diy", row["name"], "DIY · " + (row.get("template") or "unit")))
    except Exception:
        pass
    items.sort(key=lambda x: x.get("deletedAt") or "", reverse=True)
    return {"items": items, "total": len(items), "limit": len(items), "offset": 0}


def restore_trash(kind, entity_id):
    if kind not in ("deck", "board", "diy"):
        raise ValueError("回收站类型非法")
    table = {"deck": "decks", "board": "boards", "diy": "diy_cards"}[kind]
    row = store.one("SELECT id FROM " + table + " WHERE id=?", (entity_id,))
    if row is None:
        return None
    now = datetime.now().strftime("%Y-%m-%dT%H:%M:%S")
    with store.transaction() as conn:
        conn.execute("UPDATE " + table + " SET deleted_at=NULL, updated_at=? WHERE id=?", (now, entity_id))
    if kind == "diy":
        cards.refresh_diy()
    return {"ok": True, "type": kind, "id": entity_id}


def purge_trash(kind, entity_id):
    if kind not in ("deck", "board", "diy"):
        raise ValueError("回收站类型非法")
    if kind == "deck":
        with store.transaction() as conn:
            conn.execute("DELETE FROM deck_cards WHERE deck_id=?", (entity_id,))
            conn.execute("DELETE FROM decks WHERE id=?", (entity_id,))
            conn.execute("DELETE FROM trash WHERE entity_type='deck' AND entity_id=?", (entity_id,))
    elif kind == "board":
        with store.transaction() as conn:
            conn.execute("DELETE FROM board_assets WHERE board_id=?", (entity_id,))
            conn.execute("DELETE FROM board_links WHERE board_id=?", (entity_id,))
            conn.execute("DELETE FROM boards WHERE id=?", (entity_id,))
    else:
        with store.transaction() as conn:
            conn.execute("DELETE FROM diy_versions WHERE card_id=?", (entity_id,))
            conn.execute("DELETE FROM diy_codes WHERE code=? OR card_id=?", (entity_id, entity_id))
            conn.execute("DELETE FROM diy_cards WHERE id=?", (entity_id,))
            conn.execute("DELETE FROM trash WHERE entity_type='diy' AND entity_id=?", (entity_id,))
        # 图片与缩略图一并清掉，别留孤儿文件
        folder = loc.USER_IMAGES / "diy"
        if folder.exists():
            for pattern in (entity_id + ".*", entity_id + "_*.*"):
                for f in folder.glob(pattern):
                    try:
                        f.unlink()
                    except OSError:
                        pass
    return {"ok": True}


def data_info():
    db_size = loc.USER_DB.stat().st_size if loc.USER_DB.exists() else 0
    backups = list_backups()["items"]
    counts = {}
    for table in ("decks", "boards", "diy_cards"):
        try:
            counts[table] = store.one("SELECT COUNT(*) AS n FROM " + table + " WHERE deleted_at IS NULL")["n"]
        except Exception:
            counts[table] = 0
    return {
        "userDb": {"path": str(loc.USER_DB), "size": db_size},
        "backups": {"count": len(backups), "last": backups[0]["name"] if backups else None},
        "counts": counts,
    }