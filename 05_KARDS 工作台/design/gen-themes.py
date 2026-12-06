# -*- coding: utf-8 -*-
"""生成 12 套装主题：3 套保留 + 9 套按「底色 + 强调色」推导。"""
import colorsys, io, os

HERE = os.path.dirname(os.path.abspath(__file__))
CSS = os.path.join(HERE, "..", "frontend", "css", "themes.css")
JS = os.path.join(HERE, "..", "frontend", "js", "themes.js")

def hx(h, s, l):
    r, g, b = colorsys.hls_to_rgb((h % 360) / 360.0, max(0, min(1, l)), max(0, min(1, s)))
    return "#%02X%02X%02X" % (round(r * 255), round(g * 255), round(b * 255))

def hsl(hexstr):
    hexstr = hexstr.lstrip("#")
    r, g, b = (int(hexstr[i:i+2], 16) / 255.0 for i in (0, 2, 4))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    return h * 360, s, l

def lum(hexstr):
    hexstr = hexstr.lstrip("#")
    def ch(v):
        v = int(v, 16) / 255.0
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = ch(hexstr[0:2]), ch(hexstr[2:4]), ch(hexstr[4:6])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b

def contrast(a, b):
    la, lb = lum(a), lum(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)

ON_ACCENT_DARK, ON_ACCENT_LIGHT = "#1B1D19", "#FAF8F2"

def on_accent(accent):
    """强调色底上可读的文字色：按对比度选深字或浅字。"""
    return ON_ACCENT_DARK if contrast(ON_ACCENT_DARK, accent) >= contrast(ON_ACCENT_LIGHT, accent) else ON_ACCENT_LIGHT

DARK_OK, DARK_WARN, DARK_BAD = "#6FAE7E", "#D2A64A", "#C46A60"
LIGHT_OK, LIGHT_WARN, LIGHT_BAD = "#3E7D4E", "#B0761F", "#A33B33"

def dark_theme(tid, name, base, accent):
    bh, bs, bl = hsl(base)
    ah, as_, al = hsl(accent)
    s = min(bs, 0.55)
    neutral = bs < 0.05
    bg = hx(bh, 0.02 if neutral else s * 0.85, 0.045 if neutral else 0.085)
    surface = hx(bh, 0.02 if neutral else s * 0.72, 0.09 if neutral else 0.125)
    surface2 = hx(bh, 0.02 if neutral else s * 0.78, 0.072 if neutral else 0.105)
    line = hx(bh, 0.03 if neutral else min(s, 0.45), 0.20 if neutral else 0.26)
    line_soft = hx(bh, 0.03 if neutral else min(s, 0.4), 0.14 if neutral else 0.185)
    ink = hx(bh, 0.02 if neutral else 0.10, 0.94)
    ink2 = hx(bh, 0.03 if neutral else 0.10, 0.80)
    muted = hx(bh, 0.03 if neutral else 0.12, 0.58)
    muted2 = hx(bh, 0.03 if neutral else 0.10, 0.44)
    # 强调色：够亮就原样使用；偏暗则提亮并适度降饱和，避免霓虹感
    accent_visible = accent if al >= 0.5 else hx(ah, min(as_, 0.62), 0.62)
    accent_soft = hx(ah, min(as_, 0.55), 0.135)
    accent_line = hx(ah, min(as_, 0.6), 0.30)
    accent_ink = hx(ah, min(as_, 0.75), 0.74)
    role_light = hx(ah, min(as_, 0.32), 0.88)
    role_dark = hx(bh, 0.02 if neutral else s * 0.6, 0.035)
    return {
        "id": tid, "name": name, "mode": "dark", "base": base, "accent": accent,
        "tokens": {
            "bg": bg, "surface": surface, "surface-2": surface2,
            "ink": ink, "ink-2": ink2, "muted": muted, "muted-2": muted2,
            "line": line, "line-soft": line_soft,
            "accent": accent_visible, "accent-soft": accent_soft,
            "accent-line": accent_line, "accent-ink": accent_ink,
            "ok": DARK_OK, "warn": DARK_WARN, "bad": DARK_BAD,
            "role-light": role_light, "role-dark": role_dark,
            "on-accent": on_accent(accent_visible),
            "bg-blur": "rgba(%d,%d,%d,.62)" % tuple(int(bg[i:i+2], 16) for i in (1, 3, 5)),
        },
    }

