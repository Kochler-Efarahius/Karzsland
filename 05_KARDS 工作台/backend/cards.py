# -*- coding: utf-8 -*-
"""cards.py —— 官方卡库只读查询 + P3 卡牌库筛选/详情。

官方库只读（kards.sqlite）；DIY 卡从 user.db 读，二者在内存中合并后过滤。
1646 量级，过滤/排序/分面在 Python 内完成，单次请求毫秒级。
"""
import os
import sqlite3
import urllib.parse

from PIL import Image

import locations as loc
import store

EXPECTED = {"cards": 1646, "relations": 382}
_cache = {}


def connect():
    conn = sqlite3.connect("file:%s?mode=ro" % loc.OFFICIAL_DB.as_posix(), uri=True)
    conn.row_factory = sqlite3.Row
    return conn


def _enum(conn, column):
    rows = conn.execute("SELECT %s AS v, COUNT(*) AS n FROM cards GROUP BY %s ORDER BY %s" % (column, column, column))
    return {r["v"]: r["n"] for r in rows}


def meta(force=False):
    if _cache and not force:
        return _cache
    if not loc.OFFICIAL_DB.exists():
        raise RuntimeError("官方库缺失: %s" % loc.OFFICIAL_DB)
    conn = connect()
    try:
        cards = conn.execute("SELECT COUNT(*) FROM cards").fetchone()[0]
        relations = conn.execute("SELECT COUNT(*) FROM card_relations").fetchone()[0]
        data = {
            "cards": cards,
            "relations": relations,
            "nation": _enum(conn, "nation"),
            "category": _enum(conn, "category"),
            "type": _enum(conn, "type"),
            "rarity": _enum(conn, "rarity"),
            "series": _enum(conn, "series"),
            "pool": _enum(conn, "pool"),
            "variant": _enum(conn, "variant"),
            "playable": conn.execute("SELECT COUNT(*) FROM cards WHERE playable=1").fetchone()[0],
            "hqs": 15,
            "official_version": "v54",
        }
    finally:
        conn.close()
    _cache.update(data)
    return data


def official_health():
    try:
        m = meta()
        ok = m["cards"] == EXPECTED["cards"] and m["relations"] == EXPECTED["relations"]
        return {"ok": ok, "cards": m["cards"], "relations": m["relations"], "expected": EXPECTED}
    except Exception:
        return {"ok": False, "error": "官方库不可用（详见 data/server.log）", "expected": EXPECTED}

# ---------- P3 卡牌库 ----------

NATION_ORDER = ["01德国", "02英国", "03日本", "04苏联", "05美国", "06法国",
                "07意大利", "08波兰", "09芬兰", "10澳新", "11中立"]
SERIES_ORDER = ["基础", "军团", "冬季战争", "忠诚", "战友", "战区", "秘密行动",
                "突破", "血与铁", "海战", "世纪大战", "澳新风暴", "国土阵线", "衍生物", "中立"]
TYPE_ORDER = ["步兵单位", "坦克单位", "火炮单位", "战斗机单位", "轰炸机单位", "指令", "反制"]
RARITY_ORDER = ["铁卡", "铜卡", "银卡", "金卡"]
RELATION_ORDER = ["从属", "老兵", "衍生物"]
POOL_ORDER = ["活跃", "预备", "衍生"]
POOL_LABEL = {"活跃": "现役", "预备": "预备", "衍生": "衍生"}
RELATION_TYPE_MAP = {"从属": "衍生", "老兵": "老兵", "衍生物": "衍生物"}

_index = None
IMAGE_VERSION = "20261128-zh3"


def _thumb_url(source_file):
    return "/thumbs/" + urllib.parse.quote(source_file or "", safe="") + "?v=" + IMAGE_VERSION


def _image_url(image_rel):
    return "/images/" + urllib.parse.quote(image_rel or "", safe="/") + "?v=" + IMAGE_VERSION


