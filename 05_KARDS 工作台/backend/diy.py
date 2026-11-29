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

    def _num(key, default):
        value = row.get(key)
        return default if value is None else value

    image = _image_url(row.get("image_path"))
    thumb = None
    raw_image = row.get("image_path")
    # 缩略图按卡 id 命名，没插画时也要能找到
    stem = raw_image.rsplit(".", 1)[0] if raw_image else ("diy/" + row["id"])
    if (loc.USER_IMAGES / (stem + "_thumb.png")).exists():
        thumb = _image_url(stem + "_thumb.png")
    return {
        "id": row["id"], "code": row["id"], "name": row.get("name") or "",
        "englishName": row.get("english_name") or "",
        "template": row.get("template") or "unit", "type": row.get("type") or "步兵单位",
        "nation": row.get("nation") or "04苏联", "nationName": _nation_name(row.get("nation")),
        "cost": row.get("cost"), "actionCost": row.get("action_cost"),
        "attack": row.get("attack"), "defense": row.get("defense"), "hqDefense": row.get("hq_defense"),
        "rarity": row.get("rarity") or "普通", "series": row.get("series") or "基础",
        "setIcon": row.get("set_icon") or "基础",
        "flashColor": row.get("flash_color") or "金色", "flashBranch": row.get("flash_branch") or "陆军",
        "showNumber": bool(_num("show_number", 1)),
        "offsetX": _num("offset_x", 0), "offsetY": _num("offset_y", 0),
        "symbolHeight": _num("symbol_height", 1), "overallHeight": _num("overall_height", 1),
        "artScale": _num("art_scale", 1),
        "text": row.get("text") or "", "keywords": keywords,
        "triggers": _arr("triggers_json"), "effects": _arr("effects_json"), "targets": _arr("targets_json"),
        "playable": bool(row.get("playable") if row.get("playable") is not None else True),
        "image": image, "imagePath": row.get("image_path"), "thumb": thumb,
        "version": row.get("version") or 1,
        "createdAt": row.get("created_at"), "updatedAt": row.get("updated_at"),
    }


def _save_thumb(card_id, data_url):
    """416×585 成品缩略；与插画分开存，卡牌库/卡组图用它。"""
    if not data_url:
        return None
    data, _ext = _decode_image(data_url)
    if not data:
        return None
    folder = loc.USER_IMAGES / "diy"
    folder.mkdir(parents=True, exist_ok=True)
    target = folder / (card_id + "_thumb.png")
    target.write_bytes(data)
    return "diy/" + target.name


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


