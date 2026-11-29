# -*- coding: utf-8 -*-
import csv, os, sqlite3
from PIL import Image, ImageDraw, ImageFont
ROOT = r"D:\桌面\卡兹陆\卡牌数据库"
W = os.path.join(ROOT, "05_KARDS 工作台")
ARCH = os.path.join(ROOT, "06_归档", "卡面中文化-社区版-2026-11-28")
LIB = os.path.join(ROOT, "02_卡牌图片库")
con = sqlite3.connect(os.path.join(ROOT, "04_导出", "kards.sqlite")); con.row_factory = sqlite3.Row
cards = {r["id"]: dict(r) for r in con.execute("select id,name,image_rel from cards")}; con.close()
picks = ["surprise_engagement", "wolfhounds", "partnership", "1st_airborne", "lost_convoy", "5th_infantry_regiment"]
picks = [p for p in picks if p in cards and os.path.exists(os.path.join(ARCH, cards[p]["image_rel"]))]
CW, CH, GAP, M = 208, 292, 14, 28
WIDTH = M*2 + CW*2 + GAP
HEIGHT = M*2 + 70 + len(picks)*(CH+GAP)
canvas = Image.new("RGB", (WIDTH, HEIGHT), (244, 241, 234))
d = ImageDraw.Draw(canvas)
def font(size, bold=False):
    return ImageFont.truetype(r"C:\Windows\Fonts\msyhbd.ttc" if bold else r"C:\Windows\Fonts\msyh.ttc", size)
d.text((M, M), "卡面中文化对比：社区/重绘版（左） vs 官方 v53/zh-Hans（右）", font=font(22, True), fill=(27,29,25))
d.text((M, M+32), "2026-11-28 · v0.2.5 临时方案 → v0.2.6 官方收藏页图源", font=font(13), fill=(110,106,96))
for i, cid in enumerate(picks):
    y = M + 70 + i*(CH+GAP)
    for j, base in enumerate([ARCH, LIB]):
        src = os.path.join(base, cards[cid]["image_rel"])
        im = Image.open(src).convert("RGB").resize((CW, CH), Image.LANCZOS)
        canvas.paste(im, (M + j*(CW+GAP), y))
        d.rectangle([M + j*(CW+GAP), y, M + j*(CW+GAP)+CW-1, y+CH-1], outline=(27,29,25))
    d.text((M, y+CH+2), cards[cid]["name"] + ("（社区/重绘）" if i == 0 else ""), font=font(11), fill=(80,76,66))
canvas.save(os.path.join(W, "design", "卡面中文化对比.png"), optimize=True)
print("saved", canvas.size)
