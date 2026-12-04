# -*- coding: utf-8 -*-
"""export_diy.py —— 把工作台 user.db 的 DIY 卡导出到 04_导出/cards_diy.jsonl。

只读 `05_KARDS 工作台/data/user.db`，软删（deleted_at 非空）不导出。
importCode 用 DIY 自己的 16 位卡号（diy_codes.code，与官方 2 字符规则是两套）。
产物由 build_ai_pack.py 转成 00_AI速读/cards.diy.jsonl（DIY 单独一套，不进 1646）。
"""
import json, os, sqlite3, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from paths import EXPORT

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
USERDB = os.path.join(ROOT, "05_KARDS 工作台", "data", "user.db")
IMAGES = os.path.join(ROOT, "05_KARDS 工作台", "data", "user-images", "diy")


def as_int(v):
    if v is None or v == "":
        return None
    try:
        return int(v)
    except (TypeError, ValueError):
        return None


def as_list(v):
    if not v:
        return []
    try:
        data = json.loads(v)
        return data if isinstance(data, list) else []
    except ValueError:
        return []


def main():
    if not os.path.exists(USERDB):
        print("user.db 不存在，跳过 DIY 导出：", USERDB)
        return
    conn = sqlite3.connect(USERDB)
    conn.row_factory = sqlite3.Row
    rows = conn.execute(
        "SELECT * FROM diy_cards WHERE deleted_at IS NULL ORDER BY created_at"
    ).fetchall()
    codes = {r["card_id"]: r["code"] for r in conn.execute("SELECT card_id, code FROM diy_codes")}
    out = []
    for r in rows:
        image = None
        for ext in ("_thumb.png", ".png", ".jpg"):
            p = os.path.join(IMAGES, r["id"] + ext)
            if os.path.exists(p):
                image = os.path.relpath(p, ROOT).replace("\\", "/")
                break
        out.append({
            "id": "DIY-" + r["id"],
            "name": r["name"],
            "nation": r["nation"],
            "cost": as_int(r["cost"]),
            "actionCost": as_int(r["action_cost"]),
            "attack": as_int(r["attack"]),
            "defense": as_int(r["defense"]),
            "rarity": r["rarity"],
            "type": r["type"],
            "series": r["series"],
            "category": "DIY",
            "variant": "无",
            "playable": bool(r["playable"]),
            "pool": "DIY",
            "keywords": as_list(r["keywords_json"]),
            "triggers": as_list(r["triggers_json"]),
            "effects": as_list(r["effects_json"]),
            "targets": as_list(r["targets_json"]),
            "importCode": codes.get(r["id"], ""),
            "textFlat": r["text"] or "",
            "image": image,
            "createdAt": r["created_at"],
            "updatedAt": r["updated_at"],
        })
    os.makedirs(EXPORT, exist_ok=True)
    with open(os.path.join(EXPORT, "cards_diy.jsonl"), "w", encoding="utf-8") as f:
        for x in out:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")
    print("cards_diy.jsonl:", len(out), "张 DIY 卡")


if __name__ == "__main__":
    main()