def save_card(payload, card_id=None, conn=None):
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
    # conn 不为空表示整包导入：允许用包里的 16 位码新建（换机/恢复备份的主路径）
    if card_id and not existing and conn is None:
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
    if payload.get("thumb"):
        try:
            _save_thumb(new_id, payload.get("thumb"))
        except ValueError:
            pass
    fields = {
        "name": name, "nation": nation, "cost": _as_num(payload.get("cost"), 0, 0, 99),
        "action_cost": _as_num(payload.get("actionCost"), 0, 0, 99),
        "attack": _as_num(payload.get("attack"), 0, 0, 99),
        "defense": _as_num(payload.get("defense"), 0, 0, 99),
        "hq_defense": _as_num(payload.get("hqDefense"), 20, 0, 999),
        "rarity": rarity, "type": card_type, "series": series,
        "set_icon": str(payload.get("setIcon") or "基础")[:20],
        "english_name": str(payload.get("englishName") or "")[:60],
        "flash_color": str(payload.get("flashColor") or "金色")[:10],
        "flash_branch": str(payload.get("flashBranch") or "陆军")[:10],
        "show_number": 1 if payload.get("showNumber", True) else 0,
        "offset_x": _as_num(payload.get("offsetX"), 0, -300, 300),
        "offset_y": _as_num(payload.get("offsetY"), 0, -500, 300),
        "symbol_height": _as_num(payload.get("symbolHeight"), 1, 0.4, 1.5),
        "overall_height": _as_num(payload.get("overallHeight"), 1, 0.8, 1.15),
        "art_scale": _as_num(payload.get("artScale"), 1, 0.2, 3),
        "text": str(payload.get("text") or "")[:2000],
        "keywords_json": json.dumps(keywords, ensure_ascii=False),
        "triggers_json": json.dumps(payload.get("triggers") or [], ensure_ascii=False),
        "effects_json": json.dumps(payload.get("effects") or [], ensure_ascii=False),
        "targets_json": json.dumps(payload.get("targets") or [], ensure_ascii=False),
        "playable": 1 if payload.get("playable", True) else 0,
        "image_path": image_path, "template": template, "version": version,
        "updated_at": now,
    }

    def _write(cx):
        if existing:
            cx.execute("UPDATE diy_cards SET " + ", ".join(k + "=?" for k in fields) + " WHERE id=?",
                       tuple(fields.values()) + (new_id,))
        else:
            cols = ["id"] + list(fields.keys()) + ["created_at"]
            vals = [new_id] + list(fields.values()) + [now]
            cx.execute("INSERT INTO diy_cards(" + ",".join(cols) + ") VALUES(" + ",".join("?" for _ in cols) + ")", tuple(vals))
        cx.execute("INSERT INTO diy_codes(code, card_id, issued_at, note) VALUES(?,?,?,?) ON CONFLICT(code) DO UPDATE SET card_id=excluded.card_id",
                   (new_id, new_id, now, "P7 保存"))
        cx.execute("INSERT INTO diy_versions(id, card_id, version, fields_json, created_at) VALUES(?,?,?,?,?)",
                   (new_id + "-v" + str(version), new_id, version, json.dumps(fields, ensure_ascii=False), now))

    if conn is not None:          # 供 zip 导入做整包事务
        _write(conn)
        return new_id
    with store.transaction() as cx:
        _write(cx)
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
        item.pop("image", None)
        payload.append(item)
    manifest = {"schema_version": 1, "app": "卡兹大陆", "kind": "diy", "created_at": _now(), "count": len(payload)}
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("manifest.json", json.dumps(manifest, ensure_ascii=False, indent=2))
        z.writestr("cards.json", json.dumps(payload, ensure_ascii=False, indent=2))
        z.writestr("nations.json", json.dumps(NATIONS, ensure_ascii=False, indent=2))
        z.writestr("keywords.json", json.dumps(KEYWORDS, ensure_ascii=False, indent=2))
        z.writestr("README.md", (
            "# 卡兹大陆 · DIY 卡包\n\n"
            "- kind: diy\n- schema_version: 1\n- 卡数: %d\n\n"
            "## 内容\n\n"
            "| 文件 | 说明 |\n|---|---|\n"
            "| manifest.json | 包元信息（schema_version/count/created_at） |\n"
            "| cards.json | 卡片字段；id 即 16 位导入码 |\n"
            "| nations.json | 国家表（代码/名称/图标键） |\n"
            "| keywords.json | 词条表 |\n"
            "| icons/ | 卡面用到的国家图标 |\n"
            "| images/ | 插画原图 |\n\n"
            "导入：同名卡不会覆盖，冲突码自动改号并在报告里给出「旧码 → 新码」与原因。\n"
        ) % len(payload))
        for card in cards_list:
            raw = card.get("imagePath")
            if raw:
                p = loc.USER_IMAGES / raw
                if p.exists():
                    z.write(p, "images/" + p.name)
            thumb = card.get("thumb")
            if thumb:
                tp = loc.USER_IMAGES / thumb[len("/user-images/"):] if thumb.startswith("/user-images/") else None
                if tp and tp.exists():
                    z.write(tp, "images/" + tp.name)
        used = {NATION_MAP.get(c["nation"], {}).get("short") for c in cards_list if c.get("nation") in NATION_MAP}
        for short in sorted(x for x in used if x):
            icon = loc.FRONTEND / "assets" / "nations" / (short + "_k.png")
            if icon.exists():
                z.write(icon, "icons/" + icon.name)
    return buf.getvalue()


