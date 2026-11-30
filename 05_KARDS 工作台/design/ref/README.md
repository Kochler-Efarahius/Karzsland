# DIY 像素基准

- `ref-unit.png`：原版 `desktop/app` 默认单位卡（1000×1404）。
- `ours-unit.png`：本机空白单位卡。
- `ref-unit-canvas.png`：原版单位卡，名称“验收卡”、正文“闪击”、美国/步兵/精英。
- `ours-unit-fields.png`：本机同字段单位卡。
- `ref-unit-canvas-punct.png`：原版同字段正文“闪击。”，用于记录中文句号差异。
- `ours-unit-fields-punct.png`：本机同字段正文“闪击。”。
- `ref-flash-canvas.png` / `ours-flash.png`：原版与本机默认闪卡（金色/步兵/美国/费用 0）。
- `ref-location-canvas.png` / `ours-location.png`：原版与本机总部（波兰、HQ 20）。
- `ref-numeric-canvas.png` / `ours-numeric.png`：原版与本机数值单位卡（费用 5/行动 2/攻 6/防 7，名称“数值卡”）。
- `ref-art-canvas.png` / `ours-art.png`：原版与本机上传插画卡（`art-test.png`，800×800 棋盘）。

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
node design/ref-location.mjs       # 总部原版 ref-location-canvas.png
node design/export-ours-location.mjs # 总部本机 ours-location.png
node design/ref-numeric.mjs        # 数值原版 ref-numeric-canvas.png
node design/export-ours-numeric.mjs # 数值本机 ours-numeric.png
node design/ref-art.mjs            # 插画原版 ref-art-canvas.png
node design/export-ours-art.mjs    # 插画本机 ours-art.png
python design/diff-png.py design/ref/ref-unit.png design/ref/ours-unit.png
python design/diff-png.py design/ref/ref-unit-canvas.png design/ref/ours-unit-fields.png
python design/diff-png.py design/ref/ref-unit-canvas-punct.png design/ref/ours-unit-fields-punct.png
python design/diff-png.py design/ref/ref-flash-canvas.png design/ref/ours-flash.png
python design/diff-png.py design/ref/ref-location-canvas.png design/ref/ours-location.png
python design/diff-png.py design/ref/ref-numeric-canvas.png design/ref/ours-numeric.png
python design/diff-png.py design/ref/ref-art-canvas.png design/ref/ours-art.png
```

2026-11-30 实测：
- 空白单位卡：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 名称+正文（无句号）：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`
- 正文带“。”：`max 126 / diff>0 400 (0.0285%) / diff>2 363 (0.0259%) / FAIL(max)`；差异只在句号字形，记 P2。
- 默认闪卡：`max 252 / diff>2 7025 (0.5004%) / FAIL`；差异只在左上费用/行动数字字重，金框/底板/国标/稀有度已对齐，记 P2。
- 总部（波兰/HQ20）：`max 135 / diff>2 15378 (1.0953%) / FAIL`；鹰徽、盾、木框、20 的位置基本对齐，差异集中在数字 20 的字重/字号，记 P2。
- 数值单位卡：`max 132 / diff>2 8290 (0.5905%) / FAIL`；名称/正文/框/国标/底板位置对齐，差异集中在费用/行动/攻/防数字与名称字重，记 P2。
- 插画卡：`max 1 / diff>0 15 (0.0011%) / diff>2 0 / PASS`；上传图、遮罩裁切、底板覆盖均与原版一致。

注意：原版代码与 APK 素材明确使用 **Roboto-Black**（150/160/109/65/124/180px）；桌面参考导出在 flash/location 数字上疑似走了系统 fallback，因此这几个 P2 数字只作参考，以 base.apk 的 Roboto-Black 为准。

仍待扩：把 P2 数字字重差异消到 max≤2（需在真实 APK/WebView 上取基准）。
