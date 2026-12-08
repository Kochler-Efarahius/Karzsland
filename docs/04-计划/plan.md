---
状态：✅ 持续更新
最后更新：2026-12-09
上游来源：docs/03-技术/技术设计_tech-design.md + 01-需求/产品文档_product-spec.md
---

# 执行计划 · plan

## 进行中

（无——S2 收尾完成，等需求方确认后领 T05）

## 已完成

### T01 · 方案定稿（v1→v3.2，egui 全 Rust 路线）
- 完成于：2026-12-09
- 验证方式：决策记录 20 条全部带「放弃方案」；路线图 S0–S5 经需求方逐项确认

### T02 · S0 需求收敛（产品文档 + 决策日志）
- 完成于：2026-12-09
- 验证方式：`01-需求/产品文档_product-spec.md` 状态 ✅；15 条验收标准全部「给定…当…则应…」可点验；4 条待定项全部落决策（#12–#15）

### T03 · S1 技术设计
- 完成于：2026-12-09
- 验证方式：`03-技术/技术设计_tech-design.md` 落盘并**经需求方技术验收通过（转 ✅）**；依赖版本 cargo info 实查（决策 #17–#20）；外部契约用「宇 宙 苏」实样核实

### T04 · S2 框架落地（本次会话）
- 完成于：2026-12-09
- 验证方式：见 `05-进度/2026-12-09.md`（crate 重命名后 cargo check 绿 + GUI 桩可运行；数据迁移校验 1745/403/1762；个人数据零残留）

## 未开始（按「最快验证主流程」排序）

### T05 · kz-core 数据加载 + 基线测试（S3 第一步）
- 目标：Card/关系 serde 模型 + 国家→默认总部名占位映射（决策 #30，无 HQ 实体）+ jsonl 内存加载（from_reader）+ 索引；基线断言 1745/403/1656
- 涉及：`crates/kz-core/src/`（model/loader/index）、`crates/kz-core/tests/`
- 依赖：T04
- 完成标志：`cargo nextest run` 全绿，含基线断言与 cards.jsonl 抽样卡字段快照
- 验收动作：cargo run 一个小 demo bin 打印加载耗时与计数

### T06 · /api/v1 骨架（可选通道，非骨架）
- 目标：axum + health + cards 列表（utoipa 派生契约），serve 模式可跑
- 涉及：`crates/kz-api/src/`、`docs/03-技术/接口契约_api-contract.md`
- 依赖：T05
- 完成标志：`karzsland serve` 后按契约文档 curl health/cards 返回 200 与正确计数；接口默认关的约束不破坏

### T07 · egui 壳 + 卡牌网格 spike（ysl 设计语言首个落点）
- 目标：eframe 窗口 + 顶栏三入口 + 卡牌库网格（灰底瓦片）+ 全套筛选 UI 骨架 + 集中式 style.rs
- 涉及：`crates/kz-app/src/`（main/style/pages/cards）
- 依赖：T05
- 完成标志：双击（cargo run）≈半秒内看到真卡网格；内存/启动实测数字记录到 07-验收
- 验收动作：对照设计契约四关键词（黑白灰/直角/无阴影/下划线输入）截图自查

### T08 · 字体子集脚本 + 子集生成
- 目标：脚本_scripts/subset-fonts.py（pyftsubset，按 data/官方导出_official/cards.jsonl 字符集 + ASCII + 常用标点）生成 assets/fonts/ 子集
- 涉及：`脚本_scripts/`、`assets/fonts/`
- 依赖：T04（数据已就位即可跑）
- 完成标志：子集 ≤4MB/字重；加载子集后界面无豆腐块（含全部卡名渲染抽查）

### T09 · 卡组存储 + 规则引擎 + golden（S4 起点）
- 目标：用户库三表 + 迁移机制 + 卡组规则（39 主卡/盟国必选非主国/同名/盟国≤12 无金卡/总部占位）+ `%%` 与文本卡表编解码
- 涉及：`crates/kz-store/src/`、`crates/kz-core/src/`（rules/deckcode）、golden 测试
- 依赖：T05
- 完成标志：golden 往返测试过「宇 宙 苏」实样；规则矩阵（含违规置灰判定）全绿

### T10 · 编辑器 UI（三栏 + 拖拽 + 置灰）
- 涉及：`crates/kz-app/src/pages/deck_editor.rs` 等；依赖 T07/T09
- 完成标志：产品文档验收 6–8、11 可点验

### T11 · 导入导出（%% 代码 + 文本卡表）
- 涉及：kz-core 编解码 + kz-app 导入导出界面；依赖 T09
- 完成标志：验收 9–10 可点验（含「宇 宙 苏」实样往返）

### T12 · 设置页 + 数据安全基线实现
- 涉及：kz-store 备份/恢复逻辑 + 设置 UI；依赖 T09
- 完成标志：启动滚动副本 ×3 实测；损坏 user.db 后启动自动恢复实测；验收 12 可点验

### T13 · S5 打包 + GitHub 首推
- 涉及：release 构建、CI workflow、同步闸门脚本
- 完成标志：单 exe 双击可用；仓库首推成功；CI 全绿
- 依赖：T05–T12 全部 + 决策 #11（推送目标）落定

## 待定 / 阻塞

- GitHub 推送目标：用现有空仓 Karzsland 还是另建新仓——需求方 S5 前定（决策 #11）
