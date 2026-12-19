---
最后核对：2026-12-20
状态：✅ 唯一事实入口（每轮收尾必更新）
---

# 现状一页 · current-state

> 现行事实的唯一入口：做到哪、下一步、关键数字与现行约定。只写「现在成立」的东西；历史叙述在 git 提交历史与任务分册，不在本文。新会话必读 = 本文件 + `docs/INDEX.md`（合计 ≤200 行，预算见 docs/extending.md）。

## 当前阶段

目标 = Rust 全量复刻旧版 9 个页面（决策 #35），规划 11 个里程碑（定义与完成口径见 `plan/roadmap.md`，不入库）。M1–M5 已关闭归档；M6–M10 收口批全部完成，唯一未清项 = 需求方实机过目；M11 发布进行中（v1.0.0 仅本地候选，首次启动 <500 ms 验收未过，T103 干净 Windows 未完成）。横切专项并行：审查修 BUG 轮剩三步、性能专项 P9 待批、仓库重构已完成（2026-12-20，决策 #121–#135）。下一步：M6–M10 实机过目后逐个关闭 → M11 收口（干净系统对照 + T103）。

## 里程碑状态

| 里程碑 | 状态 | 记录位置 |
|---|---|---|
| M1 卡牌库补齐 | ✅ 2026-12-10 收口 6/6 | archive/2026-12-19-restructure/acceptance/m01-card-library/（不入库） |
| M2 首页与外壳收口 | ✅ 2026-12-12 收口 6/6 | archive/2026-12-19-restructure/acceptance/m02-home-shell/（不入库） |
| M3 卡组基础 | ✅ 2026-12-13 收口 7/7（需求方过目） | archive/2026-12-19-restructure/acceptance/m03-deck-basics/（不入库） |
| M4 编辑器 | ✅ 2026-12-14 收口 7/7（需求方过目） | archive/2026-12-19-restructure/acceptance/m04-deck-editor/（不入库） |
| M5 导入导出与卡组图 | ✅ 2026-12-14 收口（游戏内验证 + 产品 28 两项挂账） | archive/2026-12-19-restructure/acceptance/m05-import-export/（不入库） |
| M6 卡组库全功能 | ⏳ 收口批完成，待实机过目（含修订批（二）复验） | plan/tasks/active/m06-deck-library/m06-closeout.md（不入库） |
| M7 测评白板 | ⏳ 收口批完成，待实机过目（含修订批 R1 复验） | plan/tasks/active/m07-board/m07-closeout.md（不入库） |
| M8 数据分析 | ⏳ 收口批完成，待实机过目 | plan/tasks/active/m08-analysis/m08-closeout.md（不入库） |
| M9 DIY 编辑器 | ⏳ 收口批完成，待实机过目（含修订批（三）复验） | plan/tasks/active/m09-diy-editor/m09-closeout.md（不入库） |
| M10 设置与数据安全 | ⏳ 收口批完成，待实机过目 | plan/tasks/active/m10-settings/m10-closeout.md（不入库） |
| M11 发布 | 🔨 进行中 | plan/tasks/active/m11-release/INDEX.md（不入库） |
| 半像素专项（非里程碑） | ✅ 完成（决策 #73/#79，实机复验通过） | —— |
| 可维护性优化轮 A–E（非里程碑） | ✅ 全部收官（决策 #99） | —— |

## 进行中与待过目（只到里程碑级与专项级；一行一册的分册明细在 `plan/INDEX.md`，不入库）

- 待实机过目：M6–M10（清单位置见上表「记录位置」列）。
- M11 发布进行中：106 项复验剩 30 项、首次启动 <500 ms 未过、T103 干净 Windows 未完成（T86–T89、T99–T103）。
- 审查修 BUG 轮：剩 R5b 抽查 / R6 终门禁 / R7 文档同步，等需求方指令。
- 性能专项：P0–P8 已结束，P9 待需求方批准。

## 待需求方拍板（只列条目标题与所在分册；分册均不入库）

| 条目 | 所在分册 |
|---|---|
| M10 实机过目清单 9 条 + 挂账拍板 4 条 | plan/tasks/active/m10-settings/m10-closeout.md「七」 |
| M9 实机过目清单 15 步（含字体缺字五字） | plan/tasks/active/m09-diy-editor/m09-closeout.md「六」 |
| M8 实机过目清单 a–g | plan/tasks/active/m08-analysis/m08-closeout.md「八」 |
| M7 实机过目清单 a–h | plan/tasks/active/m07-board/m07-closeout.md「七」 |
| M6 修订批（二）实机复验 | plan/tasks/active/m06-deck-library/m06-closeout.md「挂账」 |
| 审查修 BUG 轮 R5b / R6 / R7 开工指令 | plan/tasks/active/audit-bugfix-round.md |
| 性能专项 P9 是否继续 | plan/tasks/active/perf-program.md |
| M11 干净系统对照与 T103 交付 | plan/tasks/active/m11-release/t87-startup-recheck.md |
| 55/56 套样例卡组清理（项目完工正式上传时） | 归档 archive/2026-12-19-restructure/progress/2026-12/2026-12-13.md |
| 侧栏滚轮手感 / T94 F11 复验 / M5 游戏内粘贴验证 | 历史挂账，随实机过目轮统一清 |

