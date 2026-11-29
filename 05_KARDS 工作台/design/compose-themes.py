# -*- coding: utf-8 -*-
import os
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
SHOTS = os.path.join(HERE, "theme-shots")
OUT = os.path.join(HERE, "主题总览.png")
THEMES = [
    ("warm", "暖白墨金", "#F4F1EA", "#A8813A"),
    ("ink", "墨黑鎏金", "#12140F", "#C9A24D"),
    ("sand", "沙金棕", "#F5EFE3", "#8C6B34"),
    ("navy", "深蓝 + 暖橙", "#002FA7", "#FF8C00"),
    ("teal", "墨绿 + 亮黄", "#01847F", "#FBD26A"),
    ("clay", "灰紫 + 珊瑚粉", "#8F4B28", "#FF6F61"),
    ("charcoal", "炭黑 + 翡翠绿", "#000000", "#40E0D0"),
    ("violet", "紫罗兰 + 柠檬黄", "#8F4B28", "#FBD26A"),
    ("retro", "复古棕 + 天蓝", "#8F4B28", "#81D8CF"),
    ("iron", "铁灰 + 玫红", "#666666", "#FF6F61"),
    ("oxblood", "酒红 + 薄荷绿", "#900021", "#01847F"),
    ("champagne", "香槟金 + 深海蓝", "#FBD26A", "#003152"),
]
cell_w, cell_h, head_h, gap, pad = 640, 380, 44, 18, 26
cols, rows = 4, 3
W = pad * 2 + cols * cell_w + (cols - 1) * gap
H = pad * 2 + rows * (cell_h + head_h) + (rows - 1) * gap
canvas = Image.new("RGB", (W, H), (22, 24, 20))
d = ImageDraw.Draw(canvas)
font = None
FONT_PATH = None
for fp in (r"C:\Windows\Fonts\msyhbd.ttc", r"C:\Windows\Fonts\msyh.ttc"):
    if os.path.exists(fp):
        FONT_PATH = fp
        font = ImageFont.truetype(fp, 18)
        break

def hexc(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i+2], 16) for i in (0, 2, 4))

for idx, (tid, name, base, accent) in enumerate(THEMES):
    r, c = divmod(idx, cols)
    x = pad + c * (cell_w + gap)
    y = pad + r * (cell_h + head_h + gap)
    shot = Image.open(os.path.join(SHOTS, tid + ".png")).convert("RGB")
    shot = shot.resize((cell_w, cell_h), Image.LANCZOS)
    canvas.paste(shot, (x, y + head_h))
    d.rectangle([x, y + head_h, x + cell_w - 1, y + head_h + cell_h - 1], outline=(58, 62, 52))
    # 顶部标题条：名称 + 两色块 + 色值
    d.text((x + 2, y + 8), name, font=font, fill=(240, 234, 218)) if font else None
    sw = 22
    d.rounded_rectangle([x + 330, y + 10, x + 330 + sw, y + 10 + sw], radius=5, fill=hexc(base), outline=(90, 94, 82))
    d.rounded_rectangle([x + 358, y + 10, x + 358 + sw, y + 10 + sw], radius=5, fill=hexc(accent), outline=(90, 94, 82))
    if font:
        small = ImageFont.truetype(FONT_PATH, 13)
        d.text((x + 388, y + 15), base + "  " + accent, font=small, fill=(150, 156, 140))
canvas.save(OUT, "PNG")
print("saved", OUT, canvas.size, round(os.path.getsize(OUT)/1024, 1), "KB")