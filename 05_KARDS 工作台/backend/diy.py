# -*- coding: utf-8 -*-
"""diy.py —— P7 DIY 制卡：导入码、DIY 卡 CRUD、PNG 素材、zip 导入导出。"""
import base64
import io
import json
import os
import random
import string
import zipfile
from datetime import datetime

import cards
import locations as loc
import store

VALID_TEMPLATES = ("unit", "order", "location", "flash")
VALID_TYPES = ("步兵单位", "坦克单位", "火炮单位", "战斗机单位", "轰炸机单位", "指令", "反制")
VALID_RARITIES = ("普通", "限定", "特殊", "精英")
NATIONS = [
    {"code": "01德国", "name": "德国", "short": "ger", "icon": "ger"},
    {"code": "02英国", "name": "英国", "short": "eng", "icon": "eng"},
    {"code": "03日本", "name": "日本", "short": "jap", "icon": "jap"},
    {"code": "04苏联", "name": "苏联", "short": "sov", "icon": "sov"},
    {"code": "05美国", "name": "美国", "short": "usa", "icon": "usa"},
    {"code": "06法国", "name": "法国", "short": "fra", "icon": "fra"},
    {"code": "07意大利", "name": "意大利", "short": "ita", "icon": "ita"},
    {"code": "08波兰", "name": "波兰", "short": "pol", "icon": "pol"},
    {"code": "09芬兰", "name": "芬兰", "short": "fin", "icon": "fin"},
    {"code": "10澳新", "name": "澳新", "short": "anz", "icon": "anz"},
    {"code": "11中立", "name": "中立", "short": "neutral", "icon": "neutral"},
]
NATION_MAP = {n["code"]: n for n in NATIONS}
KEYWORDS = ["闪击", "烟幕", "守护", "山地", "伏击", "老兵", "动员", "情报", "重甲", "流亡", "收缴", "奋战", "冲击", "隐蔽", "精英"]
SETS = ["基础", "军团", "冬季战争", "忠诚", "战区", "战友", "秘密行动", "突破", "血与铁", "海战", "世纪大战", "国土阵线"]


def _now():
    return datetime.now().strftime("%Y-%m-%dT%H:%M:%S")


def _suffix():
    return "".join(random.choice(string.digits + string.ascii_uppercase) for _ in range(4))


def next_code():
    prefix = datetime.now().strftime("%Y%m%d%H%M")
    code = prefix + _suffix()
    for _ in range(24):
        exists = store.one("SELECT 1 FROM diy_cards WHERE id=?", (code,)) or store.one("SELECT 1 FROM diy_codes WHERE code=?", (code,))
        if not exists:
            return code
        code = prefix + _suffix()
    # 极端情况下按基数递增
    base = int(code[12:], 36)
    for i in range(1, 36 ** 4):
        n = (base + i) % (36 ** 4)
        candidate = prefix + format(n, "04X")
        if not store.one("SELECT 1 FROM diy_cards WHERE id=?", (candidate,)) and not store.one("SELECT 1 FROM diy_codes WHERE code=?", (candidate,)):
            return candidate
    raise ValueError("导入码发号失败")


def _nation_name(code):
    return (NATION_MAP.get(code) or {}).get("name") or (code or "")


def _image_url(path):
    if not path:
        return None
    if path.startswith("/"):
        return path
    return "/user-images/" + "/".join(seg for seg in path.split("/"))


def _decode_image(data_url):
    if not data_url or not isinstance(data_url, str):
        return None, None
    raw = data_url
    ext = "png"
    if raw.startswith("data:"):
        head, _, payload = raw.partition(",")
        if ";base64" not in head:
            raise ValueError("图片必须是 base64")
        raw = payload
        if "jpeg" in head or "jpg" in head:
            ext = "jpg"
        elif "webp" in head:
            ext = "webp"
        elif "gif" in head:
            ext = "gif"
    try:
        data = base64.b64decode(raw, validate=True)
    except Exception:
        raise ValueError("图片 base64 非法")
    if len(data) > 8 * 1024 * 1024:
        raise ValueError("图片超过 8MB")
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        ext = "png"
    elif data[:2] == b"\xff\xd8":
        ext = "jpg"
    elif data[:4] == b"RIFF":
        ext = "webp"
    elif data[:3] == b"GIF":
        ext = "gif"
    else:
        raise ValueError("图片格式不支持（png/jpg/webp/gif）")
    return data, ext


