# DIY 像素基准

- `ref-unit.png`：原版 `desktop/app` 默认单位卡（1000×1404）。
- `ours-unit.png`：本机空白单位卡。
- `ref-unit-canvas.png`：原版单位卡，名称“验收卡”、正文“闪击”、美国/步兵/精英。
- `ours-unit-fields.png`：本机同字段单位卡。
- `ref-unit-canvas-punct.png`：原版同字段正文“闪击。”，用于记录中文句号差异。
- `ours-unit-fields-punct.png`：本机同字段正文“闪击。”。
- `ref-flash-canvas.png` / `ours-flash.png`：原版与本机默认闪卡（金色/步兵/美国/费用 0）。

比较前把 RGBA 按白底合成，避免原版透明画布区被当成颜色差。

复跑：

```powershell
cd "05_KARDS 工作台"
node design/ref-export.mjs         # 默认卡 ref-unit.png
node design/export-ours.mjs        # 空白卡 ours-unit.png
node design/ref-canvas.mjs         # 名称/正文原版 ref-unit-canvas.png
node design/export-ours-fields.mjs # 同字段 ours-unit-fields.png
node design/export-ours-punct.mjs  # 带句号 ours-unit-fields-punct.png
node design/ref-routes.mjs         # 闪卡原版 ref-flash-canvas.png
node design/export-ours-flash.mjs  # 闪卡本机 ours-flash.png
python design/diff-png.py design/ref/ref-unit.png design/ref/ours-unit.png
python design/diff-png.py design/ref/ref-unit-canvas.png design/ref/ours-unit-fields.png
python design/diff-png.py design/ref/ref-unit-canvas-punct.png design/ref/ours-unit-fields-punct.png
python design/diff-png.py design/ref/ref-flash-canvas.png design/ref/ours-flash.png
```

2026-11-30 实测：
- 空白单位卡：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 名称+正文（无句号）：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 正文带“。”：`max 126 / diff>0 400 (0.0285%) / diff>2 363 (0.0259%) / FAIL(max)`；差异只在句号字形，diff>2 仍低于 0.1%，但 max≤2 未达标，记为 P2。
- 默认闪卡：`max 252 / diff>2 6158 (0.4386%) / FAIL`；差异集中在左上费用/行动数字的字重与位置（原版 0 更细），其余金框/底板/国标/稀有度已对齐，记为 P2。

仍待扩：数值/插画/总部的完整像素矩阵。
