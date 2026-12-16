---
状态：🟢 批次 b 完成（2026-12-17，T78 模板预设 / 版本历史 / DIY 库 全功能 + 真库交互测试）
最后更新：2026-12-17
上游来源：T78 任务卡（M9）+ 设计对照_方案A Y11 / Y12 + 旧库 diy.js（setMode L768-778 / applyTemplate L847-875 / savePreset L878-915 / refreshVersions L916-944 / deleteCard L458-471 / loadCard L411-456）+ 样机 11
---

# T78 · 模板预设 / 版本历史 / DIY 库

**门禁尾行**：`cargo nextest run --workspace --no-fail-fast` 全绿（本批后总数见 T77b 章尾行）；
`cargo clippy --workspace --all-targets` 0 error / 0 warning；`cargo fmt --check` 干净。

**测试**（`crates/kz-app/tests/diy_page.rs` 批次 b 新增 6 条，全部真链路）：

| 测试 | 覆盖链 |
|---|---|
| `diy_save_twice_then_revert` | 真库保存两次 → versions 两条（降序）；点 v1 → confirm → revert → 卡名回 v1 内容 + 码不变 + v3 新版本（历史不删） |
| `diy_library_load_delete_newcard` | 保存两张 → 库两行（名称 + 模板·版本标签）；载入 = 码 / 名回填 + persisted；删非当前卡（当前卡不动）；＋新卡（默认态 + 新码）；删当前载入卡 → 自动＋新卡 + 补发码 |
| `diy_preset_save_apply_chain` | 命名浮层（类型段钮 + 名称输入）→ bar 预设入库（取当前 RGB）→ 应用 = bar_show + 取色；词条预设入库 → 应用 = 追加去重（二次应用仍 1 条）；删除预设 confirm |
| `diy_location_mode_snapshot` | 总部快照 + 五国芯片套国家 / 英文名占位 + 真渲染 1000×1404 |
| `diy_flash_mode_snapshot` | 闪卡快照 + 色点选中 flash_color + template=flash |
| `diy_preset_mode_snapshot` | 预设页快照 + 右栏模板库控件在树 |

快照基线 4 张重建（`UPDATE_SNAPSHOTS=1`，决策 #105④）：`diy_skeleton` + `diy_location_mode` + `diy_flash_mode` + `diy_preset_mode`（入库资产 #55②）。

## 1. 应用语义四条对照（diy.js applyTemplate L847-875 逐条）

| 旧版 | 语义 | 落码 | 验证 |
|---|---|---|---|
| `kind==="bar"` | `barShow=true; barRgb=tpl.colorRgb` | `do_apply_preset` Bar 臂：`bar_show=true` + `bar_rgb=color_rgb` | apply_chain：bar_show=true、rgb=[178,45,63] |
| `kind==="keyword"` | `text=tpl.text‖tpl.name`；不在 keywords 才 push（去重） | Keyword 臂：`tpl.text.or(name)` 追加去重 | apply_chain：二次应用仍 1 条 |
| `kind==="type"` | 图复制进卡（保存时落盘）+ `categoryOffsetX/Y=tpl.offsetX/Y`、`categoryScale=tpl.scale‖1` | Type 臂：读预设图 → 位图进 RenderJob（渲染即时生效）+ data URL 置位（保存时 `diy_side_image_put(Type)`）+ 偏移 / 缩放覆盖 | 单元链路；渲染走 kz-media `draw_custom_type_image` 既有入口 |
| `kind==="corner"` | 图复制进卡 + `setIconOffsetX/Y`、`setIconScale=tpl.scale‖1` | Corner 臂：data URL 置位（保存落盘 Corner）+ 偏移 / 缩放覆盖；**渲染不画自定义角标**（偏差 5） | 偏移 / 缩放生效；图落盘待实机目测 |
| 收尾 | `setFormValues+scheduleRender`（应用后立即渲染） | `mark_dirty` → 35ms 防抖渲染请求 | 各测试 `wait_settled` |

## 2. 右栏功能面

