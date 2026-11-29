# -*- coding: utf-8 -*-
"""decks.py —— 卡组 CRUD、校验、代码/文本导入导出（P4）。

官方卡组规则复用 03_系统/转录/scripts/{deck,kards_code,hq}.py，不改这些脚本；
用户数据写 data/user.db 的 decks / deck_cards / trash。
"""
import json
import re
import sys
import uuid
from datetime import datetime

import cards
import hqs
import locations as loc
import store

if str(loc.SCRIPTS) not in sys.path:
    sys.path.insert(0, str(loc.SCRIPTS))
import kards_code  # noqa: E402
import deck as deck_rules  # noqa: E402

NATIONS = ["01德国", "02英国", "03日本", "04苏联", "05美国",
           "06法国", "07意大利", "08波兰", "09芬兰", "10澳新"]
SHORT = {n: n[2:] for n in NATIONS}
MODES = ("official", "diy")
LIMIT_NAMES = {"铁卡": 4, "铜卡": 3, "银卡": 2, "金卡": 1}
DIY_SEG = "|DIY|"


def _now():
    return datetime.now().strftime("%Y-%m-%dT%H:%M:%S")


def _new_id():
    return "d_" + uuid.uuid4().hex[:14]


def _as_int(value, default=0):
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


# ---------- 基础查询 ----------

def _card_index():
    return {c["id"]: c for c in cards.index()}


def _card_summary(card):
    if not card:
        return None
    return {
        "id": card["id"], "name": card["name"], "english": card.get("english", ""),
        "nation": card["nation"], "nationName": card.get("nationName", ""),
        "cost": card.get("cost"), "actionCost": card.get("actionCost"),
        "rarity": card.get("rarity"), "type": card.get("type"), "typeName": card.get("typeName", ""),
        "series": card.get("series"), "category": card.get("category"),
        "playable": bool(card.get("playable")), "importCode": card.get("importCode"),
        "thumb": card.get("thumb"), "image": card.get("image"),
        "art": "/art/" + card["id"] + ".jpg", "isDiy": bool(card.get("isDiy")),
    }


def _counts(deck_id):
    rows = store.query("SELECT card_id, count, missing FROM deck_cards WHERE deck_id=?", (deck_id,))
    return {r["card_id"]: {"count": _as_int(r["count"]), "missing": _as_int(r["missing"])} for r in rows}


def _hq_for(row):
    hq = hqs.get_hq(row.get("hq_code")) if row.get("hq_code") else None
    if hq is None:
        hq = hqs.default_hq(row.get("main_nation"))
    return hq


def _validation(row, counts):
    by_id = _card_index()
    card_list = list(by_id.values())
    plain = {cid: info["count"] for cid, info in counts.items()}
    hq = _hq_for(row)
    deck_obj = {
        "mainNation": row.get("main_nation"),
        "allyNation": row.get("ally_nation"),
        "counts": plain,
        "hq": hq,
    }
    result = deck_rules.validate(deck_obj, card_list)
    total = result.get("total", 0)
    ally = result.get("allyCount", 0)
    main_count = max(0, total - ally) + (1 if hq else 0)
    mode = row.get("mode") or "official"
    errors = list(result.get("errors") or [])
    warnings = list(result.get("warnings") or [])
    if mode == "diy":
        errors = [e for e in errors if not e.startswith("主卡应为 39 张")]
        main_cap = _as_int(row.get("main_cap"), 28)
        ally_cap = _as_int(row.get("ally_cap"), 12)
        total_cap = main_cap + ally_cap
        if main_count > main_cap:
            errors.append("主国卡超过上限: %d/%d" % (main_count, main_cap))
        if ally > ally_cap:
            errors.append("盟国卡超过上限: %d/%d" % (ally, ally_cap))
        if total + 1 > total_cap:
            errors.append("总卡数超过上限: %d/%d" % (total + 1, total_cap))
        if row.get("ally_gold_allowed"):
            errors = [e for e in errors if not e.startswith("盟国金卡")]
    else:
        main_cap = 28
        ally_cap = 12
        total_cap = 40
    missing = [cid for cid, info in counts.items() if cid not in by_id]
    for cid in missing:
        warnings.append("缺失卡: " + cid)
    return {
        "mainNation": row.get("main_nation"),
        "allyNation": row.get("ally_nation"),
        "hq": ({"code": hq.get("code"), "name": hq.get("name"), "nation": hq.get("nation")} if hq else None),
        "total": total, "mainCount": main_count, "allyCount": ally,
        "totalWithHq": total + (1 if hq else 0),
        "mainCap": main_cap, "allyCap": ally_cap, "totalCap": total_cap,
        "errors": errors, "warnings": warnings,
        "curve": result.get("curve") or {}, "types": result.get("types") or {},
        "rarities": result.get("rarities") or {},
    }


