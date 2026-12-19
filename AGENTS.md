# AGENTS.md · 卡兹大陆（Karzsland）

> 卡兹大陆 = KARDS 卡牌的本地全中文工作台：Rust 全量复刻旧版 9 个页面（决策 #35），egui 桌面应用，运行时零外网。非官方粉丝项目，与 1939 Games 无关。
> 本文件结构：Commands（精确命令）/ Conventions（红线与约定）/ Gotchas（高频坑前 10 条）/ 文档路由表 / 多智能体分工。目录树见 `docs/_INDEX.md`，架构见 `docs/tech.md`，本文不重复。

## Commands

| 目的 | 命令 |
|---|---|
| 编译检查 | `cargo check` |
| 测试 | `cargo nextest run`（快照一律走 nextest；`cargo test` 并行快照会 wgpu 崩，坑 #57） |
| 快照重生成 | `UPDATE_SNAPSHOTS=1 cargo nextest run -p kz-app --test snapshots`（新黄金图入库前必须人眼看图，坑 #78） |
| 跑界面 | `cargo run -p kz-app` |
| 无头接口（可选） | `cargo run -p kz-app -- serve`（默认关，决策 #21） |
| lint / 格式 | `cargo clippy --workspace` / `cargo fmt` |
| 提交前校验 ① | `python tools/check/check_repo.py`（预算 / 断链 / 锚点 / 占位符 / 命名 / 骨架 / 决策通览表；失败退出码 1。只看不拦用 `--report`） |
| 提交前校验 ② | `powershell -NoProfile -ExecutionPolicy Bypass -File tools/check/check_sync.ps1`（隐私 / 体积 / 密钥 / 本机路径） |
| 生成发行包 | 双击 `tools/release/build-release.cmd`（或 `pwsh -NoProfile -File tools/release/release.ps1 -NoOpen`） |

本机内存紧张时：设 `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0`，同一时间只跑一个 cargo，输出重定向不接管道（坑 #133）；D 盘剩余 <30G 跑 `cargo clean`。

## Conventions

- 三区不入库（#121）：`plan/`（规划过程稿）、`archive/`（只读归档）、`local/`（本机数据与产物）不进 git；入库文档引用它们只写纯文本路径，不做链接。
- 只读区与可写区：`data/` 整目录只读无例外（卡图文件名 = 卡 ID 禁改名）；程序唯一可写区 = 用户数据目录（开发机 = `local/userdata/`，便携版 = exe 旁 `userdata/`，安装版 = `%LOCALAPPDATA%\Karzsland\userdata/`；旧名 `用户数据_user` 存在则沿用，决策 #29）；user.db 结构变更必须走迁移。
- 设计语言 = 方案 A 实物（黑白灰），tokens 唯一落点 `crates/kz-sw/src/style.rs`（决策 #34/#49；#136 起本体下沉 kz-sw，kz-app 侧为 re-export 垫片）；违规卡 = 置灰禁用，非弹窗。
- 错误处理：库 thiserror / 应用 anyhow；生产路径禁 unwrap；crate 依赖方向见 `docs/tech.md` §2，禁止反向依赖与横向依赖。
- 新 crate / 新依赖先说明理由——质量目标（决策 #25）体积小 / 运行快 / 方便改 / 易维护 + 优化原则（决策 #67，60 fps 硬目标），新依赖、新资源、新目录、性能实现都要过这一关。
- HTTP 默认关（决策 #21）：默认不监听任何端口；serve 只显式开启。
- 发行契约英文（#122）：`data/official/`、`data/ai-index/` 等目录名是程序消费路径保持英文；发行包零中文目录段，安装默认目录算法见 #122。
- 提交与上传：agent 任务收尾自动 commit + `git push origin main`（决策 #107）；按文件精确 add（禁 `git add -A`），先过两道校验；改了 `.rs` / `Cargo.toml` 提交前必须 `cargo check --workspace --all-targets`；exe 字节数统一按 `cargo build --locked -p kz-app --release` 口径记录；不入库红线 = 用户数据目录（`userdata/`，旧名 `用户数据_user`）、截图取证、本机 bat、`data/cards.zip`（决策 #51/#52/#29）。
- 入库文档不出现本机绝对路径 / 盘符 / 用户名，需要时写「（路径见本机路径表 `paths.<键>`）」；脚本取值三级 = 命令行参数 → 环境变量 → `local/machine.json`（决策 #134，键目见本机 `local/machine.md`）。
- 入库路径全英文小写（校验① naming 门禁）；每个功能区根一份 `INDEX.md`，固定格式 = 一句话用途 → 结构图 → 简要说明（#126）。
- 入口层预算（#135）：AGENTS.md ≤120 行；单份现行文档 <200 行；新会话必读（`docs/_INDEX.md` + `docs/process.md`）合计 ≤200 行；超预算先瘦身，不放宽上限。文档结构以 `docs/spec/new-project-workflow.md` 为准（决策 #137）。
- 决策 = `docs/decisions.md` 通览表一行一条、只增不删（作废标 superseded；#137 合并 #125 的目录制），正文引用写「决策 #N」；新坑追加 `docs/gotchas.md` 对应主题节。
- 按日进度日志已取消（#124）：收尾 = 更新任务分册 status、`docs/process.md` 心跳三行、`docs/changelog.md` Unreleased 记一行，提交信息即流水。

