# 决策记录（ADR 目录）

> 用途：一条决策一个文件，本索引是唯一入口；查某条决策 = 按编号在下方通览表打开单个文件。

## 结构说明

- 一条决策一个文件，文件名 = `NNNN-slug.md`（四位编号 + 英文短名）；**编号永不复用**，废止也不删除文件。
- front matter 字段：`id` = 决策编号；`date` = 拍板日期；`status` = 状态；`superseded-by` = 取代本条的决策编号（仅 superseded 填写，可多个）。
- 状态三值：`accepted` = 现行有效；`superseded` = 已被后续决策取代（正文保留原表述 + 原文存档）；`rejected` = 已否决未落地（当前无）。
- 正文结构固定：一句话用途 → 决定 → 理由 → 放弃的方案（每条决策必须带「放弃的方案」）；正文中出现的「本机路径表」指不入库的 `local/machine.json`（键目表 local/machine.md），仓库内不写本机绝对路径。

## 书写约定

- 正文引用决策写 `决策 #N`；裸 `#N` 默认指决策；已知坑一律写 `坑 #N`（与 `docs/gotchas.md` 的编号区分）。

## 新增决策的做法

- 取当前最大编号加一，照任一现有文件的结构新建 `NNNN-slug.md`，并在下方通览表末尾登记一行；被取代时原文件改 `status` 并补 `superseded-by`，不删除。
- 落档后跑 `python tools/check/check_repo.py`，决策目录断言（decisions 组）必须过。

## 通览表