def _deck_dict(row, counts):
    by_id = _card_index()
    hq = _hq_for(row)
    ordered = sorted(counts.items(), key=lambda kv: ((by_id.get(kv[0]) or {}).get("cost") if by_id.get(kv[0]) else 99, (by_id.get(kv[0]) or {}).get("name") or kv[0]))
    card_rows = []
    for cid, info in ordered:
        card = by_id.get(cid)
        summary = _card_summary(card)
        if summary is None:
            summary = {"id": cid, "name": "缺失卡 " + cid, "missing": True, "art": None, "thumb": None,
                       "nation": None, "nationName": "", "cost": None, "rarity": None, "type": None,
                       "typeName": "", "playable": False, "importCode": "", "isDiy": False}
        summary["missing"] = bool(summary.get("missing") or info.get("missing"))
        card_rows.append({"cardId": cid, "count": info["count"], "missing": summary["missing"], "card": summary})
    return {
        "id": row["id"], "name": row["name"], "mode": row.get("mode") or "official",
        "mainNation": row.get("main_nation"), "mainName": SHORT.get(row.get("main_nation"), row.get("main_nation") or ""),
        "allyNation": row.get("ally_nation"), "allyName": SHORT.get(row.get("ally_nation"), row.get("ally_nation") or ""),
        "hqCode": (hq or {}).get("code"), "hqName": (hq or {}).get("name"),
        "highlighted": bool(row.get("highlighted")), "mainCap": row.get("main_cap"), "allyCap": row.get("ally_cap"),
        "allyGoldAllowed": bool(row.get("ally_gold_allowed")),
        "createdAt": row.get("created_at"), "updatedAt": row.get("updated_at"),
        "cards": card_rows,
        "counts": {cid: info["count"] for cid, info in counts.items()},
        "validation": _validation(row, counts),
    }


def _summary_row(row):
    hq = _hq_for(row)
    count = store.one("SELECT COALESCE(SUM(count),0) AS n FROM deck_cards WHERE deck_id=?", (row["id"],))
    return {
        "id": row["id"], "name": row["name"], "mode": row.get("mode") or "official",
        "mainNation": row.get("main_nation"), "mainName": SHORT.get(row.get("main_nation"), row.get("main_nation") or ""),
        "allyNation": row.get("ally_nation"), "allyName": SHORT.get(row.get("ally_nation"), row.get("ally_nation") or ""),
        "hqName": (hq or {}).get("name"), "highlighted": bool(row.get("highlighted")),
        "cardCount": _as_int((count or {}).get("n")),
        "totalWithHq": _as_int((count or {}).get("n")) + (1 if hq else 0),
        "updatedAt": row.get("updated_at"),
    }


# ---------- 列表 / 读取 ----------