def light_champagne():
    base, accent = "#FBD26A", "#003152"
    tokens = {
        "bg": "#F7F0DE", "surface": "#FFFCF4", "surface-2": "#FBF5E6",
        "ink": "#0A2233", "ink-2": "#2C4353", "muted": "#6B7C86", "muted-2": "#9AA7AE",
        "line": "#D9CFB6", "line-soft": "#ECE3CF",
        "accent": accent, "accent-soft": "#E7EFF3", "accent-line": "#B9CBD5", "accent-ink": "#0A3A57",
        "ok": LIGHT_OK, "warn": LIGHT_WARN, "bad": LIGHT_BAD,
        "role-light": "#FBD26A", "role-dark": "#0A2233",
        "on-accent": on_accent(accent),
        "bg-blur": "rgba(247,240,222,.62)",
    }
    return {"id": "champagne", "name": "香槟金 + 深海蓝", "mode": "light", "base": base, "accent": accent, "tokens": tokens}

# 保留：暖白墨金 / 墨黑鎏金 / 沙金棕
KEEP = {
    "warm": ("暖白墨金", "light", {
        "bg": "#F4F1EA", "surface": "#FFFFFF", "surface-2": "#FBFAF6",
        "ink": "#1B1D19", "ink-2": "#3C403A", "muted": "#73776D", "muted-2": "#9B9F93",
        "line": "#C9C5B8", "line-soft": "#E4E0D4",
        "accent": "#A8813A", "accent-soft": "#F1E7D0", "accent-line": "#DDC9A0", "accent-ink": "#6B4E1A",
        "ok": "#3E7D4E", "warn": "#B0761F", "bad": "#A33B33",
        "role-light": "#F7F5EF", "role-dark": "#1E211C",
        "on-accent": on_accent("#A8813A"),
        "bg-blur": "rgba(244,241,234,.62)",
    }),
    "ink": ("墨黑鎏金", "dark", {
        "bg": "#12140F", "surface": "#1A1C16", "surface-2": "#171913",
        "ink": "#EDEAE0", "ink-2": "#CFCAB8", "muted": "#8E9285", "muted-2": "#6E7268",
        "line": "#3B3F35", "line-soft": "#2A2D25",
        "accent": "#C9A24D", "accent-soft": "#2B2517", "accent-line": "#4A3F22", "accent-ink": "#E4C77B",
        "ok": "#6FAE7E", "warn": "#D2A64A", "bad": "#C46A60",
        "role-light": "#E9E5D6", "role-dark": "#0C0E0A",
        "on-accent": on_accent("#C9A24D"),
        "bg-blur": "rgba(18,20,15,.62)",
    }),
    "sand": ("沙金棕", "light", {
        "bg": "#F5EFE3", "surface": "#FFFDF7", "surface-2": "#FBF6EC",
        "ink": "#23201A", "ink-2": "#4A4438", "muted": "#7C7466", "muted-2": "#A39A89",
        "line": "#D3C9B6", "line-soft": "#E9E1D1",
        "accent": "#8C6B34", "accent-soft": "#F0E4CB", "accent-line": "#DCC9A3", "accent-ink": "#5C4519",
        "ok": "#4B7C55", "warn": "#A97A24", "bad": "#9C4338",
        "role-light": "#FAF5EA", "role-dark": "#221E16",
        "on-accent": on_accent("#8C6B34"),
        "bg-blur": "rgba(245,239,227,.62)",
    }),
}

NEW = [
    ("navy", "深蓝 + 暖橙", "#002FA7", "#FF8C00"),
    ("teal", "墨绿 + 亮黄", "#01847F", "#FBD26A"),
    ("clay", "灰紫 + 珊瑚粉", "#8F4B28", "#FF6F61"),
    ("charcoal", "炭黑 + 翡翠绿", "#000000", "#40E0D0"),
    ("violet", "紫罗兰 + 柠檬黄", "#8F4B28", "#FBD26A"),
    ("retro", "复古棕 + 天蓝", "#8F4B28", "#81D8CF"),
    ("iron", "铁灰 + 玫红", "#666666", "#FF6F61"),
    ("oxblood", "酒红 + 薄荷绿", "#900021", "#01847F"),
]