def _nation_name(nation):
    if nation and len(nation) > 2 and nation[:2].isdigit():
        return nation[2:]
    return nation or "中立"


def _type_name(card_type):
    if card_type and card_type.endswith("单位"):
        return card_type[:-2]
    return card_type or ""


def _load_official():
    conn = connect()
    try:
        rows = conn.execute(
            "SELECT id, name, official_name, english, nation, cost, action_cost, rarity, type, series,"
            " category, variant, playable, pool, attack, defense, import_code, image_rel,"
            " source_file, text_flat, base_card, designer FROM cards"
        ).fetchall()
        rels = conn.execute(
            "SELECT source, target, type, source_name, target_name FROM card_relations"
        ).fetchall()
        keywords = conn.execute(
            "SELECT card_id, keyword, position FROM card_keywords ORDER BY card_id, position"
        ).fetchall()
    finally:
        conn.close()

    rel_sets = {}
    for rel in rels:
        for end in (rel["source"], rel["target"]):
            rel_sets.setdefault(end, set()).add(rel["type"])
    kw_map = {}
    for row in keywords:
        kw_map.setdefault(row["card_id"], []).append(row["keyword"])

    cards = []
    for row in rows:
        flags = set()
        for rel_label, rel_type in RELATION_TYPE_MAP.items():
            if rel_type in rel_sets.get(row["id"], ()) or (
                rel_label == "老兵" and row["category"] == "老兵"
            ) or (rel_label == "衍生物" and row["category"] == "衍生物"):
                flags.add(rel_label)
        card = {
            "id": row["id"],
            "name": row["name"],
            "english": row["english"] or "",
            "nation": row["nation"],
            "nationName": _nation_name(row["nation"]),
            "cost": row["cost"],
            "actionCost": row["action_cost"],
            "rarity": row["rarity"],
            "type": row["type"],
            "typeName": _type_name(row["type"]),
            "series": row["series"],
            "category": row["category"],
            "variant": row["variant"],
            "playable": bool(row["playable"]),
            "pool": row["pool"],
            "attack": row["attack"],
            "defense": row["defense"],
            "importCode": row["import_code"],
            "image": _image_url(row["image_rel"]),
            "thumb": _thumb_url(row["source_file"]),
            "text": row["text_flat"] or "",
            "keywords": kw_map.get(row["id"], []),
            "relations": sorted(flags),
            "designer": row["designer"] or "",
            "isDiy": False,
        }
        cards.append(card)
    return cards


def _load_diy():
    try:
        rows = store.query(
            "SELECT id, name, nation, cost, action_cost, attack, defense, rarity, type, series,"
            ' "text", keywords_json, playable, image_path FROM diy_cards WHERE deleted_at IS NULL'
        )
    except Exception:
        return []
    out = []
    for row in rows:
        image = row["image_path"] or ""
        if image and not image.startswith("/"):
            image = "/user-images/" + urllib.parse.quote(image, safe="/")
        # 成品卡缩略（416×585）优先；没有缩略时退回插画
        thumb = ""
        stem = row["image_path"].rsplit(".", 1)[0] if row["image_path"] else ("diy/" + row["id"])
        if True:
            cand = stem + "_thumb.png"
            if (loc.USER_IMAGES / cand).exists():
                thumb = "/user-images/" + urllib.parse.quote(cand, safe="/")
        if not thumb:
            thumb = image
        out.append({
            "id": row["id"],
            "name": row["name"] or "(未命名 DIY)",
            "english": "",
            "nation": row["nation"] or "DIY",
            "nationName": _nation_name(row["nation"]) if row["nation"] else "DIY",
            "cost": row["cost"],
            "actionCost": row["action_cost"],
            "rarity": row["rarity"] or "铁卡",
            "type": row["type"] or "步兵单位",
            "typeName": _type_name(row["type"]),
            "series": row["series"] or "DIY",
            "category": "DIY",
            "variant": "无",
            "playable": bool(row["playable"]) if row["playable"] is not None else True,
            "pool": "DIY",
            "attack": row["attack"],
            "defense": row["defense"],
            "importCode": row["id"],
            "image": thumb or image,
            "thumb": thumb or image,
            "text": row["text"] or "",
            "keywords": [],
            "relations": [],
            "designer": "",
            "isDiy": True,
        })
    return out


