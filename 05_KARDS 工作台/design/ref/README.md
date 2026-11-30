# DIY 像素基准

- `ref-unit.png`：原版 `desktop/app` 默认单位卡（1000×1404，Edge headless 导出）。
- `ours-unit.png`：工作台当前渲染器的空白单位卡（同样的默认字段）。
- 比较前把 RGBA 按白底合成，避免原版透明画布区被当成颜色差。

复跑：

```powershell
# 1) 原版 desktop 服务已起在 5178
cd "05_KARDS 工作台"
node design/ref-export.mjs          # 导出 design/ref/ref-unit.png
node design/export-ours.mjs         # 导出 design/ref/ours-unit.png
python design/diff-png.py design/ref/ref-unit.png design/ref/ours-unit.png
```

2026-11-30 实测：`size (1000,1404) / max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`。
这是**空白单位卡**的基准；带文字/数值/插画/预设的矩阵还要继续扩。
