# DIY 像素基准

- `ref-unit.png`：原版 `desktop/app` 默认单位卡（1000×1404）。
- `ours-unit.png`：本机空白单位卡。
- `ref-unit-canvas.png`：原版单位卡，名称“验收卡”、正文“闪击”、美国/步兵/精英。
- `ours-unit-fields.png`：本机同字段单位卡。
- `ref-unit-canvas-punct.png`：原版同字段正文“闪击。”，用于记录中文句号差异。

比较前把 RGBA 按白底合成，避免原版透明画布区被当成颜色差。

复跑：

```powershell
cd "05_KARDS 工作台"
node design/ref-export.mjs        # 默认卡 ref-unit.png
node design/export-ours.mjs       # 空白卡 ours-unit.png
node design/ref-canvas.mjs        # 名称/正文原版 ref-unit-canvas.png
node design/export-ours-fields.mjs# 同字段 ours-unit-fields.png
python design/diff-png.py design/ref/ref-unit.png design/ref/ours-unit.png
python design/diff-png.py design/ref/ref-unit-canvas.png design/ref/ours-unit-fields.png
```

2026-11-30 实测：
- 空白单位卡：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 名称+正文（无句号）：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 正文带“。”：`max 126 / diff>2 396 (0.0282%) / FAIL(max)`；差异只在句号字形，记为 P2。

仍待扩：数值/插画/总部/闪卡/预设的像素矩阵。