def _fields(row):
    keywords = []
    try:
        keywords = json.loads(row.get("keywords_json") or "[]")
    except Exception:
        keywords = []
    def _arr(field):
        try:
            value = json.loads(row.get(field) or "[]")
            return value if isinstance(value, list) else []
        except Exception:
            return []
    image = _image_url(row.get("image_path"))
    return {
        "id": row["id"], "code": row["id"], "name": row.get("name") or "",
        "template": row.get("template") or "unit", "type": row.get("type") or "步兵单位",
        "nation": row.get("nation") or "04苏联", "nationName": _nation_name(row.get("nation")),
        "cost": row.get("cost"), "actionCost": row.get("action_cost"),
        "attack": row.get("attack"), "defense": row.get("defense"), "hqDefense": row.get("hq_defense"),
        "rarity": row.get("rarity") or "普通", "series": row.get("series") or "基础",
        "text": row.get("text") or "", "keywords": keywords,
        "triggers": _arr("triggers_json"), "effects": _arr("effects_json"), "targets": _arr("targets_json"),
        "playable": bool(row.get("playable") if row.get("playable") is not None else True),
        "image": image, "imagePath": row.get("image_path"), "version": row.get("version") or 1,
        "createdAt": row.get("created_at"), "updatedAt": row.get("updated_at"),
    }


def list_cards():
    rows = store.query("SELECT * FROM diy_cards WHERE deleted_at IS NULL ORDER BY updated_at DESC, created_at DESC")
    return [_fields(row) for row in rows]


def get_card(card_id):
    row = store.one("SELECT * FROM diy_cards WHERE id=? AND deleted_at IS NULL", (card_id,))
    return _fields(row) if row else None


def save_image(card_id, data_url):
    data, ext = _decode_image(data_url)
    if data is None:
        return None
    folder = loc.USER_IMAGES / "diy"
    folder.mkdir(parents=True, exist_ok=True)
    target = folder / (card_id + "." + ext)
    for old in folder.glob(card_id + ".*"):
        try:
            old.unlink()
        except OSError:
            pass
    target.write_bytes(data)
    return "diy/" + target.name


def _as_num(value, default=0, lo=-999, hi=999):
    try:
        x = float(value)
    except (TypeError, ValueError):
        x = float(default)
    if x != x:
        x = float(default)
    return max(lo, min(hi, x))