## 关键数字与事实

- 数据：1745 卡 / 403 关系 / 可构筑 1612（#32/#33：官方卡含预备；老兵、衍生物不可构筑）。
- 卡组规则：39 主卡 + 总部占位 1；盟国必选且 ≠ 主国（#30）。
- 范围（#35–#37）：旧版 9 页全部功能；唯一行为改动 = 违规卡置灰；修订（#39–#44）：动效 M-01–M-18、顶栏全局搜索、卡组库一行 8 列、卡组图四处修订、快捷键可改、两个外部参照目录。
- 设计三层基准（#49）：语言层 YSL 四关键词 + 布局层样机 + 数值层交互源；tokens 唯一落点 `crates/kz-sw/src/style.rs`（#136 自 kz-app 下沉，kz-app 侧 re-export 垫片引用路径不变）。
- 门禁基线（2026-12-20，#136 后）：nextest 705 通过 / 0 失败 / 18 跳过；clippy 0；fmt 0；release exe 12,993,024 B（`cargo build --locked -p kz-app --release` 口径）。
- 体积（2026-12-20 实测，便携包解压后；卡图轻量化专项后的容器口径，决策 #100）：程序主体 ≈124.2 MB（exe 12.99 MB + data 111.2 MB，卡图容器 56.4 MB）。
- 性能（M2 收口口径）：release 首帧 121 ms、稳态私有 74.6 MB、静止零重绘、动画期 151–165 fps、卡图浏览 0.2 s。
- 性能目标缺口（性能专项 P8 交接口径）：端到端 100 ms 冷启动、完整离线包 <50 MB、稳定 144 fps 均未达标；内存尚无量化上限。
- 版本基线（#20）：egui 0.38 / axum 0.8 / utoipa 6 / rusqlite 0.43 / image 0.25。

## 现行约定（全文见对应决策与 docs/gotchas.md）

- 质量目标（#25）体积小 / 运行快 / 方便改 / 易维护 + 程序优化原则（#67，60 fps 硬目标）——新依赖、新资源、新目录、性能实现都要过这一关。
- HTTP 默认关（#21/#28）；启动安全副本等数据安全基线（#22）；`data/` 整目录只读；用户数据目录（开发机 `local/userdata/`，便携版 exe 旁 `userdata/`，安装版 `%LOCALAPPDATA%\Karzsland\userdata/`；旧名 `用户数据_user` 存在则沿用、不迁移 #127）为程序唯一可写区、绝不入库（#29）。
- 上传口径：截图取证、`.idea/`、本机 bat、`data/cards.zip` 不入库只存本地（#51/#52）；agent 任务收尾自动 commit + push（#107）。
- 产物落点唯一指引 = docs/extending.md「加东西放哪」；三区不入库 = plan/ / archive/ / local/，引用只写纯文本路径（#121）；入库路径全英文、功能区根 `INDEX.md` 固定格式（#126）。
- 决策 = `docs/decisions/` ADR 一条一文件、正文写「决策 #N」（必须带放弃方案，#125）；坑 = `docs/gotchas.md` 追加；入口层预算与文档门禁七组（#135）；本机绝对路径不进库、脚本三级取值（#134）；按日进度日志已取消（#124）；发行契约英文（#122）。
- crate 结构 = core / store / api / media / render / sw / app 七件（#123/#130–#132：删 kz-ffi、拆出 kz-render 与 kz-sw、拆分 store 的 diy 模块；#136：白板离屏渲染链与设计 tokens 下沉 kz-sw，kz-api 新增 kz-sw 依赖边；债务清单见 `docs/tech/debt.md`）；渲染性能回归用新旧探针成对交替实测，判据 = 门禁页（cards / decks / diy）P50 帧间隔与 draw_ms 中位数比值 ≤1.05（#133）。
- 书写约定：裸 `#N` 指决策、坑一律写「坑 #N」；引用不入库区（plan/、archive/、local/）只写纯文本路径，不做链接。

## 运行入口

- 日常：桌面快捷方式「卡兹大陆」/ 根目录 `启动卡兹大陆.bat`（本机文件不入库 #51；缺 release 产物自动编译）。
- 上传：桌面快捷方式「卡兹大陆-上传」/ `上传卡兹大陆.bat`；agent 任务收尾同口径自动上传（#107）。
- 开发：`cargo run -p kz-app`；无头接口 `cargo run -p kz-app -- serve`（默认关，#21）。
