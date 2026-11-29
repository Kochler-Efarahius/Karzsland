# -*- coding: utf-8 -*-
"""boards.py —— 测评白板（P3 卡片入板 + P5 画布数据/图片素材）。"""
import base64
import hashlib
import json
import os
import re
import shutil
import uuid
from datetime import datetime

import locations as loc
import store

TYPE_EVAL = "eval"
VALID_TYPES = (TYPE_EVAL, "board", "analysis")


def _now():
    return datetime.now().strftime("%Y-%m-%dT%H:%M:%S")


def _new_id(prefix):
    return prefix + "_" + uuid.uuid4().hex[:14]


def _unique(values):
    out = []
    for value in values or []:
        if isinstance(value, str) and value and value not in out:
            out.append(value)
    return out


def _card_ids(board_id):
    rows = store.query(
        "SELECT ref FROM board_assets WHERE board_id=? AND kind='card' ORDER BY created_at, id",
        (board_id,),
    )
    return [row["ref"] for row in rows]


def _image_assets(board_id):
    rows = store.query(
        "SELECT id, kind, ref, sha256, created_at FROM board_assets"
        " WHERE board_id=? AND kind='image' ORDER BY created_at, id",
        (board_id,),
    )
    return [{"id": r["id"], "kind": "image", "url": r["ref"], "sha256": r["sha256"]} for r in rows]


def _board_dict(row):
    return {
        "id": row["id"],
        "type": row["type"] or TYPE_EVAL,
        "title": row["title"],
        "createdAt": row["created_at"],
        "updatedAt": row["updated_at"],
        "cardIds": _card_ids(row["id"]),
        "cardCount": len(_card_ids(row["id"])),
        "imageAssets": _image_assets(row["id"]),
    }


def _full_board(row):
    data = _board_dict(row)
    try:
        data["data"] = json.loads(row["data_json"]) if row.get("data_json") else None
    except (TypeError, ValueError):
        data["data"] = None
    return data


def list_boards(board_type=None):
    if board_type:
        rows = store.query(
            "SELECT id, type, title, created_at, updated_at FROM boards"
            " WHERE deleted_at IS NULL AND type=? ORDER BY updated_at DESC",
            (board_type,),
        )
    else:
        rows = store.query(
            "SELECT id, type, title, created_at, updated_at FROM boards"
            " WHERE deleted_at IS NULL ORDER BY updated_at DESC"
        )
    return [_board_dict(row) for row in rows]


def get_board(board_id):
    row = store.one(
        "SELECT id, type, title, data_json, created_at, updated_at FROM boards WHERE id=? AND deleted_at IS NULL",
        (board_id,),
    )
    return _full_board(row) if row else None


def _known_ids():
    import cards

    return {card["id"] for card in cards.index()}


def create_board(title=None, board_type=TYPE_EVAL, card_ids=None):
    if board_type not in VALID_TYPES:
        raise ValueError("白板类型非法")
    ids = _unique(card_ids)
    known = _known_ids()
    added = [cid for cid in ids if cid in known]
    invalid = [cid for cid in ids if cid not in known]
    if not title:
        title = ("测评白板 %d" % (len(list_boards(TYPE_EVAL)) + 1))
    now = _now()
    board_id = _new_id("b")
    with store.transaction() as conn:
        conn.execute(
            "INSERT INTO boards(id, type, title, data_json, sort_order, created_at, updated_at)"
            " VALUES(?,?,?,NULL,0,?,?)",
            (board_id, board_type, title, now, now),
        )
        for cid in added:
            conn.execute(
                "INSERT INTO board_assets(id, board_id, kind, ref, sha256, path, created_at)"
                " VALUES(?,?,?,?,NULL,NULL,?)",
                (_new_id("a"), board_id, "card", cid, now),
            )
    return {"board": get_board(board_id), "added": added, "skipped": [], "invalid": invalid}


def add_cards(board_id, card_ids):
    board = get_board(board_id)
    if board is None:
        return None
    existing = set(board["cardIds"])
    known = _known_ids()
    added, skipped, invalid = [], [], []
    for cid in _unique(card_ids):
        if cid in existing or cid in added:
            skipped.append(cid)
        elif cid not in known:
            invalid.append(cid)
        else:
            added.append(cid)
    now = _now()
    with store.transaction() as conn:
        for cid in added:
            conn.execute(
                "INSERT INTO board_assets(id, board_id, kind, ref, sha256, path, created_at)"
                " VALUES(?,?,?,?,NULL,NULL,?)",
                (_new_id("a"), board_id, "card", cid, now),
            )
        conn.execute("UPDATE boards SET updated_at=? WHERE id=?", (now, board_id))
    return {"board": get_board(board_id), "added": added, "skipped": skipped, "invalid": invalid}

def _safe_title(title):
    if title is None:
        return None
    if not isinstance(title, str):
        raise ValueError("白板名称需为字符串")
    title = title.strip()
    if not title or len(title) > 100:
        raise ValueError("白板名称需为 1–100 字")
    return title