def list_decks(query):
    mode = (query.get("mode") or [None])[-1]
    main = (query.get("main") or [None])[-1]
    ally = (query.get("ally") or [None])[-1]
    pool = (query.get("pool") or [None])[-1]
    inverse = (query.get("inverse") or [""])[-1] in ("1", "true", "yes")
    q = ((query.get("q") or [""])[-1] or "").strip()
    highlighted = (query.get("highlighted") or [""])[-1]
    sort = (query.get("sort") or ["updated"])[-1]
    where = ["d.deleted_at IS NULL"]
    args = []
    if mode:
        where.append("d.mode=?")
        args.append(mode)
    if main:
        where.append("d.main_nation!=?" if inverse else "d.main_nation=?")
        args.append(main)
    if ally:
        where.append("d.ally_nation!=?" if inverse else "d.ally_nation=?")
        args.append(ally)
    if q:
        where.append("d.name LIKE ?")
        args.append("%" + q + "%")
    if highlighted in ("1", "true"):
        where.append("d.highlighted=1")
    order = "d.highlighted DESC, d.updated_at DESC"
    if sort == "created":
        order = "d.highlighted DESC, d.created_at DESC"
    elif sort == "name":
        order = "d.highlighted DESC, d.name ASC"
    rows = store.query(
        "SELECT d.* FROM decks d WHERE " + " AND ".join(where) + " ORDER BY " + order, tuple(args)
    )
    items = [_summary_row(r) for r in rows]
    if pool:
        by_id = _card_index()
        kept = []
        for item in items:
            used = store.query("SELECT card_id FROM deck_cards WHERE deck_id=?", (item["id"],))
            matched = any((by_id.get(row["card_id"]) or {}).get("pool") == pool for row in used)
            if inverse:
                matched = not matched
            if matched:
                kept.append(item)
        items = kept
    return {"items": items, "total": len(items), "limit": len(items), "offset": 0}


def get_deck(deck_id):
    row = store.one("SELECT * FROM decks WHERE id=?", (deck_id,))
    if row is None or row.get("deleted_at"):
        return None
    counts = _counts(deck_id)
    deck = _deck_dict(row, counts)
    deck.update(_code_text(deck, counts))
    return deck


# ---------- 代码/文本 ----------

def _build_code_text(deck, counts):
    by_id = _card_index()
    official_counts = {cid: n for cid, n in counts.items()
                       if (by_id.get(cid) or {}).get("isDiy") is False and (by_id.get(cid) or {}).get("importCode")}
    diy_counts = {cid: n for cid, n in counts.items() if (by_id.get(cid) or {}).get("isDiy")}
    deck_obj = {"mainNation": deck.get("mainNation"), "allyNation": deck.get("allyNation"),
                "counts": {cid: n["count"] for cid, n in official_counts.items()},
                "hq": hqs.get_hq(deck.get("hqCode")) or hqs.default_hq(deck.get("mainNation"))}
    code = None
    code_err = []
    try:
        code, code_err = kards_code.build_code(deck_obj, list(by_id.values()))
    except Exception as exc:
        code_err = [str(exc)]
    if code and diy_counts:
        regions = ["", "", "", ""]
        for cid, info in diy_counts.items():
            n = int(info["count"] if isinstance(info, dict) else info)
            q, r = divmod(n, 4)
            if r:
                regions[r - 1] += cid
            regions[3] += cid * q
        code = code + DIY_SEG + ";".join(regions)
    text = ""
    try:
        deck_obj_with_cards = dict(deck_obj)
        deck_obj_with_cards["cards"] = list(by_id.values())
        text = kards_code.format_text(deck_obj_with_cards)
    except Exception:
        text = ""
    return {"code": code, "codeErrors": code_err, "text": text}


def _code_text(deck, counts):
    return _build_code_text(deck, counts)


# ---------- 写操作 ----------

def _next_name(main_nation):
    short = SHORT.get(main_nation, main_nation or "新")
    names = [r["name"] for r in store.query("SELECT name FROM decks WHERE deleted_at IS NULL")]
    pat = re.compile(re.escape(short) + r"卡组\s*(\d+)$")
    nums = [int(m.group(1)) for m in (pat.search(n) for n in names) if m]
    return "%s卡组 %d" % (short, (max(nums) if nums else 0) + 1)


def _bump_name(name):
    m = re.search(r"^(.*?)(\d+)$", name or "")
    if m:
        return m.group(1) + str(int(m.group(2)) + 1)
    return (name or "卡组") + " 2"


