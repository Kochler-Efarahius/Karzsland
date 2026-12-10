---
状态：✅（2026-12-10，全部条目实测）
最后更新：2026-12-10
上游来源：M1 任务卡 T18 + 产品文档 §3.3 / 验收 14 + 设计对照 C2 + 动效规范 M-08
---

# T18 · 模式三态与 DIY 卡只读模型 · 验收记录

## 实现口径（不写死、面向未来）

- **kz-core/src/diy.rs（新）**：
  - `DiyCard` 只读模型——字段集 = 任务卡口径（照旧库 diy_cards 导出结构）：名称、国家、费用、行动费、攻防、稀有度、类型、系列、正文、关键词、16 位码、缩略图路径、版式字段（`serde_json::Value` 原样收存不解释，兼容 M9 版式演进）。M9 前只有模型、无数据源（任务卡「先只放模型」）。
  - `CardEntry<'a>` 统一「卡片视图」类型（官方卡或 DIY 卡，零拷贝借引用）+ 访问器（id / name / nation / cost / attack / defense / rarity / series / card_type / image / pool_marker / status_key / pool_key）。卡牌库、全局搜索、首页检索的条目域逻辑都走它。
- **kz-core/src/filter.rs**：`matches_entry` / `passes_entry_excluding`（官方走既有判定；DIY 同维度口径——没有的维度键为空串，反选语义天然成立）、`search_matches_entry`（官方三路；DIY 名称/正文，M9 导出定稿后随其扩）、`sort_entry_hits`（官方+DIY 合并命中排序，口径同 sort_hits）；`CategoryFilter::matches_type` 重构共用。lib.rs 只追加 `pub mod diy;` + 导出（共享点纪律）。
- **数据源抽象（任务卡步骤 2）**：`diy: Vec<DiyCard>` 放 **App 聚合层**（main.rs），`CardsPage::show(ui, data, diy, media)` 作参数传入——不挂在 CardsPage 上，避免页内自借冲突；M9 由 kz-store 填充 `App.diy` 即全线生效。`entries()` 按模式合成（官方 / 官方+DIY / DIY），facet / 命中数 / 排序 / 渲染全部条目域化。
- **C2 模式三态**：「官方」「混合」「DIY」三枚 pill，位于视图行下方、与视图之间留空（设计对照 C2）；切换触发 M-08 内容区淡入（同 `content_switched_at` 一条手动插值，坑 #19 对策）。
- **DIY 空态（任务卡步骤 3 / 产品文档 14）**：DIY 模式且库空 → 「DIY 库为空」+ 说明 + 「去 DIY 编辑器」按钮 → `requested_page = Some(Page::Diy)`，main.rs 每帧取走并 `Route::switch_to`（页内跳转请求通道，后续「查看 / 加入卡组」同款复用）。
- **顶栏计数跟随模式**：`hit_count(data, diy)` + `mode_label()`（「N 张 · 官方 / 混合 / DIY」，X4 收起态计数）。
- kz-app 新增 `[dev-dependencies] serde_json`（测试合成 DiyCard 用，仅测试构建不进产物——决策 #25）。

## 验证（实际输出）

- `cargo nextest run -p kz-core` → **24/24**（+3 新：`card_entry_diy_dims_match_official_semantics`（DIY 在 现役/三池/关系 不命中所选、反选保留、官方条目与旧判定全量等价）、`sort_entry_hits_mixed_official_and_diy`（合并排序，相对位置断言——官方卡名有「10.5cm…」数字开头，绝对首位断言会翻车，测试措辞 lesson）、`pool_marker_follows_category`（全量 1745 核对：老兵 44 / 衍生物 89 标记齐，官方本体无标记））；`-p kz-app` → **4/4**（+1 新：`mode_hit_counts_match_product_spec`——官方 1745 / 混合 1746 / DIY 1（合成 DIY 卡证明数据源真合并）+ DIY 搜索命中 + 三池不含 DIY）；`cargo clippy -p kz-app -p kz-core` 零警告（kz-media 2 条既有留波次收口）；fmt 完成。
- 实机（debug build → 杀旧实例 → 新实例，窗口 (100,60) 1440×900 物理 px，每批点击前 rect 校验）：
  - C2 三枚按钮 + 官方选中黑底 + 与视图留空：`shots/32`（列表视图同屏可见）与网格定位帧
  - **官方模式 1,745 张命中**：`shots/32` 侧栏「1,745 张命中」
  - **DIY 模式空态**：`shots/35-diy-empty.png`——「DIY」黑底、「DIY 库为空」+ 说明 + 「去 DIY 编辑器」、**0 张命中**、facet 全组归零（步兵 0 / 坦克 0…，计数跟模式走）
  - **去 DIY 编辑器跳转**：`shots/36-jump-diy.png`——导航「DIY 编辑器」加粗带底线 + 建设中占位页（requested_page 通道闭环）
  - **混合模式 1,745 张命中**：`shots/37-mode-mixed.png`——「混合」黑底、命中数回满 1,745（空 DIY 库 = 官方全量）、facet 回满（步兵 573 / 坦克 146…）
  - 产品文档 14 ✓、任务卡验收「三个模式命中数正确（官方 1745、DIY 0）」✓、M-08 模式切换淡入机制实装（同视图切换一条路径，<1s 免连续帧——决策 #48）
- 过程坑：补拍时点击落在已切走的占位页（导航状态没先回卡牌库）——同坐标二次连拍前先看上一帧再定坐标；已知坑 #20（build 前杀实例）再次执行到位。

## 挂账

- DIY 真实数据源（列表非空）随 M9（T72 起）——届时 `App.diy` 填充即全链生效，无需再改页面。
- 详情面板按 `data.card(&id)` 查官方索引——DIY 卡选中后的详情渲染（缩略图路径 / 16 位码 / 版式）随 M9 升级为条目域。
- 全局搜索（T91）目前只搜官方域；DIY 卡进全局搜索随 M9 数据源一并接线。
- 列表形式（舒展 / 紧凑）与视图 / 模式的持久化随 T26（设置存取）；设置页「卡牌排列 列表 形式」选项随 T82（产品文档 §3.10 已落口径）。