def index():
    """全部卡（官方 + DIY），加载一次后缓存；DIY 每次请求前刷新。"""
    global _index
    if _index is None:
        _index = _load_official()
    official = _index
    diy = _load_diy()
    return official + diy


def refresh_diy():
    """P7 DIY 写库后调用，保证卡牌库看到最新 DIY 卡。"""
    return index()


def _split(query, key):
    values = []
    for raw in query.get(key, []):
        for part in str(raw).split(","):
            part = part.strip()
            if part:
                values.append(part)
    return values


def _one(query, key, default=None):
    values = query.get(key)
    return values[-1] if values else default


def parse_filters(query):
    return {
        "q": (_one(query, "q") or "").strip().casefold(),
        "mode": _one(query, "mode", "official"),
        "cost": {int(x) for x in _split(query, "cost") if x.isdigit()},
        "series": set(_split(query, "series")),
        "nation": set(_split(query, "nation")),
        "rarity": set(_split(query, "rarity")),
        "type": set(_split(query, "type")),
        "relation": set(_split(query, "relation")),
        "pool": set(_split(query, "pool")),
        "playable": _one(query, "playable"),
        "inverse": _one(query, "inverse") in ("1", "true", "yes"),
        "sort": _one(query, "sort", "cost"),
    }


def _match(card, f, skip=None):
    mode = f["mode"]
    if mode == "diy" and not card["isDiy"]:
        return False
    if mode == "official" and card["isDiy"]:
        return False
    if skip != "q" and f["q"]:
        needle = f["q"]
        if needle not in card["name"].casefold() and needle not in card["english"].casefold() and needle not in card["text"].casefold():
            return False
    def selected(value, chosen):
        if not chosen:
            return True
        hit = value in chosen
        return (not hit) if f["inverse"] else hit

    if skip != "cost" and not selected(card["cost"], f["cost"]):
        return False
    if skip != "series" and not selected(card["series"], f["series"]):
        return False
    if skip != "nation" and not selected(card["nation"], f["nation"]):
        return False
    if skip != "rarity" and not selected(card["rarity"], f["rarity"]):
        return False
    if skip != "type" and not selected(card["type"], f["type"]):
        return False
    if skip != "pool" and not selected(card["pool"], f["pool"]):
        return False
    if skip != "relation" and f["relation"]:
        hit = bool(set(card["relations"]) & f["relation"])
        if (not hit) if f["inverse"] else hit:
            pass
        else:
            return False
    if f["playable"] in ("0", "1"):
        want = f["playable"] == "1"
        if card["playable"] != want:
            return False
    return True


def _sort_cards(cards, sort):
    rarity_rank = {name: i for i, name in enumerate(RARITY_ORDER)}
    type_rank = {name: i for i, name in enumerate(TYPE_ORDER)}
    if sort == "cost-desc":
        return sorted(cards, key=lambda c: (-(c["cost"] or 0), c["name"]))
    if sort == "name":
        return sorted(cards, key=lambda c: (c["name"], c["cost"] or 0))
    if sort == "rarity":
        return sorted(cards, key=lambda c: (rarity_rank.get(c["rarity"], 9), c["cost"] or 0, c["name"]))
    if sort == "type":
        return sorted(cards, key=lambda c: (type_rank.get(c["type"], 9), c["cost"] or 0, c["name"]))
    return sorted(cards, key=lambda c: (c["cost"] if c["cost"] is not None else 99, c["name"]))