def create_deck(payload):
    if not isinstance(payload, dict):
        raise ValueError("需要 JSON 对象")
    mode = payload.get("mode") or "official"
    if mode not in MODES:
        raise ValueError("卡组模式非法")
    main = payload.get("mainNation")
    ally = payload.get("allyNation")
    if main not in NATIONS or ally not in NATIONS:
        raise ValueError("主国/盟国非法")
    if main == ally:
        raise ValueError("主国与盟国不能相同")
    name = (payload.get("name") or "").strip() or _next_name(main)
    if len(name) > 100:
        raise ValueError("卡组名过长")
    hq = hqs.get_hq(payload.get("hqCode")) if payload.get("hqCode") else hqs.default_hq(main)
    if hq is None or hq.get("nation") != main:
        hq = hqs.default_hq(main)
    deck_id = _new_id()
    now = _now()
    with store.transaction() as conn:
        conn.execute(
            "INSERT INTO decks(id,name,mode,main_nation,ally_nation,hq_code,format,code,notes,highlighted,"
            "main_cap,ally_cap,ally_gold_allowed,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (deck_id, name, mode, main, ally, (hq or {}).get("code"), "standard", None, "",
             0, _as_int(payload.get("mainCap"), 28), _as_int(payload.get("allyCap"), 12),
             1 if payload.get("allyGoldAllowed") else 0, now, now),
        )
    return get_deck(deck_id)


def save_deck(deck_id, payload):
    row = store.one("SELECT * FROM decks WHERE id=? AND deleted_at IS NULL", (deck_id,))
    if row is None:
        return None
    if not isinstance(payload, dict):
        raise ValueError("需要 JSON 对象")
    name = payload.get("name")
    if name is not None:
        name = str(name).strip()
        if not name or len(name) > 100:
            raise ValueError("卡组名需为 1–100 字")
    else:
        name = row["name"]
    updates = {"name": name}
    if "highlighted" in payload:
        updates["highlighted"] = 1 if payload.get("highlighted") else 0
    if "mainCap" in payload:
        updates["main_cap"] = max(0, min(40, _as_int(payload.get("mainCap"), 28)))
    if "allyCap" in payload:
        updates["ally_cap"] = max(0, min(40, _as_int(payload.get("allyCap"), 12)))
    if "allyGoldAllowed" in payload:
        updates["ally_gold_allowed"] = 1 if payload.get("allyGoldAllowed") else 0
    counts = None
    if "cards" in payload:
        raw = payload.get("cards") or []
        counts = {}
        for item in raw:
            if not isinstance(item, dict):
                continue
            cid = item.get("cardId") or item.get("id")
            n = max(0, min(9, _as_int(item.get("count"), 0)))
            if cid and n:
                counts[cid] = n
    with store.transaction() as conn:
        fields = ", ".join(k + "=?" for k in updates)
        conn.execute("UPDATE decks SET " + fields + ", updated_at=? WHERE id=?",
                     tuple(updates.values()) + (_now(), deck_id))
        if counts is not None:
            conn.execute("DELETE FROM deck_cards WHERE deck_id=?", (deck_id,))
            for cid, n in counts.items():
                conn.execute("INSERT INTO deck_cards(deck_id,card_id,count,missing,cart_order) VALUES(?,?,?,?,NULL)",
                             (deck_id, cid, n, 0))
    # 缺卡标记由读取时按官方卡库判定
    return get_deck(deck_id)


