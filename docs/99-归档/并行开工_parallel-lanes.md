---
状态：✅ 生效中（2026-12-09 起，四线并行开工）
最后更新：2026-12-09
---

# 并行开工 · 分工与军规

> 多会话并行开工的唯一协调文档：谁在做什么、谁能动哪些文件。新会话开工**先读本文档认领线别**，再读对应任务卡。主控入口仍是 plan.md「进行中」区。

## 线别与任务序列

| 线 | 会话 | 第 1 波任务序列 | 文件主权（独占） | 第 2 波预排 |
|---|---|---|---|---|
| **A · M1 UI 主线** | 已在跑（T15 进行中） | T15 → T16 → T91 → T17 → T18 → T19 → T20 → T21 | kz-app 全部界面：`main.rs`、`pages/`、`widgets/`、`style.rs`、`kz-media`、`crates/kz-app/Cargo.toml`（T40 期间 D 线借用） | M1 收口 → T22 |
| **B · 后端与卡组域** | 待开 | T24 → T25 → T30 | `crates/kz-store/` 全部（含 Cargo.toml）、`crates/kz-core/src/deck.rs`（含 deck/ 子目录）、kz-core/tests/ 里 deck 域测试 | T26（main.rs 接线攒到收口）→ T41/T42 |
| **C · 分析引擎移植** | 待开 | T63 → T64 → T65 | `crates/kz-core/src/analysis/`、`tests/analysis_golden.rs`、`tests/fixtures/` | T67 → T68 |
| **D · 验证与选型** | 待开 | T66 → T34 → T53 → T40 | `crates/kz-app/examples/`（试验代码只住这里）、docs/07-验收/ 各自结论文档 | T08（style.rs 步骤与 A 线协调）或待命 |

**共享点**（只许「加一行」式追加，Edit 前重读最新内容）：`kz-core/src/lib.rs`（B 加 `pub mod deck;`、C 加 `pub mod analysis;`）、`kz-core/tests/`（各线测试文件名带任务域前缀，不撞车）。

**禁区（全体）**：

- kz-app 界面文件 = A 线主权，B/C/D 不碰（`examples/` 除外）。
- 公共文档 `plan.md` / `current-state.md` / `05-进度/` / `decisions.md` 只由协调者在波次收口时统一写；各线只写自己的 `docs/07-验收/<任务号>.md`。
- `data/` 只读无例外；外部参照目录（`D:\桌面\卡兹陆\卡牌的概率与期望`、`D:\桌面\破解实验室\Kards-DIY`、旧库）只读、不拷贝、不改动。

## 六条军规

1. **一文件一主人**：同一时刻一个文件只有一条线在改；开工先对照上表认领领土。
2. **共享注册点只追加**：lib.rs 这类共享文件只加自己那一行；Edit 撞车报错就重读最新内容再试。
3. **验证分层**：线内只跑 `cargo nextest run -p <自己的crate>` + `cargo clippy -p <自己的crate>`；全 workspace 门禁由协调者在波次收口统一跑。
4. **公共文档集中写**：见禁区；各线成果以 07-验收 文档为准，收口时协调者汇总更新 plan.md / current-state / 05-进度。
5. **假报错识别**：编译错误落在别人领土的文件 → 多半是邻居的中间态，重跑一次再下结论。
6. **不开 git worktree**：四线共享同一个 `target/`（D 盘 <30G），编译排队属正常现象；试验代码进 `crates/kz-app/examples/`（`cargo check`/`clippy` 默认不编 examples，不污染质量门禁）；试验专用依赖一律进 `[dev-dependencies]`，正式采用哪个等结论报需求方拍板。

## 波次与收口

