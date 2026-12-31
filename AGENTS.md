# AGENTS.md · 卡兹大陆（Karzsland）

> KARDS 卡牌的本地全中文工作台：Rust 复刻旧版 9 页面（决策 #35），egui 桌面应用，运行时零外网；非官方粉丝项目。目录树见 `docs/_INDEX.md`，架构见 `docs/tech.md`，高频坑全文见 `docs/gotchas.md`，本文不重复。

## Commands

| 目的 | 命令 |
|---|---|
| 编译检查／测试 | `cargo check`；测试一律 `cargo nextest run`（`cargo test` 并行快照会 wgpu 崩） |
| 快照重生成 | `UPDATE_SNAPSHOTS=1 cargo nextest run -p kz-app --test snapshots`（新黄金图必须人眼看图） |
| 跑界面／lint | `cargo run -p kz-app`；`cargo clippy --workspace`／`cargo fmt`；serve 无头模式默认关（决策 #21） |
| 提交前校验 | ① `python tools/check/check_repo.py` ② `powershell -NoProfile -ExecutionPolicy Bypass -File tools/check/check_sync.ps1`（两道都过才提交） |
| 发行包 | 双击 `tools/release/build-release.cmd`（或 `pwsh -File tools/release/release.ps1 -NoOpen`） |

本机内存紧张：`CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0`，同时只跑一个 cargo，输出重定向不接管道。

## Conventions

- 三区不入库：`plan/`、`archive/`（只读）、`local/`；引用它们只写纯文本路径。
- `data/` 整目录只读（卡图文件名＝卡 ID 禁改名）；唯一可写区＝用户数据目录（开发 `local/userdata/`、便携版 exe 旁、安装版 `%LOCALAPPDATA%\Karzsland\userdata`，旧名存在则沿用 #29）；user.db 结构变更走迁移。
- 设计 tokens 唯一落点 `crates/kz-sw/src/style.rs`（#34/#49）；违规卡＝置灰禁用非弹窗；错误处理库 thiserror／应用 anyhow，生产禁 unwrap；依赖方向见 docs/tech.md §2，禁反向与横向。
- 新依赖／资源／目录／性能实现先过质量关（#25 体积小／快／易改／易维护＋#67 60fps）；HTTP 默认关（#21）；发行契约英文、包内零中文目录段（#122）。
- 收尾：过两道校验 → 按文件精确 add（**禁 `git add -A`**，会卷入别的会话在写文件）→ commit＋`git push origin main`（#107）；改了 `.rs`/`Cargo.toml` 先 `cargo check --workspace --all-targets`；不入库红线＝用户数据目录、截图取证、本机 bat、`data/cards.zip`（#51/#52）。
- 入库文档零本机路径／盘符／用户名（需要时写「见本机路径表 `paths.<键>`」）；脚本取值三级＝参数→环境变量→`local/machine.json`（#134）；入库路径全英文小写；每个功能区根一份 INDEX.md，固定格式＝一句话用途→结构图→简要说明（#126）。
- 决策＝`docs/decisions.md` 通览表只增不删（作废标 superseded）；新坑追加 `docs/gotchas.md`；按日进度日志已取消（#124），收尾＝更新分册 status＋`docs/process.md` 心跳三行＋changelog Unreleased 一行。
- 行为纪律：不顺手重构、不升级依赖；文档与代码不一致先报告；注释／验收文档写的行为不一定是实现（坑 #41）；扩大范围先停下确认。

## 路由与多智能体

- 路由详表 `docs/_INDEX.md`；新会话开工＝docs/_INDEX.md → docs/process.md → plan/INDEX.md「进行中与待过目」；发布打包另见 tools/INDEX.md＋决策 #119。
- 主会话只规划／汇总／文档同步／git，执行派子智能体；任务书点名可读白名单，明令跳过 `archive/` 与 `local/`；子代理不直接拍板，回主会话汇总；构建测试类任务串行（并行 cargo 争 target 锁与内存）。