def _public(card):
    return {
        "id": card["id"],
        "name": card["name"],
        "english": card["english"],
        "nation": card["nation"],
        "nationName": card["nationName"],
        "cost": card["cost"],
        "actionCost": card["actionCost"],
        "rarity": card["rarity"],
        "type": card["type"],
        "typeName": card["typeName"],
        "series": card["series"],
        "category": card["category"],
        "pool": card["pool"],
        "playable": card["playable"],
        "attack": card["attack"],
        "defense": card["defense"],
        "image": card["image"],
        "thumb": card["thumb"],
        "importCode": card["importCode"],
        "relations": card["relations"],
        "isDiy": card["isDiy"],
    }


def _facet(cards, value_of, order=None, label_of=None):
    counts = {}
    for card in cards:
        key = value_of(card)
        if key is None:
            continue
        counts[key] = counts.get(key, 0) + 1
    keys = order if order else sorted(counts.keys(), key=lambda x: (-counts[x], str(x)))
    out = []
    for key in keys:
        if key not in counts and key not in (order or []):
            continue
        out.append({
            "value": key,
            "label": label_of(key) if label_of else key,
            "count": counts.get(key, 0),
        })
    return out


def list_cards(query):
    filters = parse_filters(query)
    all_cards = index()
    matched = [c for c in all_cards if _match(c, filters)]

    # 分面：每个维度在「其余筛选已生效」的集合上计数
    relation_counts = []
    for label in RELATION_ORDER:
        sub = [c for c in all_cards if _match(c, filters, skip="relation") and label in c["relations"]]
        relation_counts.append({"value": label, "label": label, "count": len(sub)})

    facets = {
        "cost": _facet([c for c in all_cards if _match(c, filters, skip="cost")], lambda c: c["cost"],
                       order=sorted({c["cost"] for c in all_cards}),
                       label_of=lambda v: str(v)),
        "series": _facet([c for c in all_cards if _match(c, filters, skip="series")], lambda c: c["series"],
                         order=[s for s in SERIES_ORDER if any(c["series"] == s for c in all_cards)]),
        "nation": _facet([c for c in all_cards if _match(c, filters, skip="nation")], lambda c: c["nation"],
                         order=[n for n in NATION_ORDER if any(c["nation"] == n for c in all_cards)],
                         label_of=_nation_name),
        "rarity": _facet([c for c in all_cards if _match(c, filters, skip="rarity")], lambda c: c["rarity"],
                         order=RARITY_ORDER),
        "type": _facet([c for c in all_cards if _match(c, filters, skip="type")], lambda c: c["type"],
                       order=TYPE_ORDER, label_of=_type_name),
        "pool": _facet([c for c in all_cards if _match(c, filters, skip="pool")], lambda c: c["pool"],
                       order=POOL_ORDER, label_of=lambda v: POOL_LABEL.get(v, v)),
        "relation": relation_counts,
    }

    sorted_cards = _sort_cards(matched, filters["sort"])
    try:
        limit = max(1, min(2000, int(_one(query, "limit", 2000))))
    except ValueError:
        limit = 2000
    try:
        offset = max(0, int(_one(query, "offset", 0)))
    except ValueError:
        offset = 0
    page = sorted_cards[offset:offset + limit]

    return {
        "items": [_public(c) for c in page],
        "total": len(sorted_cards),
        "limit": limit,
        "offset": offset,
        "facets": facets,
        "mode": filters["mode"],
        "filters": {
            "q": _one(query, "q", "") or "",
            "cost": sorted(filters["cost"]),
            "series": sorted(filters["series"]),
            "nation": sorted(filters["nation"]),
            "rarity": sorted(filters["rarity"]),
            "type": sorted(filters["type"]),
            "pool": sorted(filters["pool"]),
            "relation": sorted(filters["relation"]),
            "inverse": filters["inverse"],
        },
    }