- **版本历史**（Y11）：v{n} 降序 + 时间（HH:MM，ISO 截取）+ 当前版本绿点（#4d7a4a）；节头小字「回滚生成新版本」；点击 → confirm（「回滚到 vN？当前未保存修改会丢失」）→ `diy_card_revert` → 工作副本替换 + 版本历史刷新 + 画布重渲染；历史不删（store 口径）。
- **DIY 库**（Y12）：「DIY 库 N 张」节头 +「＋新卡」（库节头）；行 = 22×30 缩略（缺失用 `data/diy-assets/placeholder.jpg`，纹理按码缓存）+ 名称 + 「单位 · v3」式标签（模板 + 最新版本号，刷新列表时逐卡 `diy_card_versions` 一次性缓存）；点行载入（`diy_card_get` 全字段 → 模式随模板 → fit 缩放 → 渲染触发 →「已载入 xxx」）；行尾「删」→ confirm → `diy_card_soft_delete`；**删当前载入卡 → 自动＋新卡 + 补发码**（旧版 deleteCard 口径）。载入的插画 / 种类图从盘读位图进渲染，data URL 不回填（保存不重传，旧版 loadCard 后 payload image=undefined 同口径）；「已保存插画」灰字回显。
- **本地模板库**（预设模式右栏）：`diy_templates` 全量列表——预览位（bar=色块 / type,corner=图（纹理按 id 缓存）/ keyword=词首二字）+ 名称 + 类型标签 + 「应用」/「删除」（confirm「已应用的卡不受影响」）；「保存当前模板」黑底钮 → 命名浮层（类型段钮 + 名称 ≤40 输入）；「导入预设」「导出预设」占位禁用 + tooltip「随 T79 zip」；说明灰字（旧版 presetSide 文案 + 应用语义摘要）。

## 3. 保存预设校验（命名浮层确认）

名称 1–40 字（store `Error::Rule` 兜底）；**bar 型**取当前卡 RGB（恒有）；**type/corner 型**必须带各自上传图，缺 → toast 拒（浮层保持）；**keyword 型**必须带词条名。图经 `diy_template_image_put` 落 `diy/templates/{id}.{ext}` → `diy_template_save`（upsert）→ 列表刷新 + 已用输入清空（旧版 savePreset 同款）。

## 4. 产品 87 对齐

同一张卡保存两次 → 两条版本 ✓（`diy_save_twice_then_revert` 断言 `versions.len()==2` 且降序）；回滚 V1 → 画布显示 V1 内容（卡名回「新制卡」）✓；回滚生成新版本 v3、历史不删 ✓；kittest 交互测试（真库临时目录）覆盖 ✓。

## 5. 偏差留审

1. **预设左栏结构**：任务书四节并列（01 国标 / 02 种类 / 03 词条折叠 / 04 角标折叠），非旧版 presetKind 单选段——保存类型改在**命名浮层**选（任务书未给类型选择机制，拍板放浮层；旧版语义保留：四节输入按所选类型取值）。
2. **词条「英文/缩写」**：`DiyTemplatePreset` 无列（仅 `text`），输入为会话态不落库——留审（要落库需 store 迁移）。
3. **词条图标**：可上传入库（image_rel），应用链不消费（旧版 keyword 应用只用 text——同口径）。
4. **bar 型「上传底色图」**：任务书新增（旧版 bar 无图）；图可入库，bar 应用语义仍 = barShow+RGB（旧版 L848-849 不动）。
5. **corner 自定义图渲染不画**：kz-media 渲染器无自定义角标入口（白名单外不改）——图随保存落盘、偏移 / 缩放生效，卡面仍画官方 12 套角标；挂账与插画 Arc 入口族（批 a 偏差 1）同批处理。
6. **预设缩放区间 0~2 步 0.05**（任务书；旧版 0~3）——按任务书落。
7. **app.rs 最小接线（白名单外，2 处已记 T77b 章）**：预设图 rfd 通道 + Ctrl+S 分支。
8. **「＋新卡」落 DIY 库节头**（任务书「顶栏或库节头」二选一拍板）。
9. **载入后 not persisted 校验**：`diy_card_get` 只取活动卡（软删行不可载入——get 判删口径）。