def save_card(payload, card_id=None):
    if not isinstance(payload, dict):
        raise ValueError("需要 JSON 对象")
    name = str(payload.get("name") or "").strip()
    if not name or len(name) > 60:
        raise ValueError("卡名需为 1–60 字")
    template = payload.get("template") or "unit"
    if template not in VALID_TEMPLATES:
        raise ValueError("模板非法")
    card_type = payload.get("type") or "步兵单位"
    if card_type not in VALID_TYPES:
        raise ValueError("兵种非法")
    nation = payload.get("nation") or "04苏联"
    if nation not in NATION_MAP:
        raise ValueError("国家非法")
    rarity = payload.get("rarity") or "普通"
    if rarity not in VALID_RARITIES:
        rarity = "普通"
    series = payload.get("series") or "基础"
    keywords = payload.get("keywords") or []
    if not isinstance(keywords, list):
        keywords = []
    keywords = [str(k)[:20] for k in keywords][:12]
    existing = store.one("SELECT * FROM diy_cards WHERE id=?", (card_id,)) if card_id else None
    if card_id and not existing:
        raise ValueError("DIY 卡不存在")
    new_id = card_id or next_code()
    version = (existing.get("version") if existing else 0) or 0
    version += 1
    now = _now()
    image_path = existing.get("image_path") if existing else None
    if "image" in payload:
        if payload.get("image"):
            image_path = save_image(new_id, payload.get("image"))
        elif payload.get("removeImage"):
            image_path = None
    fields = {
        "name": name, "nation": nation, "cost": _as_num(payload.get("cost"), 0, 0, 99),
        "action_cost": _as_num(payload.get("actionCost"), 0, 0, 99),
        "attack": _as_num(payload.get("attack"), 0, 0, 99),
        "defense": _as_num(payload.get("defense"), 0, 0, 99),
        "hq_defense": _as_num(payload.get("hqDefense"), 20, 0, 999),
        "rarity": rarity, "type": card_type, "series": series,
        "text": str(payload.get("text") or "")[:2000],
        "keywords_json": json.dumps(keywords, ensure_ascii=False),
        "triggers_json": json.dumps(payload.get("triggers") or [], ensure_ascii=False),
        "effects_json": json.dumps(payload.get("effects") or [], ensure_ascii=False),
        "targets_json": json.dumps(payload.get("targets") or [], ensure_ascii=False),
        "playable": 1 if payload.get("playable", True) else 0,
        "image_path": image_path, "template": template, "version": version,
        "updated_at": now,
    }
    with store.transaction() as conn:
        if existing:
            conn.execute("UPDATE diy_cards SET " + ", ".join(k + "=?" for k in fields) + " WHERE id=?",
                         tuple(fields.values()) + (new_id,))
        else:
            cols = ["id"] + list(fields.keys()) + ["created_at"]
            vals = [new_id] + list(fields.values()) + [now]
            conn.execute("INSERT INTO diy_cards(" + ",".join(cols) + ") VALUES(" + ",".join("?" for _ in cols) + ")", tuple(vals))
        conn.execute("INSERT INTO diy_codes(code, card_id, issued_at, note) VALUES(?,?,?,?) ON CONFLICT(code) DO UPDATE SET card_id=excluded.card_id",
                     (new_id, new_id, now, "P7 保存"))
        conn.execute("INSERT INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                     (new_id + "-v" + str(version), new_id, version, json.dumps(fields, ensure_ascii=False), now))
    cards.refresh_diy()
    return get_card(new_id)


def delete_card(card_id):
    row = store.one("SELECT * FROM diy_cards WHERE id=? AND deleted_at IS NULL", (card_id,))
    if not row:
        return None
    with store.transaction() as conn:
        conn.execute("UPDATE diy_cards SET deleted_at=?, updated_at=? WHERE id=?", (_now(), _now(), card_id))
    cards.refresh_diy()
    return {"ok": True, "id": card_id}


def nations():
    return NATIONS


def keywords():
    return [{"key": k, "definition": "", "kind": "keyword"} for k in KEYWORDS]


def export_zip():
    cards_list = list_cards()
    payload = []
    for card in cards_list:
        item = dict(card)
        image_path = item.pop("image", None)
        payload.append(item)
    manifest = {"schema_version": 1, "app": "卡兹大陆", "kind": "diy", "created_at": _now(), "count": len(payload)}
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("manifest.json", json.dumps(manifest, ensure_ascii=False, indent=2))
        z.writestr("cards.json", json.dumps(payload, ensure_ascii=False, indent=2))
        z.writestr("nations.json", json.dumps(NATIONS, ensure_ascii=False, indent=2))
        z.writestr("keywords.json", json.dumps(KEYWORDS, ensure_ascii=False, indent=2))
        for card in cards_list:
            raw = card.get("imagePath")
            if raw:
                p = loc.USER_IMAGES / raw
                if p.exists():
                    z.write(p, "images/" + p.name)
    return buf.getvalue()


def import_zip(raw):
    try:
        z = zipfile.ZipFile(io.BytesIO(raw))
    except Exception:
        raise ValueError("zip 文件非法")
    try:
        cards_data = json.loads(z.read("cards.json").decode("utf-8"))
    except Exception:
        raise ValueError("zip 缺少 cards.json")
    mapping = {}
    imported = 0
    for item in cards_data[:500]:
        if not isinstance(item, dict):
            continue
        old_id = item.get("id") or item.get("code")
        payload = {
            "name": item.get("name") or "导入卡", "template": item.get("template") or "unit",
            "type": item.get("type") or "步兵单位", "nation": item.get("nation") or "04苏联",
            "cost": item.get("cost"), "actionCost": item.get("actionCost"),
            "attack": item.get("attack"), "defense": item.get("defense"), "hqDefense": item.get("hqDefense"),
            "rarity": item.get("rarity"), "series": item.get("series"), "text": item.get("text"),
            "keywords": item.get("keywords") or [], "playable": item.get("playable", True),
        }
        image_name = item.get("imagePath") or item.get("image")
        if image_name:
            try:
                data = z.read("images/" + os.path.basename(str(image_name)))
                payload["image"] = "data:image/png;base64," + base64.b64encode(data).decode()
            except Exception:
                pass
        try:
            saved = save_card(payload)
            mapping[old_id or saved["id"]] = saved["id"]
            imported += 1
        except Exception:
            continue
    return {"ok": True, "imported": imported, "mapping": mapping}