def patch_cards(deck_id, body):
    row = store.one("SELECT * FROM decks WHERE id=? AND deleted_at IS NULL", (deck_id,))
    if row is None:
        return None
    if not isinstance(body, dict):
        raise ValueError("需要 JSON 对象")
    if "order" in body and isinstance(body.get("order"), list):
        with store.transaction() as conn:
            for idx, cid in enumerate(body["order"]):
                conn.execute("UPDATE deck_cards SET cart_order=? WHERE deck_id=? AND card_id=?", (idx, deck_id, cid))
            conn.execute("UPDATE decks SET updated_at=? WHERE id=?", (_now(), deck_id))
        return get_deck(deck_id)
    cid = body.get("cardId") or body.get("card_id")
    if not cid:
        raise ValueError("缺少 cardId")
    current = store.one("SELECT count FROM deck_cards WHERE deck_id=? AND card_id=?", (deck_id, cid))
    before = _as_int((current or {}).get("count"), 0)
    if "count" in body:
        n = _as_int(body.get("count"), before)
    else:
        n = before + _as_int(body.get("delta"), 0)
    n = max(0, min(9, n))
    with store.transaction() as conn:
        if n <= 0:
            conn.execute("DELETE FROM deck_cards WHERE deck_id=? AND card_id=?", (deck_id, cid))
        else:
            conn.execute(
                "INSERT INTO deck_cards(deck_id,card_id,count,missing,cart_order) VALUES(?,?,?,?,NULL) "
                "ON CONFLICT(deck_id,card_id) DO UPDATE SET count=excluded.count",
                (deck_id, cid, n, 0),
            )
        conn.execute("UPDATE decks SET updated_at=? WHERE id=?", (_now(), deck_id))
    return get_deck(deck_id)


def clone_deck(deck_id):
    row = store.one("SELECT * FROM decks WHERE id=? AND deleted_at IS NULL", (deck_id,))
    if row is None:
        return None
    new_id = _new_id()
    now = _now()
    with store.transaction() as conn:
        conn.execute(
            "INSERT INTO decks(id,name,mode,main_nation,ally_nation,hq_code,format,code,notes,highlighted,"
            "main_cap,ally_cap,ally_gold_allowed,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (new_id, _bump_name(row["name"]), row["mode"], row["main_nation"], row["ally_nation"],
             row["hq_code"], row.get("format"), None, row.get("notes") or "", 0,
             row.get("main_cap"), row.get("ally_cap"), row.get("ally_gold_allowed"), now, now),
        )
        for card in store.query("SELECT card_id,count,missing,cart_order FROM deck_cards WHERE deck_id=?", (deck_id,)):
            conn.execute("INSERT INTO deck_cards(deck_id,card_id,count,missing,cart_order) VALUES(?,?,?,?,?)",
                         (new_id, card["card_id"], card["count"], card["missing"], card.get("cart_order")))
    return get_deck(new_id)


def soft_delete(deck_id):
    now = _now()
    with store.transaction() as conn:
        # 原子条件更新：并发删除只有一个调用能命中 rowcount=1，其余返回 404
        cur = conn.execute(
            "UPDATE decks SET deleted_at=?, updated_at=? WHERE id=? AND deleted_at IS NULL",
            (now, now, deck_id),
        )
        if cur.rowcount == 0:
            return None
        row = conn.execute("SELECT * FROM decks WHERE id=?", (deck_id,)).fetchone()
        cards_rows = [dict(r) for r in conn.execute("SELECT * FROM deck_cards WHERE deck_id=?", (deck_id,)).fetchall()]
        snapshot = json.dumps({"deck": dict(row), "cards": cards_rows}, ensure_ascii=False)
        conn.execute(
            "INSERT INTO trash(id,entity_type,entity_id,snapshot_json,deleted_at) VALUES(?,?,?,?,?)",
            ("t_" + uuid.uuid4().hex[:14], "deck", deck_id, snapshot, now),
        )
    return {"ok": True, "id": deck_id}


def restore_deck(deck_id):
    row = store.one("SELECT id FROM decks WHERE id=? AND deleted_at IS NOT NULL", (deck_id,))
    if row is None:
        return None
    with store.transaction() as conn:
        conn.execute("UPDATE decks SET deleted_at=NULL, updated_at=? WHERE id=?", (_now(), deck_id))
        conn.execute("DELETE FROM trash WHERE entity_type='deck' AND entity_id=?", (deck_id,))
    return get_deck(deck_id)