def save_board(board_id, payload):
    row = store.one("SELECT id, data_json FROM boards WHERE id=? AND deleted_at IS NULL", (board_id,))
    if row is None:
        return None
    if not isinstance(payload, dict):
        raise ValueError("需要 JSON 对象")
    updates = []
    args = []
    title = _safe_title(payload.get("title")) if "title" in payload else None
    if title is not None:
        updates.append("title=?")
        args.append(title)
    if "data" in payload:
        data = payload.get("data")
        if data is not None and not isinstance(data, (dict, list)):
            raise ValueError("白板数据格式非法")
        raw = json.dumps(data, ensure_ascii=False, separators=(",", ":")) if data is not None else None
        if raw is not None and len(raw.encode("utf-8")) > 7 * 1024 * 1024:
            raise ValueError("白板数据过大")
        updates.append("data_json=?")
        args.append(raw)
    if not updates:
        return get_board(board_id)
    updates.append("updated_at=?")
    args.append(_now())
    args.append(board_id)
    with store.transaction() as conn:
        conn.execute("UPDATE boards SET " + ", ".join(updates) + " WHERE id=?", tuple(args))
    return get_board(board_id)


_MIME_EXT = {"image/png": ".png", "image/jpeg": ".jpg", "image/webp": ".webp", "image/gif": ".gif"}


def upload_asset(board_id, payload):
    board = get_board(board_id)
    if board is None:
        return None
    if not isinstance(payload, dict):
        raise ValueError("需要 JSON 对象")
    data_url = payload.get("data") or payload.get("dataUrl") or ""
    if not isinstance(data_url, str) or not data_url:
        raise ValueError("缺少图片数据")
    mime = (payload.get("mime") or "").lower()
    if data_url.startswith("data:") and "," in data_url:
        head, data_url = data_url.split(",", 1)
        if ";" in head:
            mime = head[5:].split(";")[0].lower()
    if mime not in _MIME_EXT:
        ext = os.path.splitext(str(payload.get("filename") or ""))[1].lower()
        if ext in (".jpg", ".jpeg"):
            mime = "image/jpeg"
        elif ext in (".png", ".webp", ".gif"):
            mime = "image/" + ext[1:]
        else:
            raise ValueError("仅支持 png/jpg/webp/gif")
    try:
        raw = base64.b64decode(data_url, validate=True)
    except Exception:
        raise ValueError("图片 base64 非法")
    if not raw:
        raise ValueError("图片为空")
    if len(raw) > 6 * 1024 * 1024:
        raise ValueError("单张图片不能超过 6MB")
    digest = hashlib.sha256(raw).hexdigest()
    ext = _MIME_EXT[mime]
    target_dir = loc.USER_IMAGES / board_id
    target_dir.mkdir(parents=True, exist_ok=True)
    filename = digest + ext
    target = target_dir / filename
    if not target.exists():
        target.write_bytes(raw)
    existing = store.one(
        "SELECT id FROM board_assets WHERE board_id=? AND kind='image' AND sha256=?",
        (board_id, digest),
    )
    if existing is None:
        asset_id = _new_id("a")
        with store.transaction() as conn:
            conn.execute(
                "INSERT INTO board_assets(id, board_id, kind, ref, sha256, path, created_at)"
                " VALUES(?,?,?,?,?,?,?)",
                (asset_id, board_id, "image", "/user-images/" + board_id + "/" + filename, digest, filename, _now()),
            )
            conn.execute("UPDATE boards SET updated_at=? WHERE id=?", (_now(), board_id))
    else:
        asset_id = existing["id"]
    return {"asset": {"id": asset_id, "url": "/user-images/" + board_id + "/" + filename, "sha256": digest,
                      "mime": mime, "bytes": len(raw)}, "board": get_board(board_id)}


def delete_asset(board_id, asset_id):
    row = store.one(
        "SELECT id, path FROM board_assets WHERE id=? AND board_id=? AND kind='image'",
        (asset_id, board_id),
    )
    if row is None:
        return None
    with store.transaction() as conn:
        conn.execute("DELETE FROM board_assets WHERE id=?", (asset_id,))
        conn.execute("UPDATE boards SET updated_at=? WHERE id=?", (_now(), board_id))
    if row.get("path"):
        target = loc.USER_IMAGES / board_id / row["path"]
        try:
            if target.exists():
                target.unlink()
        except OSError:
            pass
    return {"ok": True, "id": asset_id}


def soft_delete(board_id):
    board = get_board(board_id)
    if board is None:
        return None
    from datetime import datetime

    now = datetime.now().strftime("%Y-%m-%dT%H:%M:%S")
    with store.transaction() as conn:
        conn.execute("UPDATE boards SET deleted_at=?, updated_at=? WHERE id=?", (now, now, board_id))
    return board