def random_cards(count=24):
    """随机不重复官方卡（首页背景用）。ORDER BY RANDOM 保证 id 唯一。"""
    try:
        count = max(1, min(60, int(count)))
    except (TypeError, ValueError):
        count = 24
    conn = connect()
    try:
        rows = conn.execute("SELECT id FROM cards ORDER BY RANDOM() LIMIT ?", (count,)).fetchall()
    finally:
        conn.close()
    lookup = {c["id"]: c for c in index() if not c["isDiy"]}
    items = [_public(lookup[row["id"]]) for row in rows if row["id"] in lookup]
    return {"items": items, "total": len(items), "limit": count, "offset": 0}


def detail(card_id):
    card = next((c for c in index() if c["id"] == card_id), None)
    if card is None:
        return None
    related = []
    conn = connect()
    try:
        rows = conn.execute(
            "SELECT source, target, type, source_name, target_name FROM card_relations"
            " WHERE source=? OR target=?", (card_id, card_id)
        ).fetchall()
    finally:
        conn.close()
    lookup = {c["id"]: c for c in index()}
    seen = set()
    for row in rows:
        other_id = row["target"] if row["source"] == card_id else row["source"]
        if other_id in seen:
            continue
        seen.add(other_id)
        other = lookup.get(other_id)
        related.append({
            "id": other_id,
            "name": other["name"] if other else (row["target_name"] if row["source"] == card_id else row["source_name"]),
            "type": row["type"],
            "direction": "out" if row["source"] == card_id else "in",
            "nationName": other["nationName"] if other else "",
            "cost": other["cost"] if other else None,
            "thumb": other["thumb"] if other else "",
            "isDiy": False,
        })
    payload = dict(card)
    payload["related"] = related
    return payload

# ---------- 卡图文件与卡牌大览裁切 ----------

def image_file(card_id):
    """返回卡面原图路径（官方或 DIY），找不到返回 None。"""
    try:
        row = connect().execute(
            "SELECT image_rel FROM cards WHERE id=?", (card_id,)
        ).fetchone()
    except Exception:
        row = None
    if row and row["image_rel"]:
        path = loc.IMAGES / row["image_rel"]
        if path.exists():
            return path
    try:
        row = store.one(
            "SELECT id, image_path FROM diy_cards WHERE id=? AND deleted_at IS NULL", (card_id,)
        )
    except Exception:
        row = None
    if row and row.get("image_path"):
            path = loc.IMAGES / row["image_path"]
            if path.exists():
                return path
            path = loc.USER_IMAGES / row["image_path"]
            if path.exists():
                return path
    return None


def thumb_file(card_id):
    """DIY 成品卡缩略（416×585）。卡组图/卡牌库大览用它；大览插画裁切仍走 image_file。"""
    try:
        row = store.one(
            "SELECT id, image_path FROM diy_cards WHERE id=? AND deleted_at IS NULL", (card_id,)
        )
    except Exception:
        return None
    if not row:
        return None
    stem = row["image_path"].rsplit(".", 1)[0] if row.get("image_path") else ("diy/" + row["id"])
    path = loc.USER_IMAGES / (stem + "_thumb.png")
    return path if path.exists() else None

def art_crop(card_id):
    """按方案 D23 裁切纯卡图：横向 7%–93%、纵向 14.5%–57.5%，缓存到 data/cache/art。"""
    src = image_file(card_id)
    if src is None:
        return None
    loc.CACHE_ART.mkdir(parents=True, exist_ok=True)
    dest = loc.CACHE_ART / (card_id + ".jpg")
    if dest.exists() and dest.stat().st_mtime >= src.stat().st_mtime:
        return dest
    im = Image.open(src).convert("RGB")
    w, h = im.size
    box = (int(w * 0.07), int(h * 0.145), int(w * 0.93), int(h * 0.575))
    crop = im.crop(box).resize((152, 160), Image.LANCZOS)
    crop.save(dest, "JPEG", quality=90, optimize=True)
    return dest