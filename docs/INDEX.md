---
最后核对：2026-12-18
状态：✅ 维护中
---

# docs/ · 文档总索引与写入路由

> 给 AI 与人共用的文档目录。**新会话开工只读 3 个文件**（见下），不要全库通读。

## 上下文入口（读取顺序）

1. `AGENTS.md`（仓库根，≤60 行说明书）
2. `current-state.md`（现状一页——AI 唯一事实入口）
3. `plan/INDEX.md` 的「进行中」区（领任务；任务分册在 `plan/tasks/active/`，均不入库）

## 写入路由表（agent 产物落点，唯一指引，决策 #51）

| 产物 | 落点 | 入库？ |
|---|---|---|
| 代码 | `crates/<对应 crate>/src/` | ✅ |
| 验收文档 | `plan/tasks/active/<mxx-英文名>/tXX-*.md` | ❌ 仅本地（不入库） |
| **截图 / 动效帧取证** | `07-验收/shots/`、`07-验收/anim-lab/`（编号系列）或随验收文档放同目录 | ❌ 仅本地（已 gitignore，禁 `git add`） |
| 进度日志 | 按日流水已取消（方案 v1）：现行状态写 `current-state.md` + 任务分册 status 字段；历史日志在 `archive/2026-12-19-restructure/progress/` | ❌ |
| 任务卡 | `plan/tasks/active/<mxx-英文名>/`（INDEX.md + tXX-*.md） | ❌ 仅本地（不入库） |
| 决策 | `docs/decisions/` 目录（`INDEX.md` 为索引；查某条决策 = 按编号打开单个文件；新增 = 复制最大编号加一，必须带放弃方案） | ✅ |
| 新坑 | `docs/gotchas.md` 追加 | ✅ |
| 现状 | `current-state.md` 每轮收尾同步 | ✅ |
| 运行期产物 / 用户数据 | `用户数据_user/` | ❌ 绝不入库（决策 #29） |
| 工具脚本 | `tools/<分类>/` | ✅ |

结构约定：固定路径（`current-state.md`、`plan/INDEX.md`、`decisions/`、`已知坑` 等被 AGENTS.md 点名的文件）不挪位置；每个目录点开只看到一个 `README.md` 当索引，其余内容进分类子文件夹。

## 状态表

2026-12-18 T87 首次启动延迟调查（`plan/tasks/active/m11-release/t87-startup-recheck.md`，不入库）补充进程创建时间、提前退出对照及文件占用证据。

2026-12-18 T87 启动优化与复测（`plan/tasks/active/m11-release/t87-startup-recheck.md`）记录两种运行目录、新旧版交替和全新用户库对照。新路径首启仍超过 500 ms。

2026-12-18 本轮启动与发行体积方案（`plan/tasks/active/m11-release/INDEX.md`）仅含启动、无损缩减与成品复验。双包各 < 100 MB，50 MB 延后。

2026-12-18 T87 性能规划基线（`plan/tasks/active/m11-release/t87-perf-plan-baseline.md`）汇总首次启动分段、滚动长帧分布、内存及发行包组成。

2026-12-18 M11 换会话入口 · T88/T89 证据及剩余工作（`plan/tasks/active/m11-release/t88-t89-acceptance-handover.md`）。v1.0.0 本地候选包（`plan/tasks/active/m11-release/t99-dual-candidate-builds.md`）已生成，仍在验证，未公开发行。

2026-12-17 Karzsland Windows 交付（`plan/tasks/active/m11-release/INDEX.md`）已加入 M11（T99–T103，决策 #119）。安装版、绿色便携版、300 ms 启动页和开发者「生成发行包」均待实施。

2026-12-17 组内选牌与界面修订（`plan/tasks/active/m08-analysis/t67-group-select-ui-revision.md`）　数据分析点卡组进入完整卡表，点击卡牌切换目标。白板取消右栏，两页左栏与卡牌库同宽。DIY 校准字位，放大图说明与今日一卡共用。

2026-12-17 首页与卡组网格微调 V1（`plan/tasks/active/m02-home-shell/t22-home-deck-grid-tuning.md`）对照方案 A、三档窗口截图与滚动抽测，见当日进度（`archive/2026-12-19-restructure/progress/2026-12/2026-12-17.md`，不入库）。

2026-12-17　性能专项交接 P0–P8（`plan/tasks/active/m02-home-shell/perf-handover-p0-p8.md`）已归档，含四项目标、九份阶段报告、复测命令及未解决问题。P9 未启动。

| 文件/目录 | 管什么 | 状态 |
|---|---|---|
| `current-state.md` | 现状一页（做到哪、下一步） | ✅ 每轮收尾更新 |
| `spec/` + `decisions/` | 产品规格 + 决策日志（一条决策一个文件） | ✅ 只追加；最新决策编号看 `decisions/INDEX.md` 通览表尾（指针化 2026-12-14：状态列不再写会过期的进度） |
| `tech/` | 技术设计 + 架构手册 + 接口契约 | ✅ 全文已确认（#45）；接口契约随里程碑追加（册数见文件头） |
| `plan/`（不入库） | 规划过程稿：任务分册 + 路线图 | ✅ 11 个里程碑；当前任务唯一入口 = plan/INDEX.md「进行中」区 |
| `archive/…/progress/`（不入库） | 历史按日进度记录（已取消流水，只读归档） | 📝 交接时才需要 |
| `plan/tasks/active/` + `archive/…/acceptance/`（不入库） | 功能验收记录（进行中在 active，M1–M5 已归档；截图仅本地） | ✅ 随里程碑收口建档 |
| `design/`、`reference/`、`gotchas.md` | 设计对照_方案A / 动效规范 / 已知坑 / 旧版对照 | ✅ 只追加（坑编号看文件尾） |
| `archive/`（不入库） | 废弃与过程文档（只移不删，批次登记见 archive/INDEX.md） | 📝 份数看目录 |

## 不需要读的

- `archive/`（历史废弃与过程存档，不入库）
- `archive/…/progress/` 非最新一份（历史记录，交接时才需要）
- `spec/` 全文（做任务时按需查「验收标准」一节即可）
