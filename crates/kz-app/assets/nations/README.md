# nations/ — 国家图标（临时资产）

来源：旧库 `05_KARDS 工作台\frontend\assets\nations\`（根见本机路径表 `paths.legacy_db_dir`；2026-12-09 复制，资产盘点 A1）。

- 命名：`<国别码>.png`（ger/eng/jap/sov/usa/fra/ita/pol/fin/anz/neu）+ `_k` / `_w` 两个变体。
- **状态：临时占位，需求方已拍板后续重新找图替换**（2026-12-09）。替换时整目录换掉即可，勿改名格式。
- **澳新（anz）例外**：2026-12-13 按需求方指示换源 = KARDS Wiki「澳新军团」页徽章原图（kards.miraheze.org/wiki/澳新军团）的**内圈**（米白圆 + 红色徽记），蓝色外圈去掉。原始尺寸只有 132×132；黑白两个变体 = 徽标 + 圆环线圈（6px 环、无实心底，与其余九国的线稿风格一致；黑 #322D2D、白 #DBD5C8 与苏联图标同色。2026-12-13 先做过实心圆徽，需求方过目后当场返工成线圈——「去掉大片黑色区域」）。
- **中立（neu）2026-12-15 补齐（决策 #104⑥）**：来源 = Kards-DIY 原件下 `desktop\app\assets\CardMake\country\中立.png`（根见本机路径表 `paths.kards_diy_dir`）（游戏菱形徽标 123×127，米白圈 + 深灰芯）。按需求方口径**不绘制内芯、只留菱形圈的内外两沿**：灰度 `-level 40%,56%` 作亮度蒙版（芯亮度约 50 → 0、圈约 195 → 255）× 原 alpha（外沿抗锯齿沿用）→ `CopyOpacity` 贴纯色。`neu_k.png` = #322D2D、`neu_w.png` = #DBD5C8（与澳新 / 苏联同色），`neu.png` = 原圈色（128 色调色板）。三个都是 123×127 的索引 PNG（带 tRNS 透明），各 2–3KB。
- 版权地位与卡图相同：非官方粉丝项目，最终版权归 1939 Games（见 crates/kz-app/assets/legal/copyright.md）。