themes = []
for tid, (name, mode, tokens) in KEEP.items():
    themes.append({"id": tid, "name": name, "mode": mode, "tokens": tokens,
                   "base": tokens["bg"], "accent": tokens["accent"]})
for tid, name, base, accent in NEW:
    themes.append(dark_theme(tid, name, base, accent))
themes.append(light_champagne())

def block(t):
    lines = []
    for key, value in t["tokens"].items():
        lines.append("  --%s: %s;" % (key, value))
    return '[data-theme="%s"]{\n  color-scheme: %s;\n%s\n}' % (
        t["id"], "dark" if t["mode"] == "dark" else "light", "\n".join(lines))

css = ["/* themes.css —— 12 套主题（由 design/gen-themes.py 生成，勿手改）；默认 warm */",
       "/* 模式按钮色：role-light（官方/白）→ 渐变 → role-dark（DIY/黑） */", ""]
# :root 用 warm
root = themes[0]
css.append(':root, [data-theme="%s"]{\n  color-scheme: %s;\n%s\n}' % (
    root["id"], "light" if root["mode"] == "light" else "dark",
    "\n".join("  --%s: %s;" % (k, v) for k, v in root["tokens"].items())))
for t in themes[1:]:
    css.append(block(t))
css.append("""
/* 主题色块（菜单预览）：底色 / 强调色各半 */
.sw{display:inline-block;width:14px;height:14px;border-radius:4px;border:1px solid rgba(0,0,0,.18);flex:0 0 14px}
""" + "\n".join('.sw-%s{background:linear-gradient(135deg, var(--t-base-%s) 50%%, var(--t-accent-%s) 50%%)}' % (t["id"], t["id"], t["id"]) for t in themes) + "\n")
# 供 .sw-* 使用的内联变量（避免菜单按钮继承当前主题）
for t in themes:
    css.append('[data-theme="%s"] .sw-%s{ background: linear-gradient(135deg, %s 50%%, %s 50%%) }' % (t["id"], t["id"], t["base"], t["accent"]))
io.open(CSS, "w", encoding="utf-8").write("\n".join(css) + "\n")

# 前端主题清单（菜单用）
js_items = []
for t in themes:
    js_items.append('  { id: "%s", name: "%s", mode: "%s", base: "%s", accent: "%s" }' % (
        t["id"], t["name"], t["mode"], t["base"], t["accent"]))
io.open(JS, "w", encoding="utf-8").write("// themes.js —— 主题清单（与 css/themes.css 对应，由 design/gen-themes.py 生成）\nexport const THEME_LIST = [\n%s\n];\n" % ",\n".join(js_items))

# 对比度自检
print("%-10s %-22s %6s %6s %6s %6s %6s" % ("id", "name", "ink/bg", "muted/bg", "accInk/soft", "acc/surf", "onAcc/acc"))
bad = 0
for t in themes:
    tk = t["tokens"]
    c1 = contrast(tk["ink"], tk["bg"])
    c2 = contrast(tk["muted"], tk["bg"])
    c3 = contrast(tk["accent-ink"], tk["accent-soft"])
    c4 = contrast(tk["accent"], tk["surface"])
    c5 = contrast(tk["on-accent"], tk["accent"])
    flag = ""
    if c1 < 7: flag += " ink!"
    if c2 < 3.2: flag += " muted!"
    if c3 < 4.5: flag += " accInk!"
    if c5 < 4.5: flag += " onAcc!"
    print("%-10s %-22s %6.2f %6.2f %6.2f %6.2f %6.2f%s" % (t["id"], t["name"], c1, c2, c3, c4, c5, flag))
    if flag: bad += 1
print("themes:", len(themes), "flagged:", bad, "css:", os.path.getsize(CSS), "js:", os.path.getsize(JS))