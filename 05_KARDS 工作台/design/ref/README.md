# DIY 像素基准

- `ref-unit.png`：原版 `desktop/app` 默认单位卡（1000×1404）。
- `ours-unit.png`：本机空白单位卡。
- `ref-unit-canvas.png`：原版单位卡，名称"验收卡"、正文"闪击"、美国/步兵/精英。
- `ours-unit-fields.png`：本机同字段单位卡。
- `ref-unit-canvas-punct.png`：原版同字段正文"闪击。"，用于记录中文句号差异。
- `ours-unit-fields-punct.png`：本机同字段正文"闪击。"。
- `ref-flash-canvas.png` / `ours-flash.png`：原版与本机默认闪卡（金色/步兵/美国/费用 0）。
- `ref-location-canvas.png` / `ours-location.png`：原版与本机总部（波兰、HQ 20）。
- `ref-numeric-canvas.png` / `ours-numeric.png`：原版与本机数值单位卡（费用 5/行动 2/攻 6/防 7，名称"数值卡"）。
- `ref-art-canvas.png` / `ours-art.png`：原版与本机上传插画卡（`art-test.png`，800×800 棋盘）。

比较前把 RGBA 按白底合成，避免原版透明画布区被当成颜色差。

复跑（原版基准图统一用 `ref-rebaseline.mjs`，见下）：

```powershell
cd "05_KARDS 工作台"
node design/ref-rebaseline.mjs       # 重导全部原版基准图（需 5178 原版 app 在跑，见下）
node design/export-ours.mjs          # ours-unit.png
node design/export-ours-fields.mjs   # ours-unit-fields.png
node design/export-ours-punct.mjs    # ours-unit-fields-punct.png
node design/export-ours-flash.mjs    # ours-flash.png
node design/export-ours-location.mjs # ours-location.png
node design/export-ours-numeric.mjs  # ours-numeric.png
node design/export-ours-art.mjs      # ours-art.png
python design/diff-png.py design/ref/ref-unit.png design/ref/ours-unit.png
python design/diff-png.py design/ref/ref-unit-canvas.png design/ref/ours-unit-fields.png
python design/diff-png.py design/ref/ref-unit-canvas-punct.png design/ref/ours-unit-fields-punct.png
python design/diff-png.py design/ref/ref-flash-canvas.png design/ref/ours-flash.png
python design/diff-png.py design/ref/ref-location-canvas.png design/ref/ours-location.png
python design/diff-png.py design/ref/ref-numeric-canvas.png design/ref/ours-numeric.png
python design/diff-png.py design/ref/ref-art-canvas.png design/ref/ours-art.png
```

`ref-rebaseline.mjs` 的前置：原版 app 要在 5178 上跑（`D:\桌面\破解实验室\Kards-DIY\desktop` 下 `node server.mjs`，WEB_ROOT 默认 `app/`）。它对每张基准图开**独立** Edge 会话（原版是 SPA，模式状态会残留，不能共用会话），并在页面里注入 APK 自带的 `/assets/CardMake/fonts/Roboto-Black.ttf`。

## 基准环境的两个坑（2026-12-04 排查结论）

1. **Roboto-Black 加载竞态**：原版代码引用 `Roboto-Black`（Android 系统字体），桌面 Chromium 没有；app 自带的 TTF 要靠异步 FontFace 注册。旧 ref 在闪卡/总部上没等字体加载完就导出 → 数字走了系统 fallback，怎么调 ours 都压不下去。注入字体（或等 `document.fonts.ready`）后，本机渲染器与原版**逐像素一致**。
2. **关键词词典依赖 option 页**：名称/正文的字重（思源 Bold vs Normal）依赖原版的关键词词典加载。**必须先经 `#/card/make/option` 再进编辑页**，直进编辑页词典未加载，正文会是细体——`ref-numeric-canvas.png` 旧版就错在这里。真机用户必然经过首页，不受影响。
3. 附带发现：`FRADMCN.ttf`/`FRAMDCN.ttf`（Frank-Gothic Demi/Medium）**没有中文标点字形**（`。` 渲染出 .notdef 方框）。原版正文里的中文标点走的是浏览器逐字系统回退，桌面端无法用我们注册的字体稳定复刻——这是句号 P2 的真正成因。

## 2026-12-04 实测（ref-rebaseline 修正环境后）

- 空白单位卡：`max 1 / diff>2 0 / PASS`
- 名称+正文（无句号）：`max 1 / diff>2 0 / PASS`
- 默认闪卡：`max 1 / diff>2 0 / PASS`（原 max 252 / 0.5004%，字体竞态所致）
- 总部（波兰/HQ20）：`max 1 / diff>2 0 / PASS`（原 max 135 / 1.0953%，同上）
- 数值单位卡：`max 1 / diff>2 0 / PASS`（原 max 132 / 0.5905%，字体竞态 + 词典路径）
- 插画卡：`max 1 / diff>2 0 / PASS`
- 正文带"。"：`max 126 / diff>2 363 (0.0259%) / P2`——只剩句号一个字形；成因见上第 3 条，属跨引擎字形回退差，不是本机渲染器偏差。名称/正文/标点以外的所有像素 max 1。

顺带说明：本机 `ours-*.png` 在 11-30 最后几笔提交后就是当前状态（2026-12-04 重导与已提交版本逐字节一致）。
