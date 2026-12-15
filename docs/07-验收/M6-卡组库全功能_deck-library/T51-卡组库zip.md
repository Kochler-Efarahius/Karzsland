---
状态：🔨 代码完成 + 门禁全绿（2026-12-15；实机验证攒收口）
任务卡：M6 · T51（卡组库 zip；#101⑤ 浮层口径 / 旧版 packs.py 对应）
---

# T51 · 卡组库 zip

## 已落码（三层）

| 层 | 交付 | 验证 |
|---|---|---|
| kz-core `packs.rs`（纯函数零 IO） | `PackEntry` / `PackManifest` / `PackSkipped`（decks.json 条目与 manifest 形状，旧版 `packs.py` 逐字段对应）；`pack_entry`（DIY 双因跳过：显式 mode =「DIY 卡组」、内容违规 #91 =「含 DIY 卡」；`build_code` 失败 =「无法生成卡组代码」）；`parse_entries`（数组校验 + 上限 200）；`plan_import`（逐条分流：缺码/非对象/DIY 段 → skipped，坏码/主=盟/规则把关 → errors，**单条失败不中断**；把关出口 = `import_cards_into` 与界面加卡同一份）；`unique_name`（同名 (2)/(3) 半角括号，库内名 + 本次已用占位）；`safe_image_name`（剥 Windows 非法字符 + 40 字截断 + `-2` 去重）；`pack_order`（高亮优先、更新新在前） | core 单测 **9/9**：条目生成与跳过原因、manifest 往返、数组守卫、排序、分流矩阵（同名改 (2) + 高亮 patch + 坏码/DIY 段/非对象）、**超限拒绝**（同码 40 张 > 同名上限 4 → errors 整条拒）、主=盟拒、唯一名、图片名 |
| kz-store `packs.rs`（IO + 事务） | `pack_export`（zip 组装：manifest.json + decks.json + README + 可选 images/；`image_of` 闭包注入渲染——kz-media 依赖不进 store）；`pack_import`（解包 → `parse_entries` → **备份 → 整包事务逐条 insert**）；`make_pack_backup`（`VACUUM INTO` `before-pack-{millis}-{seq}.db`，**滚动保留 5 份**独立计数，失败只告警不阻断——决策 #22 口径）；zip = `zip 9.9.0 default-features=false`（Stored，**与 kz-media 同款零增量**，T40 拍板；本仓包旧版 Python 可读，旧版 deflate 包反向不兼容，读侧报「zip 文件非法」） | store 集成 **6/6**：**产品 62**（导出→空库导入 2 套全还原：名/高亮/39 张/码逐字节往返 + 备份已生成）、**产品 63**（DIY 跳过 + manifest.skipped 带原因 + 只还原官方一套）、同名再导入 (2)、坏条目不阻断好条目（errors=1 + 入库 1）、备份 6 次导入后恰 5 份、坏字节拒绝 |
| kz-app（界面） | 页头「导入 zip / 导出 zip」两钮从置灰转正（`export_zip_request`/`import_zip_request` 上报）；新 `pages/pack_io.rs` 两浮层：**导出勾选浮层**（#101⑤ B 方案：标题 + 说明两行 + 自绘勾选方块「附带卡组图片」+ 取消/导出，M-06 动画）；**导入结果浮层**（摘要行「导入 N 套 · 跳过 M · 错误 K」+ 三段列表名称/原因右对齐 + 滚动 + 关闭）；`export_zip`（rfd 落 `卡组库-YYYY-MM-DD.zip`，含图同步渲染藏浮层后——T47 出图同口径）；`import_zip`（rfd 选文件 → 读字节 → pack_import → 设置键开 = 结果浮层 / 关 = toast 摘要 #101⑤） | 快照重建 12 张（页头两钮灰→黑字 diff，逐张抽验确认）；门禁全绿 |
| 设置键 | `IMPORT_RESULT_POPUP`（`import_result_popup`，默认 true，bool 校验组）——#101⑤「UI 随 M10、键先立」 | kz-core settings 校验复跑全绿 |

## 口径记录（需求方 2026-12-15 批复「按建议执行」）

1. zip 单条导入**违规整条拒绝**进 errors（与界面粘贴导入「警告仍保存」不同语义并存——官方包不该带违规）
2. 导入前备份滚动 **5 份**（`用户数据_user/backups/`，与启动安全副本 3 份分开计数）
3. 含图导出**同步渲染**藏浮层后（与 T47 出图同一决策路径，实机明显卡顿再议后台线程）
4. HQ 不还原（码里没有 HQ——旧版 hqCode 同口径，产品 62「全部还原」以码为准 + 高亮/caps patch）
5. decks.json 条目字段 = Rust 版 snake_case（`hq_name` 而非旧版 `hqCode`）；**字节级互通不追**（deflate 已不兼容），语义对齐

## 门禁

- kz-core 9/9 新增 + kz-store 6/6 新增；workspace **243/243**（222 既有 + 15 新增 + 6 接口第 4 册）+ clippy 0 + fmt 0
- 快照重建 12 张（页头钮转正）+ kz-api 契约 6 例（见 T52）

## 本轮踩坑（修复入库）

- **快照测试 UNIQUE 撞号**：kz-app harness 临时库目录 = `kz-app-test-{pid}-{tag}`（固定名）——跨进程 pid 复用 + 上个进程 guard 清理失败的正常名残留 → 新进程 `remove_dir_all` 被吞（`let _`）→ open 到旧库 → 固定 id 样例（`d0`–`d6`）insert 撞 UNIQUE。坑 #45 族新变体（本轮起 `decks_delete_confirm_flow`/`one_px` 串行复现，非偶发）。修：目录名加纳秒后缀（harness.rs 一行），串行 23/23 恒绿。
- `plan_one` 首版把解析出的卡表先 collect 进 Deck 又逐张 `import_cards_into` 加一遍 → 把关语义翻倍（第一张就超同名上限）。修：空卡表起始，由把关出口逐张填。

## 挂账（收口批）

1. 实机清单：导出勾选浮层勾选/取消手感、含图导出耗时（50 套 × ~0.2s 同步是否卡顿→决定后台线程）、导入结果浮层三段显示、同名改 (2) 实机确认
2. 浮层样式按 #101⑤ 批准口径落码，样机无此浮层——实机过目挂收口批
3. 设置页 `import_result_popup` 开关 UI（M10）
4. 旧版 deflate zip 包读兼容：如有旧版导出的包存量再议（开 `deflate` feature，估 +150KB exe）
