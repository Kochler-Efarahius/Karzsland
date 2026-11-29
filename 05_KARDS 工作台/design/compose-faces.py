# -*- coding: utf-8 -*-
import csv, os, sqlite3
from PIL import Image, ImageDraw, ImageFont
ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
ARCHIVE = os.path.join(ROOT, "06_归档", "英文卡面替换-2026-11-28")
rows = list(csv.DictReader(open(os.path.join(W, "design", "英文卡面替换清单.csv"), encoding="utf-8-sig")))
con = sqlite3.connect(os.path.join(ROOT, "04_导出", "kards.sqlite")); con.row_factory = sqlite3.Row
cards = {r["id"]: dict(r) for r in con.execute("select id,name,image_rel from cards")}
con.close()
pick = ["surprise_engagement", "wolfhounds", "1st_airborne", "v1_flying_bomb", "m24_chaffee",
        "chasing_shadows", "upgrade", "tactical_retreat", "atlantic_convoy", "the_white_death",
        "1st_marines", "36_kradschtzen"]
cell_w, cell_h, gap, header, pad = 260, 366, 14, 30, 24
cols = 4
pairs = []
for cid in pick:
    card = cards.get(cid)
    if not card: continue
    new = os.path.join(ROOT, "02_卡牌图片库", card["image_rel"])
    old = os.path.join(ARCHIVE, card["image_rel"])
    if os.path.exists(new):
        pairs.append((card["name"], old if os.path.exists(old) else None, new))
Wc = pad * 2 + cols * (cell_w * 2 + gap) + (cols - 1) * gap
row_h = cell_h + header
Hc = pad * 2 + ((len(pairs) + cols - 1) // cols) * row_h
canvas = Image.new("RGB", (Wc, Hc), (24, 26, 22))
d = ImageDraw.Draw(canvas)
font = ImageFont.truetype(r"C:\Windows\Fonts\msyh.ttc", 15)
small = ImageFont.truetype(r"C:\Windows\Fonts\msyh.ttc", 12)
for i, (name, old, new) in enumerate(pairs):
    r, c = divmod(i, cols)
    x = pad + c * (cell_w * 2 + gap * 2)
    y = pad + r * row_h
    d.text((x, y), name, font=font, fill=(240, 234, 218))
    d.text((x, y + 17), "替换前", font=small, fill=(160, 160, 150))
    d.text((x + cell_w + gap, y + 17), "替换后", font=small, fill=(200, 190, 160))
    for j, path in enumerate((old, new)):
        if not path: continue
        im = Image.open(path).convert("RGB").resize((cell_w, cell_h), Image.LANCZOS)
        canvas.paste(im, (x + j * (cell_w + gap), y + header))
        d.rectangle([x + j * (cell_w + gap), y + header, x + j * (cell_w + gap) + cell_w - 1, y + header + cell_h - 1], outline=(60, 62, 52))
out = os.path.join(W, "design", "卡面中文化对比.png")
canvas.save(out, "PNG")
print("saved", out, canvas.size, round(os.path.getsize(out)/1024, 1), "KB")