## Gotchas（纠正过两次以上的事，前 10 条；全文按主题分节见 `docs/gotchas.md`）

1. `cargo check` ≠ `cargo build`——实机验证先 build，杀掉全部旧实例再启动（坑 #20）。
2. 快照测试一律 nextest；显示出来的时间戳注入固定值，防 UTC 跨午夜 diff（坑 #48/#74）。
3. UI 新字符先核字体子集 cmap，落码后必跑 `tools/data/subset_fonts.py`（坑 #73/#103）；1px 线一律走 `pixel::` 入口（坑 #47）。
4. `.bat` 纯 ASCII；入库 `.ps1` 含中文必须带 UTF-8 BOM；PS 脚本开头设 UTF8 输出编码（坑 #17/#125/#126）。
5. 性能对比必须成对交替实测：新旧探针同时段交替各 ≥3 完整场景——单次测量噪声 46–62%，绝对数字对比判不了门禁（决策 #133）。
6. 等纹理就绪用只读 `icon_loaded` / `icon_len`，`icon_keys_with_prefix` 含 pending 会假阳性（坑 #53/#72）。
7. 注释 / 验收文档里写的行为不一定是实现——先报告再动，不顺手改（坑 #41）。
8. `git add -A` 会卷入别的会话的在写文件——按文件精确 add，提交前 `git diff --cached --name-only` 过一遍（坑 #129）。
9. 探针构建的 exe 旁必须放 `assets/`（坑 #137）；编辑已有文件保持原行尾——混行尾能造出整文件假 diff（坑 #8，曾致 452 行假改动）。
10. 不顺手重构、不升级依赖；文档与代码不一致先报告；扩大范围先停下确认（坑 #41）。

## 文档路由表（详表在 `docs/_INDEX.md`）

| 任务 | 读 |
|---|---|
| 新会话开工 | docs/_INDEX.md → docs/process.md → plan/INDEX.md「进行中与待过目」（不入库） |
| 改界面 | docs/ui-baseline.md（逐行打勾）+ docs/motion-spec.md（按编号） |
| 加 / 改规则或数据字段 | docs/spec/product-spec.md 对应节 + docs/gotchas.md「数据与存储」 |
| 动用户库 / 改接口 | docs/tech.md（用户库要点）/ docs/api-contract.md（先改契约） |
| 拆 App / 长函数等结构性债务 | docs/debt.md（现状与拆法草案）+ 决策 #129 |
| 排期 / 里程碑状态 | docs/roadmap.md + docs/process.md 心跳三行 |
| 发布打包 | tools/INDEX.md「release/」+ 决策 #119 |
| 查决策 / 排错 | docs/decisions.md 通览表 / docs/gotchas.md 主题节 |
| 加文档、建文件 | docs/extending.md（落点 / 命名 / 预算 / 收尾清单） |
| 开发流程 / 新建项目规范 | docs/spec/new-project-workflow.md（外部规范原文照录；与 AGENTS.md 冲突时以 AGENTS.md 为准） |

## 多智能体分工

- 主会话只做规划、汇总、文档同步与 git 操作；执行类工作派子智能体。
- 任务书必须点名可读文件白名单；明令跳过 `archive/` 与 `local/`（只读归档与个人数据）；性能测量期间不并行跑 cargo。
- 子智能体不直接向需求方请求或拍板——需要拍板的事项回主会话汇总。
- 竞争构建与测试的任务串行（并行 cargo 争 target 锁与内存，坑 #116/#133）。

