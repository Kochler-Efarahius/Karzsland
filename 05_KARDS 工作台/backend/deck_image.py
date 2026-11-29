# -*- coding: utf-8 -*-
"""deck_image.py —— 卡组 4×10 PNG 导出（Pillow，纯本地）。"""
import io
from datetime import datetime

from PIL import Image, ImageDraw, ImageFont

import cards as cards_mod
import hqs
import locations as loc

NATION_PREFIX = {
    "01德国": "ger", "02英国": "eng", "03日本": "jap", "04苏联": "sov", "05美国": "usa",
    "06法国": "fra", "07意大利": "ita", "08波兰": "pol", "09芬兰": "fin", "10澳新": "anz",
}
ICON_DIR = loc.FRONTEND / "assets" / "nations"

CELL_W, CELL_H = 150, 211
GAP, MARGIN, HEADER = 8, 24, 58
COLS, ROWS = 10, 4


def _font(size, bold=False):
    path = r"C:\Windows\Fonts\msyhbd.ttc" if bold else r"C:\Windows\Fonts\msyh.ttc"
    try:
        return ImageFont.truetype(path, size)
    except Exception:
        return ImageFont.load_default()


def _icon(nation):
    prefix = NATION_PREFIX.get(nation)
    if not prefix:
        return None
    for suffix in ("_k", "_w", ""):
        p = ICON_DIR / (prefix + suffix + ".png")
        if p.exists():
            try:
                return Image.open(p).convert("RGBA")
            except Exception:
                return None
    return None


def _draw_blank(canvas, draw, box, nation, label=""):
    x0, y0, x1, y1 = box
    draw.rounded_rectangle([x0, y0, x1, y1], radius=8, fill=(244, 241, 234), outline=(27, 29, 25), width=2)
    icon = _icon(nation)
    if icon is not None:
        size = 54
        ic = icon.copy()
        ic.thumbnail((size, size), Image.LANCZOS)
        canvas.paste(ic, (x0 + (CELL_W - ic.width) // 2, y0 + (CELL_H - ic.height) // 2 - 6), ic)
    if label:
        f = _font(16, True)
        tw = draw.textlength(label, font=f)
        draw.text((x0 + (CELL_W - tw) / 2, y0 + CELL_H - 32), label, font=f, fill=(60, 58, 50))


def render(deck):
    cards_by_id = {c["id"]: c for c in cards_mod.index()}
    copies = []
    counts = deck.get("counts") or {}
    for cid, n in counts.items():
        card = cards_by_id.get(cid)
        if not card:
            continue
        for _ in range(int(n)):
            copies.append(card)
    copies.sort(key=lambda c: (-(c.get("cost") or 0), c.get("name") or ""))
    hq = hqs.get_hq(deck.get("hqCode")) or hqs.default_hq(deck.get("mainNation"))
    slots = copies[:40]
    if hq:
        slots = slots[:39]
        slots.append({"__hq__": True, "nation": hq.get("nation") or deck.get("mainNation"), "name": hq.get("name") or "HQ"})

    width = MARGIN * 2 + COLS * CELL_W + (COLS - 1) * GAP
    height = MARGIN * 2 + HEADER + ROWS * CELL_H + (ROWS - 1) * GAP
    canvas = Image.new("RGB", (width, height), (244, 241, 234))
    draw = ImageDraw.Draw(canvas)
    f_title = _font(26, True)
    f_sub = _font(16)
    title = deck.get("name") or "未命名卡组"
    draw.text((MARGIN, MARGIN - 4), title, font=f_title, fill=(27, 29, 25))
    sub = "%s / %s  ·  %d 张  ·  %s" % (
        hqs.get_hq(deck.get("hqCode")) and (hqs.get_hq(deck.get("hqCode")).get("name") or "") or "",
        deck.get("mainNation", ""), len(copies) + (1 if hq else 0), datetime.now().strftime("%Y-%m-%d"),
    )
    draw.text((MARGIN, MARGIN + 30), sub, font=f_sub, fill=(110, 106, 96))

    for idx in range(COLS * ROWS):
        r, c = divmod(idx, COLS)
        x = MARGIN + c * (CELL_W + GAP)
        y = MARGIN + HEADER + r * (CELL_H + GAP)
        box = (x, y, x + CELL_W, y + CELL_H)
        if idx >= len(slots):
            _draw_blank(canvas, draw, box, deck.get("mainNation"))
            continue
        item = slots[idx]
        if item.get("__hq__"):
            _draw_blank(canvas, draw, box, item.get("nation"), "HQ · " + (item.get("name") or "")[:6])
            continue
        src = cards_mod.thumb_file(item["id"]) or cards_mod.image_file(item["id"])
        if not src:
            _draw_blank(canvas, draw, box, item.get("nation"))
            continue
        try:
            im = Image.open(src).convert("RGB")
        except Exception:
            _draw_blank(canvas, draw, box, item.get("nation"))
            continue
        im = im.resize((CELL_W, CELL_H), Image.LANCZOS)
        canvas.paste(im, (x, y))

    buf = io.BytesIO()
    canvas.save(buf, "PNG")
    return buf.getvalue()