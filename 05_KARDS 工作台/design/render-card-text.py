# -*- coding: utf-8 -*-
"""render-card-text.py —— 在英文卡面上重绘中文效果文本（保留卡图/卡名/数值）。

仅用于官方 zh-Hans 卡图仍为英文正文的少量卡：按 OCR 行框擦除英文正文，
再用 Noto Sans SC 按库内中文文本重绘。
"""
import json, os, re, sqlite3
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter

ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
OUT = os.path.join(W, "design", "_render")
TMP = r"C:\Users\Ktu67\AppData\Local\Temp\kzrender"
FONT_PATH = r"C:\Windows\Fonts\NotoSansSC-VF.ttf"
DB = os.path.join(ROOT, "04_导出", "kards.sqlite")
os.makedirs(OUT, exist_ok=True)

def load_font(size, weight=400):
    font = ImageFont.truetype(FONT_PATH, int(round(size)))
    try:
        font.set_variation_by_axes([weight])
    except Exception:
        pass
    return font

def card_data():
    con = sqlite3.connect(DB); con.row_factory = sqlite3.Row
    cards = {r["id"]: dict(r) for r in con.execute("select id,name,type,text_flat,image_rel from cards")}
    kws = {}
    for r in con.execute("select card_id, keyword from card_keywords order by card_id, position"):
        kws.setdefault(r["card_id"], []).append(r["keyword"])
    con.close()
    return cards, kws

def load_lines():
    path = os.path.join(TMP, "lines.jsonl")
    out = {}
    if not os.path.exists(path): return out
    for line in open(path, encoding="utf-8-sig"):
        line = line.strip()
        if not line: continue
        try: r = json.loads(line)
        except: continue
        out[r["id"]] = r.get("lines") or []
    return out

def erase_region(im, card_type):
    """整块重铺效果区纸面：用本卡纸色 + 细颗粒，避免残留英文笔画。"""
    x0, x1 = 8, 408
    y0 = 468 if (card_type or "").endswith("单位") else 446
    y1 = 566
    arr = np.asarray(im).astype(np.float32)
    region = arr[y0:y1, x0:x1]
    h, w, _ = region.shape
    gray = region.mean(axis=2)
    # 逐行纸色：取偏亮分位（文字是暗的少数派），再沿 y 平滑
    row_bg = np.percentile(gray, 55, axis=1)
    k = 9
    pad = np.pad(row_bg, (k, k), mode="edge")
    kernel = np.ones(2 * k + 1) / (2 * k + 1)
    row_bg = np.convolve(pad, kernel, mode="same")[k:k + h]
    # 估计每行纸色 RGB：亮像素均值
    bg_rgb = np.zeros((h, 3), dtype=np.float32)
    for y in range(h):
        row = region[y]
        lum = row.mean(axis=1)
        sel = row[lum >= row_bg[y] - 4]
        bg_rgb[y] = np.median(sel, axis=0) if len(sel) else np.median(row, axis=0)
    # 平滑 RGB
    for ch in range(3):
        padc = np.pad(bg_rgb[:, ch], (k, k), mode="edge")
        bg_rgb[:, ch] = np.convolve(padc, kernel, mode="same")[k:k + h]
    rng = np.random.default_rng(7)
    noise = rng.normal(0, 2.4, (h, w, 1))
    fill = np.clip(bg_rgb[:, None, :] + noise, 0, 255)
    # 边缘羽化，融入原纸张
    alpha = np.ones((h, w), dtype=np.float32)
    edge = 10
    for i in range(edge):
        alpha[i, :] *= (i + 1) / edge
        alpha[h - 1 - i, :] *= (i + 1) / edge
        alpha[:, i] *= (i + 1) / edge
        alpha[:, w - 1 - i] *= (i + 1) / edge
    base = region.copy()
    blend = base * (1 - alpha[..., None]) + fill * alpha[..., None]
    out_region = Image.fromarray(np.clip(blend, 0, 255).astype(np.uint8))
    im.paste(out_region, (x0, y0))
    return im

def clean_text(card, keywords):
    text = card["text_flat"] or ""
    for kw in sorted(keywords, key=len, reverse=True):
        text = re.sub(r"^[\s，,]*" + re.escape(kw) + r"[\s，,]*", "", text)
    return text.strip()

def wrap(draw, text, font, width):
    lines, line = [], ""
    for ch in text:
        if ch == "\n":
            lines.append(line); line = ""; continue
        trial = line + ch
        if draw.textlength(trial, font=font) <= width:
            line = trial
        else:
            lines.append(line); line = ch
    if line: lines.append(line)
    return lines

def draw_spaced(draw, x, y, text, font, fill, spacing=0.6):
    cx = x
    for ch in text:
        draw.text((cx, y), ch, font=font, fill=fill)
        cx += draw.textlength(ch, font=font) + spacing

def render(card, keywords, lines, src, dst):
    im = Image.open(src).convert("RGB")
    im = erase_region(im, card["type"])
    draw = ImageDraw.Draw(im)
    is_unit = (card["type"] or "").endswith("单位")
    x0, x1 = 20, 396
    y_limit = 562
    y0 = 470 if is_unit else 441
    max_w = x1 - x0 - 8
    max_h = y_limit - y0 - 2
    text = clean_text(card, keywords)
    size = 13.0
    while size > 9.0:
        f_kw = load_font(size, 600)
        f_rule = load_font(size, 450)
        probe = ImageDraw.Draw(Image.new("RGB", (8, 8)))
        lines_out = []
        if keywords:
            for ln in wrap(probe, "，".join(keywords), f_kw, max_w):
                lines_out.append((ln, f_kw, True))
            lines_out.append(("", f_rule, True))
        for ln in wrap(probe, text, f_rule, max_w):
            lines_out.append((ln, f_rule, False))
        lh = size * 1.72
        total = sum(lh if ln else lh * 0.5 for ln, _, _ in lines_out)
        if total <= max_h: break
        size -= 0.5
    y = y0 + max(0, (max_h - total) / 2) + 1
    for ln, font, is_kw in lines_out:
        if not ln:
            y += lh * 0.5; continue
        w = sum(draw.textlength(ch, font=font) + 0.6 for ch in ln) - 0.6
        x = x0 + (x1 - x0 - w) / 2
        draw_spaced(draw, x, y, ln, font, (40, 40, 33), 0.6)
        y += lh
    im.save(dst, "JPEG", quality=94, optimize=True)
    return dst

def main():
    cards, kws = card_data()
    lens = load_lines()
    manifest = json.load(open(os.path.join(TMP, "manifest.json"), encoding="utf-8"))
    for item in manifest:
        cid = item["id"]; card = cards.get(cid)
        if not card: continue
        lines = lens.get(cid, [])
        dst = os.path.join(OUT, cid + ".jpg")
        render(card, kws.get(cid, []), lines, item["src"], dst)
        print("rendered", cid)
    print("total", len(manifest))

if __name__ == "__main__":
    main()