| # | 日期 | 标题 | 状态 | 文件 |
| --- | --- | --- | --- | --- |
| 1 | 2026-12-09 | GUI = egui 全 Rust 原生 | accepted | [0001-gui-framework-egui.md](0001-gui-framework-egui.md) |
| 2 | 2026-12-09 | 设计语言 = YSL | superseded | [0002-design-language-ysl.md](0002-design-language-ysl.md) |
| 3 | 2026-12-09 | 字体 = 转换版思源黑体 TTF | accepted | [0003-font-source-han-ttf.md](0003-font-source-han-ttf.md) |
| 4 | 2026-12-09 | v1 范围 = 卡牌库 + 卡组构筑 | superseded | [0004-v1-scope.md](0004-v1-scope.md) |
| 5 | 2026-12-09 | 只迁官方数据，用户库从零 | accepted | [0005-official-data-only.md](0005-official-data-only.md) |
| 6 | 2026-12-09 | API = /api/v1 契约 | accepted | [0006-api-v1-openapi.md](0006-api-v1-openapi.md) |
| 7 | 2026-12-09 | 官方数据 jsonl+卡图唯一事实源 | accepted | [0007-official-source-jsonl.md](0007-official-source-jsonl.md) |
| 8 | 2026-12-09 | 移动端预留 kz-ffi 占位 | superseded | [0008-mobile-ffi-placeholder.md](0008-mobile-ffi-placeholder.md) |
| 9 | 2026-12-09 | 需求采访细项取舍 | superseded | [0009-interview-tradeoffs.md](0009-interview-tradeoffs.md) |
| 10 | 2026-12-09 | 违规卡硬拦 + 原因提示 | superseded | [0010-invalid-card-hard-block.md](0010-invalid-card-hard-block.md) |
| 11 | 2026-12-09 | GitHub 推送目标待重定 | superseded | [0011-push-target-tbd.md](0011-push-target-tbd.md) |
| 12 | 2026-12-09 | 放大浮层同款 + 编辑器仅拖拽 | superseded | [0012-zoom-overlay-drag-only.md](0012-zoom-overlay-drag-only.md) |
| 13 | 2026-12-09 | 违规卡 = 置灰禁用 | accepted | [0013-invalid-card-disabled.md](0013-invalid-card-disabled.md) |
| 14 | 2026-12-09 | 今日一卡点击 = 仅跳卡牌库 | superseded | [0014-daily-card-click.md](0014-daily-card-click.md) |
| 15 | 2026-12-09 | 数据安全 = 仅手动备份 | superseded | [0015-manual-backup-only.md](0015-manual-backup-only.md) |
| 16 | 2026-12-09 | 文件命名「中文名_英文名」规则 | superseded | [0016-file-naming-convention.md](0016-file-naming-convention.md) |
| 17 | 2026-12-09 | 渲染后端 = wgpu；glow 后备 | superseded | [0017-render-backend-wgpu.md](0017-render-backend-wgpu.md) |
| 18 | 2026-12-09 | 字体 = 构建期子集 + 系统兜底 | accepted | [0018-font-subset-build.md](0018-font-subset-build.md) |
| 19 | 2026-12-09 | 用户库 = SQLite 整存整取 | accepted | [0019-user-db-sqlite.md](0019-user-db-sqlite.md) |
| 20 | 2026-12-09 | 依赖版本基线锁定 | accepted | [0020-version-baseline.md](0020-version-baseline.md) |
| 21 | 2026-12-09 | HTTP 降级为可选适配层 | accepted | [0021-http-optional-adapter.md](0021-http-optional-adapter.md) |
| 22 | 2026-12-09 | 数据安全基线（副本/WAL/留痕） | accepted | [0022-data-safety-baseline.md](0022-data-safety-baseline.md) |
| 23 | 2026-12-09 | 架构手册为 agent 常驻入口 | accepted | [0023-architecture-handbook.md](0023-architecture-handbook.md) |
| 24 | 2026-12-09 | GitHub 推送目标落定 | accepted | [0024-github-push-target.md](0024-github-push-target.md) |
| 25 | 2026-12-09 | 质量目标四准绳立档 | accepted | [0025-quality-goals.md](0025-quality-goals.md) |
| 26 | 2026-12-09 | 目录命名分层规则 | superseded | [0026-dir-naming-layers.md](0026-dir-naming-layers.md) |
| 27 | 2026-12-09 | 官方数据解析归属 kz-core | accepted | [0027-official-data-in-core.md](0027-official-data-in-core.md) |
| 28 | 2026-12-09 | serve 永远无窗三态口径 | accepted | [0028-serve-headless.md](0028-serve-headless.md) |
| 29 | 2026-12-09 | 用户数据移出 data/ 平级目录 | accepted | [0029-user-data-dir.md](0029-user-data-dir.md) |
| 30 | 2026-12-09 | 卡组规则修正 + 总部占位化 | accepted | [0030-deck-rule-hq-placeholder.md](0030-deck-rule-hq-placeholder.md) |
| 31 | 2026-12-09 | 官方源 trait 预留扩展 | accepted | [0031-official-source-trait.md](0031-official-source-trait.md) |
| 32 | 2026-12-09 | 可构筑口径 = 仅官方卡 | accepted | [0032-playable-official-only.md](0032-playable-official-only.md) |
| 33 | 2026-12-09 | 预备卡可构筑口径 | accepted | [0033-reserve-pool-buildable.md](0033-reserve-pool-buildable.md) |
| 34 | 2026-12-09 | 界面沿用方案 A 实物 | accepted | [0034-design-language.md](0034-design-language.md) |
| 35 | 2026-12-09 | 目标 = 全量复刻旧版 9 页 | accepted | [0035-full-replication-scope.md](0035-full-replication-scope.md) |
| 36 | 2026-12-09 | 旧版交互全量恢复 | accepted | [0036-legacy-interactions.md](0036-legacy-interactions.md) |
| 37 | 2026-12-09 | 唯一行为改动 = 违规置灰 | accepted | [0037-violation-gray-only.md](0037-violation-gray-only.md) |
| 38 | 2026-12-09 | 规划 = 里程碑+任务卡+验收 | accepted | [0038-milestone-planning.md](0038-milestone-planning.md) |
| 39 | 2026-12-09 | 动效进范围 M-01–M-18 | accepted | [0039-motion-in-scope.md](0039-motion-in-scope.md) |
| 40 | 2026-12-09 | 顶栏新建换全局搜索框 | accepted | [0040-global-search-topbar.md](0040-global-search-topbar.md) |
| 41 | 2026-12-09 | 卡组库一行 8 列口径 | accepted | [0041-deck-grid-columns.md](0041-deck-grid-columns.md) |
| 42 | 2026-12-09 | 卡组图沿用旧版改四处 | accepted | [0042-deck-image-tweaks.md](0042-deck-image-tweaks.md) |
| 43 | 2026-12-09 | 快捷键可自定义 + 栅格 | accepted | [0043-hotkey-customizable.md](0043-hotkey-customizable.md) |
| 44 | 2026-12-09 | 外部资源目录只读参照 | accepted | [0044-external-readonly-refs.md](0044-external-readonly-refs.md) |
| 45 | 2026-12-09 | 复审转正 + 搜索细节确认 | accepted | [0045-review-confirmations.md](0045-review-confirmations.md) |
| 46 | 2026-12-09 | 待定区八项集中拍板 | accepted | [0046-pending-batch-decisions.md](0046-pending-batch-decisions.md) |
| 47 | 2026-12-10 | 卡牌瓦片定稿纯卡图 | accepted | [0047-card-tile-pure.md](0047-card-tile-pure.md) |
| 48 | 2026-12-10 | 动效验收放宽 + 黑屏根除 | accepted | [0048-motion-accept-relaxed.md](0048-motion-accept-relaxed.md) |
| 49 | 2026-12-10 | 设计基准三层固定 | accepted | [0049-design-baseline-layers.md](0049-design-baseline-layers.md) |
| 50 | 2026-12-10 | 视觉取证双通道定档 | accepted | [0050-visual-evidence-channels.md](0050-visual-evidence-channels.md) |
| 51 | 2026-12-10 | 上传口径收紧 + docs 整形 | accepted | [0051-upload-policy-tighten.md](0051-upload-policy-tighten.md) |
| 52 | 2026-12-10 | 卡图 1763 张撤出 GitHub | accepted | [0052-card-images-local.md](0052-card-images-local.md) |
| 53 | 2026-12-10 | 缩略图缓存定 JPEG | accepted | [0053-thumb-cache-jpeg.md](0053-thumb-cache-jpeg.md) |
| 54 | 2026-12-10 | 轻量化 = glow + 依赖瘦身 | accepted | [0054-glow-lightweight.md](0054-glow-lightweight.md) |
| 55 | 2026-12-10 | M2 开工前四项拍板 | accepted | [0055-m2-kickoff-decisions.md](0055-m2-kickoff-decisions.md) |
| 56 | 2026-12-11 | 首页重做三屏宣传画面 | accepted | [0056-home-three-screens.md](0056-home-three-screens.md) |
| 57 | 2026-12-11 | 第一屏鼠标墨迹显影 | accepted | [0057-ink-trail-hover.md](0057-ink-trail-hover.md) |
| 58 | 2026-12-11 | 首页返工一批五项 | accepted | [0058-home-rework-1.md](0058-home-rework-1.md) |
| 59 | 2026-12-11 | 首页返工二批 | accepted | [0059-home-rework-2.md](0059-home-rework-2.md) |
| 60 | 2026-12-11 | 首页返工三批（metaball） | accepted | [0060-home-rework-3.md](0060-home-rework-3.md) |
| 61 | 2026-12-11 | 首页返工四批（液体带） | accepted | [0061-home-rework-4.md](0061-home-rework-4.md) |
| 62 | 2026-12-11 | 首页返工五批 | accepted | [0062-home-rework-5.md](0062-home-rework-5.md) |
| 63 | 2026-12-11 | 第一屏蒙版层序定稿 | accepted | [0063-mask-layer-order.md](0063-mask-layer-order.md) |
| 64 | 2026-12-11 | 白字增强 + 墨迹采样闸 | accepted | [0064-white-text-ink-gate.md](0064-white-text-ink-gate.md) |
| 65 | 2026-12-11 | 首页纹理离页驱逐 | accepted | [0065-texture-eviction.md](0065-texture-eviction.md) |
| 66 | 2026-12-12 | 渲染走 softbuffer 软渲染 | accepted | [0066-software-rendering.md](0066-software-rendering.md) |
| 67 | 2026-12-12 | 程序优化四原则立档 | accepted | [0067-perf-principles.md](0067-perf-principles.md) |
| 68 | 2026-12-12 | rusqlite bundled 门控 | accepted | [0068-sqlite-bundled-gated.md](0068-sqlite-bundled-gated.md) |
| 69 | 2026-12-12 | 卡组库布局终稿 + 彩蛋 | accepted | [0069-deck-layout-final.md](0069-deck-layout-final.md) |
| 70 | 2026-12-13 | 无头接口直读写用户库 | accepted | [0070-serve-direct-db.md](0070-serve-direct-db.md) |
| 71 | 2026-12-13 | 首页接卡组按现行版写 | accepted | [0071-home-deck-access.md](0071-home-deck-access.md) |
| 72 | 2026-12-13 | F11 连拍取证模式 | accepted | [0072-burst-capture.md](0072-burst-capture.md) |
| 73 | 2026-12-13 | 半像素线宽物理对齐 | accepted | [0073-pixel-aligned-lines.md](0073-pixel-aligned-lines.md) |
| 74 | 2026-12-13 | 接口建卡组不限主国 | accepted | [0074-api-deck-nation-free.md](0074-api-deck-nation-free.md) |
| 75 | 2026-12-13 | 澳新国家图标换源 | accepted | [0075-anzac-icon-source.md](0075-anzac-icon-source.md) |
| 76 | 2026-12-13 | 软删卡组名可复用 | accepted | [0076-deleted-name-reuse.md](0076-deleted-name-reuse.md) |
| 77 | 2026-12-13 | 「上一次的卡组」口径 | accepted | [0077-last-deck-definition.md](0077-last-deck-definition.md) |
| 78 | 2026-12-13 | 窗口钳制口径修正 | accepted | [0078-window-clamp-fix.md](0078-window-clamp-fix.md) |
| 79 | 2026-12-13 | 描边宽度物理像素化 | accepted | [0079-stroke-physical-px.md](0079-stroke-physical-px.md) |
| 80 | 2026-12-13 | 编辑器入口 = 双击卡组卡 | accepted | [0080-editor-entry-dblclick.md](0080-editor-entry-dblclick.md) |
| 81 | 2026-12-13 | 编辑器筛选与卡牌库同款 | accepted | [0081-editor-filter-full.md](0081-editor-filter-full.md) |
| 82 | 2026-12-13 | 主盟国切换转 DIY 模式 | accepted | [0082-nation-switch-diy.md](0082-nation-switch-diy.md) |
| 83 | 2026-12-13 | 编辑器三栏 253 同宽 | accepted | [0083-editor-columns-253.md](0083-editor-columns-253.md) |
| 84 | 2026-12-13 | 退出落库 + 继续编辑卡 | accepted | [0084-continue-editing-card.md](0084-continue-editing-card.md) |
| 85 | 2026-12-14 | 候选区三态 DIY 可入 | accepted | [0085-editor-three-modes.md](0085-editor-three-modes.md) |
| 86 | 2026-12-14 | T36 交互与落库口径 | accepted | [0086-t36-interaction-rules.md](0086-t36-interaction-rules.md) |
| 87 | 2026-12-14 | 「继续编辑」卡定稿改版 | accepted | [0087-continue-card-revamp.md](0087-continue-card-revamp.md) |
| 88 | 2026-12-14 | 页脚不设撤销/状态行 | accepted | [0088-footer-no-undo.md](0088-footer-no-undo.md) |
| 89 | 2026-12-14 | 卡组上限 39 + HQ 占位 | accepted | [0089-deck-cap-39.md](0089-deck-cap-39.md) |
| 90 | 2026-12-14 | 编辑器限制单钮 | accepted | [0090-limit-toggle-single.md](0090-limit-toggle-single.md) |
| 91 | 2026-12-14 | DIY 卡组判定四标准 | accepted | [0091-diy-deck-criteria.md](0091-diy-deck-criteria.md) |
| 92 | 2026-12-14 | 费用曲线浮层口径 | accepted | [0092-cost-curve-overlay.md](0092-cost-curve-overlay.md) |
| 93 | 2026-12-14 | T39 二轮缩略居中改 | accepted | [0093-t39-round2.md](0093-t39-round2.md) |
| 94 | 2026-12-14 | M4 收口第三轮批注 | accepted | [0094-m4-final-notes.md](0094-m4-final-notes.md) |
| 95 | 2026-12-14 | M5 文本卡表往返口径 | accepted | [0095-m5-text-roundtrip.md](0095-m5-text-roundtrip.md) |
| 96 | 2026-12-14 | T45 国家行口径两项 | accepted | [0096-t45-nation-line.md](0096-t45-nation-line.md) |
| 97 | 2026-12-14 | T46 导出接口三口径 | accepted | [0097-t46-export-api.md](0097-t46-export-api.md) |
| 98 | 2026-12-14 | T46 收尾 UTC 文件名 | accepted | [0098-t46-final-two.md](0098-t46-final-two.md) |
| 99 | 2026-12-14 | 可维护性轮次口径立档 | accepted | [0099-maintainability-rounds.md](0099-maintainability-rounds.md) |
| 100 | 2026-12-14 | 卡图容器化 + WebP 迁移 | accepted | [0100-cardpack-webp.md](0100-cardpack-webp.md) |
| 101 | 2026-12-15 | T47 操作面板五项定稿 | accepted | [0101-t47-panel-layout.md](0101-t47-panel-layout.md) |
| 102 | 2026-12-15 | 封面直接覆盖不确认 | accepted | [0102-cover-no-confirm.md](0102-cover-no-confirm.md) |
| 103 | 2026-12-15 | M6 实机修订批五项 | accepted | [0103-m6-revision-1.md](0103-m6-revision-1.md) |
| 104 | 2026-12-15 | M6 修订二批六项 | accepted | [0104-m6-revision-2.md](0104-m6-revision-2.md) |
| 105 | 2026-12-15 | M7 开工五项批复 | accepted | [0105-m7-kickoff.md](0105-m7-kickoff.md) |
| 106 | 2026-12-16 | 分析图自绘零新增依赖 | accepted | [0106-charts-selfdrawn.md](0106-charts-selfdrawn.md) |
| 107 | 2026-12-16 | 上传口径放开自动推送 | accepted | [0107-upload-policy-open.md](0107-upload-policy-open.md) |
| 108 | 2026-12-16 | M7 执行批八项拍板 | accepted | [0108-m7-exec-batch.md](0108-m7-exec-batch.md) |
| 109 | 2026-12-16 | 白板页实机修订批 R1 | accepted | [0109-board-revision-r1.md](0109-board-revision-r1.md) |
| 110 | 2026-12-16 | M8 执行批八项拍板 | accepted | [0110-m8-exec-batch.md](0110-m8-exec-batch.md) |
| 111 | 2026-12-17 | M9 执行批十项拍板 | accepted | [0111-m9-exec-batch.md](0111-m9-exec-batch.md) |
| 112 | 2026-12-17 | 实机过目修订三批六项 | accepted | [0112-revision-batch-3.md](0112-revision-batch-3.md) |
| 113 | 2026-12-17 | P3 主界面先于缩略图缓存 | accepted | [0113-p3-ui-first.md](0113-p3-ui-first.md) |
| 114 | 2026-12-17 | M10 开工批五项拍板 | accepted | [0114-m10-kickoff.md](0114-m10-kickoff.md) |
| 115 | 2026-12-17 | M10 草图拍板 + 全自动授权 | accepted | [0115-m10-sketch-auth.md](0115-m10-sketch-auth.md) |
| 116 | 2026-12-17 | M10 执行批十项拍板 | accepted | [0116-m10-exec-batch.md](0116-m10-exec-batch.md) |
| 117 | 2026-12-17 | P4 图片加载调度 | accepted | [0117-p4-image-loading.md](0117-p4-image-loading.md) |
| 118 | 2026-12-17 | P7 软件窗口提交策略 | accepted | [0118-p7-frame-present.md](0118-p7-frame-present.md) |
| 119 | 2026-12-17 | M11 Windows 交付规划 | accepted | [0119-m11-delivery-plan.md](0119-m11-delivery-plan.md) |
| 120 | 2026-12-18 | M11 v1.0.0 本地两包发布 | accepted | [0120-m11-release-packages.md](0120-m11-release-packages.md) |
| 121 | 2026-12-19 | 入库口径：三区整目录不入库 | accepted | [0121-untracked-zones.md](0121-untracked-zones.md) |
| 122 | 2026-12-19 | 英文化范围与发行契约 | accepted | [0122-english-release-contract.md](0122-english-release-contract.md) |
| 123 | 2026-12-19 | 代码范围：顺带整理 crate 结构 | accepted | [0123-crate-cleanup-scope.md](0123-crate-cleanup-scope.md) |
| 124 | 2026-12-19 | 取消按日进度日志 | accepted | [0124-progress-log-cancelled.md](0124-progress-log-cancelled.md) |
| 125 | 2026-12-19 | 决策记录升级 ADR 目录 | accepted | [0125-adr-directory.md](0125-adr-directory.md) |
| 126 | 2026-12-19 | 文件名全英文与功能区 INDEX | accepted | [0126-english-filenames-index.md](0126-english-filenames-index.md) |
| 127 | 2026-12-19 | 旧用户数据不迁移 | accepted | [0127-legacy-userdata-reuse.md](0127-legacy-userdata-reuse.md) |
| 128 | 2026-12-19 | 存量清理 | accepted | [0128-stock-cleanup.md](0128-stock-cleanup.md) |
| 129 | 2026-12-19 | 不拆 App、不整理长函数 | accepted | [0129-no-app-split.md](0129-no-app-split.md) |
| 130 | 2026-12-19 | crate 基础项四件 | accepted | [0130-crate-basics.md](0130-crate-basics.md) |
| 131 | 2026-12-19 | 纯合成拆出 kz-render | accepted | [0131-kz-render-split.md](0131-kz-render-split.md) |
| 132 | 2026-12-20 | kz-store 的 diy.rs 拆目录模块 | accepted | [0132-diy-module-split.md](0132-diy-module-split.md) |
| 133 | 2026-12-20 | 渲染器 sw 独立成 kz-sw | accepted | [0133-kz-sw-split.md](0133-kz-sw-split.md) |
| 134 | 2026-12-19 | 本机配置不入库 | accepted | [0134-local-machine-config.md](0134-local-machine-config.md) |
| 135 | 2026-12-19 | 入口层预算与文档门禁 | accepted | [0135-doc-budget-gate.md](0135-doc-budget-gate.md) |
| 136 | 2026-12-20 | HTTP 侧白板 PNG 导出放开 | accepted | [0136-board-png-http-export.md](0136-board-png-http-export.md) |