def import_zip(raw):
    """整包导入：能保留的码保留，冲突/重复改号；任一步异常整包回滚。"""
    try:
        z = zipfile.ZipFile(io.BytesIO(raw))
    except Exception:
        raise ValueError("zip 文件非法")
    try:
        cards_data = json.loads(z.read("cards.json").decode("utf-8"))
    except Exception:
        raise ValueError("zip 缺少 cards.json")
    if not isinstance(cards_data, list):
        raise ValueError("cards.json 结构非法")
    existing = {r["id"] for r in store.query("SELECT id FROM diy_cards")}
    seen = set(existing)
    mapping = {}
    reasons = {}
    skipped = []
    created = []
    try:
        with store.transaction() as conn:
            for item in cards_data[:500]:
                if not isinstance(item, dict):
                    skipped.append({"code": "", "reason": "条目不是对象"})
                    continue
                old_id = str(item.get("id") or item.get("code") or "")
                keep = len(old_id) == 16 and old_id.isalnum() and old_id.upper() == old_id
                reason = ""
                if keep and old_id in seen:
                    keep = False
                    reason = "码已被占用（本库或包内重复）"
                payload = {
                    "name": item.get("name") or "导入卡", "template": item.get("template") or "unit",
                    "type": item.get("type") or "步兵单位", "nation": item.get("nation") or "04苏联",
                    "cost": item.get("cost"), "actionCost": item.get("actionCost"),
                    "attack": item.get("attack"), "defense": item.get("defense"), "hqDefense": item.get("hqDefense"),
                    "rarity": item.get("rarity"), "series": item.get("series"), "text": item.get("text"),
                    "keywords": item.get("keywords") or [], "playable": item.get("playable", True),
                    "englishName": item.get("englishName"), "setIcon": item.get("setIcon"),
                    "flashColor": item.get("flashColor"), "flashBranch": item.get("flashBranch"),
                    "showNumber": item.get("showNumber", True), "offsetX": item.get("offsetX"),
                    "offsetY": item.get("offsetY"), "symbolHeight": item.get("symbolHeight"),
                    "overallHeight": item.get("overallHeight"),
                }
                image_name = item.get("imagePath") or item.get("image")
                if image_name:
                    try:
                        data = z.read("images/" + os.path.basename(str(image_name)))
                        payload["image"] = "data:image/png;base64," + base64.b64encode(data).decode()
                    except Exception:
                        pass
                thumb_name = item.get("thumb")
                if thumb_name:
                    try:
                        data = z.read("images/" + os.path.basename(str(thumb_name)))
                        payload["thumb"] = "data:image/png;base64," + base64.b64encode(data).decode()
                    except Exception:
                        pass
                try:
                    new_id = save_card(payload, card_id=(old_id if keep else None), conn=conn)
                except Exception as exc:
                    skipped.append({"code": old_id, "reason": str(exc)[:80]})
                    continue
                created.append(new_id)
                seen.add(new_id)
                if old_id:
                    mapping[old_id] = new_id
                    if old_id != new_id:
                        reasons[old_id] = reason or "自动改号"
    except Exception as exc:
        # 事务已回滚；再清掉可能已落盘的图片，避免孤儿文件
        for cid in created:
            for f in (loc.USER_IMAGES / "diy").glob(cid + ".*"):
                try:
                    f.unlink()
                except OSError:
                    pass
        raise ValueError("导入失败，已回滚：" + str(exc))
    cards.refresh_diy()
    truncated = max(0, len(cards_data) - 500)
    if truncated:
        skipped.append({"code": "", "reason": "包内卡数超过 500，已跳过 %d 张" % truncated})
    return {"ok": True, "imported": len(created), "mapping": mapping, "reasons": reasons, "skipped": skipped}


def list_versions(card_id):
    rows = store.query(
        "SELECT id, card_id, version, created_at FROM diy_versions WHERE card_id=? ORDER BY version DESC",
        (card_id,),
    )
    return {"items": [dict(r) for r in rows], "total": len(rows)}


def revert_version(card_id, version):
    row = store.one("SELECT fields_json FROM diy_versions WHERE card_id=? AND version=?", (card_id, version))
    if not row:
        return None
    f = json.loads(row["fields_json"] or "{}")
    payload = {
        "name": f.get("name"), "template": f.get("template"), "type": f.get("type"),
        "nation": f.get("nation"), "cost": f.get("cost"), "actionCost": f.get("action_cost"),
        "attack": f.get("attack"), "defense": f.get("defense"), "hqDefense": f.get("hq_defense"),
        "rarity": f.get("rarity"), "series": f.get("series"), "text": f.get("text"),
        "keywords": json.loads(f.get("keywords_json") or "[]"),
        "playable": bool(f.get("playable")),
        "englishName": f.get("english_name"), "setIcon": f.get("set_icon"),
        "flashColor": f.get("flash_color"), "flashBranch": f.get("flash_branch"),
        "showNumber": bool(f.get("show_number", 1)), "offsetX": f.get("offset_x"), "offsetY": f.get("offset_y"),
        "symbolHeight": f.get("symbol_height"), "overallHeight": f.get("overall_height"),
        "artScale": f.get("art_scale", 1),
    }
    # 回滚 = 用旧快照覆盖当前，并生成新版本号（历史不删）
    return save_card(payload, card_id=card_id)
