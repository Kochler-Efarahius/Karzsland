# -*- coding: utf-8 -*-
"""packs.py —— 卡组库压缩包（方案 §10.2）：只收官方卡组，导入按代码解析。

导出：manifest.json / decks.json / README.md（可选 images/*.png）
导入：逐条解析 code；同名自动改名；DIY 卡组或含 DIY 卡的条目跳过并写进报告。
"""
import io
import json
import zipfile
from datetime import datetime

import decks
import deck_image
import store

SCHEMA_VERSION = 1
MAX_DECKS = 200
DIY_SEG = "|DIY|"


def _now():
    return datetime.now().isoformat(timespec="seconds")


def _safe_name(name, used):
    base = (name or "deck").strip() or "deck"
    for ch in '\\/:*?"<>|':
        base = base.replace(ch, "_")
    base = base[:40]
    candidate = base + ".png"
    n = 2
    while candidate in used:
        candidate = "%s-%d.png" % (base, n)
        n += 1
    used.add(candidate)
    return candidate


def _unique_name(name, taken):
    """同名时加 (2)/(3)…；taken 是本次已用名 + 库内已有名。"""
    base = (name or "导入卡组").strip() or "导入卡组"
    if base not in taken:
        taken.add(base)
        return base
    n = 2
    while "%s (%d)" % (base, n) in taken:
        n += 1
    final = "%s (%d)" % (base, n)
    taken.add(final)
    return final


def export_zip(include_images=False):
    rows = store.query("SELECT * FROM decks WHERE deleted_at IS NULL ORDER BY highlighted DESC, updated_at DESC")
    entries, skipped = [], []
    used_names = set()
    images = {}
    for row in rows:
        deck = decks.get_deck(row["id"])
        if deck is None:
            continue
        cards = deck.get("cards") or []
        has_diy = any((c.get("card") or {}).get("isDiy") for c in cards)
        mode = deck.get("mode") or "official"
        if mode != "official" or has_diy:
            skipped.append({"name": deck.get("name"), "reason": "DIY 卡组" if mode != "official" else "含 DIY 卡"})
            continue
        code = (decks.export_deck(row["id"], "code") or {}).get("content") or ""
        if not code:
            skipped.append({"name": deck.get("name"), "reason": "无法生成卡组代码"})
            continue
        if include_images:
            try:
                images[deck["id"]] = (deck.get("name"), deck_image.render(deck))
            except Exception:  # 图片失败不影响数据导出
                pass
        entries.append({
            "name": deck.get("name"),
            "mode": "official",
            "mainNation": deck.get("mainNation"),
            "allyNation": deck.get("allyNation"),
            "hqCode": deck.get("hqCode"),
            "code": code,
            "highlighted": bool(deck.get("highlighted")),
            "mainCap": deck.get("mainCap"),
            "allyCap": deck.get("allyCap"),
            "allyGoldAllowed": bool(deck.get("allyGoldAllowed")),
            "cardCount": sum(deck.get("counts", {}).values()),
            "updatedAt": deck.get("updatedAt"),
        })

    manifest = {
        "schema_version": SCHEMA_VERSION, "app": "卡兹大陆", "kind": "decks",
        "created_at": _now(), "count": len(entries), "skipped": skipped,
    }
    readme = (
        "# 卡兹大陆 · 卡组库\n\n"
        "- 只含官方卡组（DIY 卡组与含 DIY 卡的卡组不会导出）。\n"
        "- `decks.json` 里每条都有 `code`（%% 卡组代码），导入以它为准。\n"
        "- 图片为可选，仅在导出时勾选才出现，导入会忽略图片。\n"
    )
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("manifest.json", json.dumps(manifest, ensure_ascii=False, indent=2))
        z.writestr("decks.json", json.dumps(entries, ensure_ascii=False, indent=2))
        z.writestr("README.md", readme)
        used = set()
        for deck_id, (name, raw) in images.items():
            z.writestr("images/" + _safe_name(name, used), raw)
    return buf.getvalue()


def import_zip(raw):
    try:
        z = zipfile.ZipFile(io.BytesIO(raw))
    except Exception:
        raise ValueError("zip 文件非法")
    try:
        payload = json.loads(z.read("decks.json").decode("utf-8"))
    except Exception:
        raise ValueError("zip 缺少 decks.json")
    if not isinstance(payload, list):
        raise ValueError("decks.json 必须是数组")
    if len(payload) > MAX_DECKS:
        raise ValueError("一次最多导入 %d 个卡组" % MAX_DECKS)

    existing = {r["name"] for r in store.query("SELECT name FROM decks WHERE deleted_at IS NULL")}
    taken = set(existing)
    imported, skipped, errors = [], [], []
    for item in payload:
        if not isinstance(item, dict):
            skipped.append({"name": None, "reason": "条目不是对象"})
            continue
        name = str(item.get("name") or "").strip()
        code = str(item.get("code") or "").strip()
        if not code:
            skipped.append({"name": name or None, "reason": "缺少卡组代码"})
            continue
        if DIY_SEG in code or (item.get("mode") or "official") != "official":
            skipped.append({"name": name or None, "reason": "DIY 卡组"})
            continue
        try:
            result = decks.import_deck(code)
        except ValueError as exc:
            errors.append({"name": name or None, "error": str(exc)})
            continue
        if not result.get("ok"):
            errors.append({"name": name or None, "error": "; ".join(result.get("errors") or ["导入失败"])})
            continue
        deck = result["deck"]
        patch = {"name": _unique_name(name or deck["name"], taken)}
        if item.get("highlighted"):
            patch["highlighted"] = True
        for key, col in (("mainCap", "mainCap"), ("allyCap", "allyCap"), ("allyGoldAllowed", "allyGoldAllowed")):
            if item.get(key) is not None:
                patch[col] = item.get(key)
        saved = decks.save_deck(deck["id"], patch) or deck
        imported.append({"id": saved["id"], "name": saved["name"], "cards": sum(saved.get("counts", {}).values())})

    return {"ok": True, "imported": len(imported), "skipped": skipped, "errors": errors, "decks": imported}