def purge_deck(deck_id):
    row = store.one("SELECT id FROM decks WHERE id=?", (deck_id,))
    if row is None:
        return None
    with store.transaction() as conn:
        conn.execute("DELETE FROM deck_cards WHERE deck_id=?", (deck_id,))
        conn.execute("DELETE FROM trash WHERE entity_type='deck' AND entity_id=?", (deck_id,))
        conn.execute("DELETE FROM decks WHERE id=?", (deck_id,))
    return {"ok": True, "id": deck_id}


def list_trash():
    rows = store.query("SELECT id,name,main_nation,ally_nation,deleted_at FROM decks WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC")
    return {"items": [{"id": r["id"], "name": r["name"], "mainNation": r["main_nation"],
                       "allyNation": r["ally_nation"], "deletedAt": r["deleted_at"]} for r in rows],
            "total": len(rows), "limit": len(rows), "offset": 0}


# ---------- 导入 ----------

def _parse_diy_segment(seg):
    counts = {}
    errors = []
    by_diy = {}
    try:
        for r in store.query("SELECT id, name FROM diy_cards WHERE deleted_at IS NULL"):
            by_diy[r["id"]] = r
    except Exception:
        by_diy = {}
    regions = seg.split(";")
    for i, region in enumerate(regions[:4]):
        region = region.strip()
        if len(region) % 16 != 0:
            errors.append("DIY 区域 %d 长度不是 16 的倍数" % (i + 1))
        for j in range(0, len(region) - 15, 16):
            code = region[j:j + 16]
            if not re.match(r"^[0-9A-Z]{16}$", code):
                errors.append("DIY 导入码非法: " + code)
                continue
            if code not in by_diy:
                errors.append("未知 DIY 卡: " + code)
                counts[code] = counts.get(code, 0) + (i + 1 if i < 3 else 4)
            else:
                counts[code] = counts.get(code, 0) + (i + 1 if i < 3 else 4)
    return counts, errors


def import_deck(text):
    raw = (text or "").strip()
    if not raw:
        raise ValueError("内容为空")
    errors = []
    main = ally = None
    hq_code = None
    counts = {}
    mode = "official"
    if "%%" in raw:
        code_part, _, diy_part = raw.partition(DIY_SEG)
        data, errs = kards_code.parse_code(code_part.strip(), list(_card_index().values()))
        errors += errs
        if data:
            main = data.get("mainNation")
            ally = data.get("allyNation")
            counts.update({cid: n for cid, n in data.get("counts", {}).items() if n})
        if diy_part:
            mode = "diy"
            diy_counts, diy_errs = _parse_diy_segment(diy_part)
            errors += diy_errs
            counts.update(diy_counts)
    else:
        data = kards_code.parse_text(raw, list(_card_index().values()))
        errors += data.get("errors") or []
        main = data.get("mainNation")
        ally = data.get("allyNation")
        counts = {cid: n for cid, n in (data.get("counts") or {}).items() if n}
        hq_obj = data.get("hq")
        hq_code = (hq_obj or {}).get("code")
    if not main or not ally:
        errors.append("缺少主国或盟国信息")
    if main == ally:
        errors.append("主国与盟国相同")
    if errors:
        return {"ok": False, "errors": errors, "deck": None}
    hq = hqs.get_hq(hq_code) if hq_code else hqs.default_hq(main)
    if hq is None or hq.get("nation") != main:
        hq = hqs.default_hq(main)
    name = _next_name(main)
    if mode == "diy" and hq is None:
        pass
    deck = create_deck({"mode": mode, "mainNation": main, "allyNation": ally, "name": name,
                        "hqCode": (hq or {}).get("code")})
    if counts:
        deck = save_deck(deck["id"], {"cards": [{"cardId": cid, "count": n} for cid, n in counts.items()]})
    return {"ok": True, "errors": [], "deck": deck}


def export_deck(deck_id, fmt):
    deck = get_deck(deck_id)
    if deck is None:
        return None
    fmt = fmt or "code"
    if fmt == "code":
        return {"format": "code", "content": deck.get("code") or "", "errors": deck.get("codeErrors") or []}
    if fmt == "text":
        return {"format": "text", "content": deck.get("text") or "", "errors": []}
    return {"format": "image", "content": None}