- **节奏**：每线一次只领一张任务卡，验收逐条贴证据，没实测不标完成；要报需求方的事（新依赖、公式出入、草图）攒清单汇报，不自行决定。
- **第 1 波收口标志**：A 的 T16+T91 落地｜B 的 T30 规则矩阵全绿｜C 的 17 金样全绿｜D 的 T66/T34 结论在案。
- **收口动作（协调者）**：全量 nextest+clippy → 更新 plan.md / current-state / 05-进度 → 需求方手动「卡兹大陆-提交」（message 列本波任务号）。
- **需求方闸门不变**：里程碑收口仍需需求方过目；T63 移植发现公式原件与旧实现出入时攒清单上报（金样是旧实现的输出，不自行取舍）。

## 各线任务书（开新窗口后粘贴对应的一句话即可，细节都在本节）

### B 线 · 后端与卡组域

1. 你是并行开工的 B 线。先读本文档的分工表与六条军规。
2. 任务序列 T24 → T25 → T30，一次只领一张卡；现在领 T24（用户库骨架），任务卡在 `docs/04-计划/里程碑/M3-卡组基础_decks.md`。
3. 领土：`crates/kz-store/` 全部、`kz-core/src/deck.rs`、kz-core/tests/ 的 deck 域测试；`kz-core/src/lib.rs` 只许加 `pub mod deck;` 一行。
4. 验收逐条实测贴证据，写 `docs/07-验收/T24-用户库骨架.md`；验证只跑 `-p kz-store` / `-p kz-core`；T24 的安卓 target check（`cargo check --target aarch64-linux-android -p kz-store`）照任务卡执行。
5. T24 验收过了再领 T25、T30；本波序列做完停下汇报，等第 2 波排程。

### C 线 · 分析引擎移植

1. 你是并行开工的 C 线。先读本文档的分工表与六条军规。
2. 任务序列 T63 → T64 → T65，一次只领一张卡；现在领 T63（基础分布与金样对拍框架），任务卡在 `docs/04-计划/里程碑/M8-数据分析_analysis.md`。
3. 领土：`crates/kz-core/src/analysis/` 全部、`tests/analysis_golden.rs`、`tests/fixtures/`；lib.rs 只许加 `pub mod analysis;` 一行。
4. 上游参照只读不拷贝：`D:\桌面\卡兹陆\卡牌的概率与期望\计算公式\`（4 份 docx + `变量说明.md`，上级 `_readmath.py` 示范抽公式）；旧库 `backend/analysis.py` 与 `tests/fixtures/analysis_golden.json`（17 金样）。
5. 公式原件与旧实现有出入 → 攒清单报需求方，不自行取舍（任务卡明文要求）。
6. 验收写 `docs/07-验收/`，验证只跑 `-p kz-core`；做完 T65 停下汇报。

### D 线 · 验证与选型

1. 你是并行开工的 D 线。先读本文档的分工表与六条军规。
2. 任务序列 T66（图表）→ T34（拖拽）→ T53（无限画布）→ T40（rfd/zip 选型，放本线最后做）；一次只领一张卡；现在领 T66，任务卡在 `docs/04-计划/里程碑/M8-数据分析_analysis.md`（T34/T53 在 M4/M7 文件，T40 在 M5 文件）。
3. 领土：`crates/kz-app/examples/`（试验代码只住这里，不进主程序）、docs/07-验收/ 结论文档；截图取证方式参考 `07-验收/T90-动效基建.md` 的先例。
4. 交付物 = 截图 + 数据（帧率 / 体积增量）+ 结论（自绘还是 egui_plot、内置拖放 API 还是自管、rfd/zip 可用性），写进对应 07-验收 文档；只验证出结论，实现留给后续里程碑。
5. 试验专用依赖进 `[dev-dependencies]`；T40 的 rfd/zip 只动 `crates/kz-app/Cargo.toml`，decisions.md 条目留给协调者收口时落。
6. 做完 T40 停下汇报。

### 给 A 线（正在跑的会话）的附言

> 现在另有 B/C/D 三个会话并行开工，分工与军规见 `docs/04-计划/并行开工_parallel-lanes.md`。你继续按 M1 顺序领卡（T15 → T16 → T91 → …）；kz-app 界面文件主权在你；收尾更新公共文档时只追加自己那条线的状态，不要整篇重写。
