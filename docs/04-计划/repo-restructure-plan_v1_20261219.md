---
最后核对：2026-12-19
状态：📝 规划稿 · 12 项拍板已批 · 待需求方一句「开始执行」后由子智能体分批实施
---

# 卡兹大陆仓库重构方案 v1

> 一句话用途：把仓库从「中文数字编号 + 中英混合」的结构，整体重构为《AI 协作仓库架构规范 v1》的骨架——全英文目录与文件名、`plan/` `archive/` `local/` 三区不入库、入口层受预算脚本约束——并顺带完成发行契约英文化与 crate 结构整理。
> 本文件结构：一、项目结构图 ／ 二、各功能区结构图 ／ 三、各功能区说明 ／ 四、旧→新迁移对照 ／ 五、crate 结构整理 ／ 六、执行批次与门禁 ／ 七、已拍板的决策 ／ 八、风险与回退 ／ 九、留给后续会话的现状说明 ／ 十、需求方操作变化清单。

## 一、项目结构图

### 重构前（顶层 24 项，四种命名风格并存）

```
卡兹大陆/
├── README.md  AGENTS.md  LICENSE  Cargo.toml  Cargo.lock
├── .gitignore  .gitattributes  .config/  .github/
├── 启动卡兹大陆.bat  上传卡兹大陆.bat            本机入口，不入库
├── crates/             6 个 crate，约 6.3 万行源码
├── data/               官方数据；根目录英文，内部中英混合
├── docs/               01-需求 … 99-归档；148 份 md 入库，另有 193 MB 不入库截图
├── 脚本_scripts/        工具脚本，子目录中英混合
├── 资料_reference/      1,840 份参考资料，入库
├── 客户端_clients/      两个占位 README
├── 用户数据_user/       程序可写区 + 开发期实验产物，1.4 GB
├── 发行产物/           9 版候选包，2.1 GB
└── target/             53 GB，含约 70 个手工目录
```

### 重构后

```
卡兹大陆/                         仓库根 = 工作区，只留现行有效内容
├── README.md                     人类入口：是什么 → 下载安装 → 从源码构建 → 文档入口
├── AGENTS.md                     智能体入口（≤120 行）：Commands / Conventions / Gotchas / 文档路由
├── LICENSE                       MIT
├── Cargo.toml  Cargo.lock        workspace 根
├── .gitignore                    三区：规划稿 / 归档 / 个人数据
├── .gitattributes
├── .config/nextest.toml          快照测试互斥配置
├── .github/workflows/check.yml   CI 复查
│
├── docs/          入库   现行文档，唯一事实源
├── plan/          不入库 规划过程稿：任务分册、路线图、协作流程、调研
├── archive/       不入库 统一归档，只读；按批次登记
├── local/         不入库 个人数据：开发机用户数据、截图、发行产物、本机路径表
├── crates/        入库   Rust workspace（8 个 crate）
├── clients/       入库   移动壳占位说明
├── data/          入库   官方只读数据，运行必需，全英文
├── tools/         入库   开发脚本：校验、发行、数据、性能、git
│
└── 启动卡兹大陆.bat  上传卡兹大陆.bat   本机入口，不入库，文件名不改
```

三类目录的边界：

| 类别 | 目录 | 入库 | agent 开工时 |
|---|---|---|---|
| 现行内容 | `docs/` `crates/` `clients/` `data/` `tools/` | 是 | 正常读 |
| 规划过程稿 | `plan/` | 否 | 读 `INDEX.md` 与命中的任务分册 |
| 归档 | `archive/` | 否 | 一律跳过，点名追溯才进 |
| 个人数据 | `local/` | 否 | 只在取证、跑发行包时进 |

## 二、各功能区结构图

### 2.1 `docs/` · 现行文档

```
docs/
├── INDEX.md                  中文索引：结构图 + 「做什么任务读什么」分流表
├── current-state.md          现状一页（≤25 KB）
├── extending.md              扩展规范：加东西放哪 / 命名 / 预算 / 归档判定
├── gotchas.md                已知坑 124 条，按主题分节
├── decisions/                决策记录（ADR，一条一文件）
│   ├── INDEX.md              一行一条：编号 / 日期 / 标题 / 状态
│   ├── 0001-….md
│   ├── …
│   └── 0120-….md
├── spec/
│   └── product-spec.md       产品文档
├── design/
│   ├── ui-baseline.md        设计对照 · 方案 A（界面任务逐行打勾的基准）
│   └── motion-spec.md        动效规范
├── tech/
│   ├── architecture.md       架构手册（依赖图、crate 职责）
│   ├── tech-design.md        技术设计
│   ├── api-contract.md       接口契约
│   └── debt.md               已知债务与现状，留给后续会话接手
└── reference/                第三级参考材料，按需读
    ├── INDEX.md
    ├── legacy-map.md         旧版对照
    ├── ai-index/             AI 索引资料（9 件）
    └── cards-md/             卡牌 md 知识库（国别目录保持中文原名，内容例外）
```

### 2.2 `plan/` · 规划过程稿（不入库）

```
plan/
├── INDEX.md                  中文索引：结构图 + 里程碑总览 + 进行中任务一行一条
├── roadmap.md                路线图：里程碑定义、完成定义
├── roadmap-v2.md             2.0 版本规划（未排期）
├── process.md                协作流程：轮次节奏、提交格式、收尾清单、子智能体分工
├── tasks/
│   ├── active/               未完成：status = active 或 pending-review
│   │   ├── m06-deck-library/     待需求方实机过目
│   │   ├── m07-board/            待实机过目
│   │   ├── m08-analysis/         待实机过目
│   │   ├── m09-diy-editor/       待实机过目
│   │   ├── m10-settings/         待实机过目
│   │   └── m11-release/          进行中
│   └── completed/             已完成，里程碑收口后整体移 archive/
├── research/
│   └── INDEX.md              调研索引
└── tools/                    规划用小工具
```

每个任务分册的固定结构：

```
---
id: T87
milestone: M11
status: active          # active / pending-review / done
updated: 2026-12-18
---
# T87 启动与静置复测
一句话用途
目标与完成定义 ／ 验收标准 ／ 证据与实测输出 ／ 待需求方过目 ／ 交接
```

### 2.3 `archive/` · 统一归档（不入库、只读）

```
archive/
├── INDEX.md                          批次登记：日期 / 内容 / 原路径 / 原因
└── 2026-12-19-restructure/           本次重构迁入的批次
    ├── progress/                     原按日进度日志（10 篇）
    ├── acceptance/                   已关闭里程碑 M1–M5 的任务卡与验收文档
    ├── legacy-docs/                  原 99-归档（6 份）、代码质量分析报告
    ├── scripts/                      一次性取证与实验脚本（8 个）
    └── lab/                          开发期实验产物（原 dev/ 下 30 个目录，约 1.4 GB）
```

### 2.4 `local/` · 个人数据（不入库）

```
local/
├── INDEX.md                  中文索引
├── machine.md                本机路径表：旧库位置、工具路径、参照物路径
├── userdata/                 开发机用户数据（原 用户数据_user/ 的程序数据）
│   ├── user.db  state.json
│   ├── logs/  cache/  backups/  images/  diy/
│   └── dev/shots/            程序取证钩子的落点
├── shots/                    验收截图与动效帧
│   ├── m02/ … m11/
│   └── anim-lab/
└── dist/                     最近一版发行产物（Setup.exe / Portable.zip / SHA256.txt）
```

### 2.5 `crates/` · Rust workspace

```
crates/
├── INDEX.md                  中文索引：8 个 crate 各管什么、依赖方向
├── kz-core/                  领域规则、编解码、分析引擎；纯函数零 IO        ≈9,400 行
├── kz-store/                 用户库 SQLite、迁移、备份、DIY 落盘            ≈6,000 行
│   └── src/diy/              diy.rs 拆成 CRUD / 文件落盘 / zip 导入导出
├── kz-render/      新        离屏合成：卡组图、DIY 卡面；零 egui、零 kz 依赖  ≈4,100 行
├── kz-media/                 egui 纹理池、worker 池、thumbs.zip 缓存          ≈1,000 行
├── kz-sw/          新        软渲染后端：光栅化、帧调度、建窗、统计            ≈1,300 行
├── kz-api/                   可选 HTTP 适配器（serve feature 门控）           ≈4,500 行
└── kz-app/                   egui GUI，bin: karzsland                       ≈3.6 万行
    ├── src/
    │   ├── main.rs  app.rs  runtime.rs  style.rs
    │   ├── pages/            全部为目录模块（9 个单文件模块归位）
    │   ├── widgets/
    │   └── shell/            主循环与 App 构造（自原 sw/mod.rs 迁回）
    └── assets/               编译期内嵌资源
        ├── fonts/  home-shots/  nations/  Karzsland.ico
        └── legal/            版权声明、CC 许可证文本（随发行包分发）
```

### 2.6 `data/` · 官方只读数据（发行契约，全英文）

```
data/
├── INDEX.md                  更新流程与来源说明
├── official/                 原 官方导出_official：cards.jsonl / cards.csv / relations.jsonl / kards.sqlite / metadata.json
├── ai-index/                 原 AI索引_ai-index：counts.json / hqs.json
├── diy-assets/               CardMake/  fonts/  placeholder.jpg  fonts-private/（不入库）
└── cards.zip                 不入库，由 tools/data/webp_containerize.py 生成
```

### 2.7 `tools/` · 入库开发脚本

```
tools/
├── INDEX.md                  中文索引
├── check/
│   ├── check_repo.py         断链 / 占位符 / 预算 / 命名 / 骨架断言，带退出码
│   └── check_sync.ps1        上传前校验：隐私路径 / 个人数据 / 体积 / 密钥 / 本机路径
├── release/
│   ├── release.ps1           发行总脚本
│   ├── Karzsland.iss         Inno Setup 安装包定义
│   └── build-release.cmd     双击入口（原 生成发行包.cmd）
├── data/
│   ├── subset_fonts.py       字体子集
│   └── webp_containerize.py  cards.zip 生成
├── perf/
│   ├── perf_build.py
│   └── perf_run.py
└── git/
    ├── manual_push.ps1       手动上传
    └── make_shortcuts.ps1    生成桌面快捷方式
```

### 2.8 `clients/` · 移动壳占位

```
clients/
└── INDEX.md                  中文索引：Android / iOS 计划、平台无关纪律、何时建工程
```

### 2.9 入口层与预算

| 对象 | 现状 | 目标 |
|---|---|---|
| `AGENTS.md` | 44 行 | ≤120 行；只写读代码推不出来的东西 |
| `docs/INDEX.md`（原 `docs/README.md`） | 68 行，混装当日纪要 | ≤120 行，只有分流表 |
| `docs/current-state.md` | 107 行 / 43.4 KB，同一叙述写三遍 | ≤200 行且 ≤25 KB，目标 ≤12 KB |
| `plan/INDEX.md`（原 `plan.md`） | 113 行 / 24.4 KB | ≤200 行且 ≤25 KB |
| 新会话必读合计（不含 AGENTS.md） | 约 220 行 | ≤200 行 |
| 任务分册 | 部分验收文档超 500 行 | 每册 <500 行 |
| 单条决策 | 120 条同表，170 KB | 独立文件，每条 1–2 KB |

新会话的读取顺序：`AGENTS.md` → `docs/INDEX.md` → `docs/current-state.md` → 命中的任务分册。

## 三、各功能区说明

**`docs/`** — 现行文档，唯一事实源，全部入库、全部手改。放「现在成立的东西」：产品要什么、界面长什么样、技术怎么分层、哪些决策定了且没被取代、有哪些坑。不放过程稿。`INDEX.md` 的分流表回答「做这类任务读哪几份」。

**`plan/`** — 规划过程稿，不入库。放「正在做和准备做」：任务分册、路线图、协作流程、调研底稿。agent 靠目录结构判断进度——文件在 `tasks/active/` 就是没完，在 `tasks/completed/` 就是完了。

**`archive/`** — 归档区，不入库、只读。放「已经结束、只需追溯」的内容：历史进度日志、已关闭里程碑的验收、一次性脚本、开发期实验产物。除了登记新批次，任何会话都不改这里；开工、检索、同步一律跳过。

**`local/`** — 个人数据，不入库。放「只属于这台机器」的东西：开发机的用户数据、验收截图、发行产物、本机路径表。入库文档里不再出现本机绝对路径，统一指向 `machine.md`。

**`crates/`** — Rust workspace。8 个 crate 的依赖方向是单向的：`kz-core` 与 `kz-render` 不依赖任何 kz crate；`kz-store` 依赖 `kz-core`；`kz-media`、`kz-sw` 不依赖业务 crate；`kz-api` 依赖 core / store / media；`kz-app` 依赖全部并持有主循环。

**`clients/`** — 移动壳的占位说明。现在只有一份索引，记录 Android / iOS 的计划和平台无关纪律；真正开工时再建工程目录。

**`data/`** — 官方只读数据，运行必需，整目录只读无例外。根目录与子目录全英文，它同时是发行包布局（`exe/data/`）的一部分。唯一不入库的是 `cards.zip`（54 MB）和 `diy-assets/fonts-private/`。

**`tools/`** — 入库的开发脚本，分五类。`check/` 是门禁：`check_repo.py` 管文档预算、断链、命名；`check_sync.ps1` 管隐私、体积、密钥。`release/` 管打包，`data/` 管数据治理，`perf/` 管性能取证，`git/` 管上传入口。

**入口层** — `README.md` 给人看，`AGENTS.md` 给 agent 看。`AGENTS.md` 四节：精确命令、约定与红线、纠正过两次以上的事（前 10 条，其余在 `gotchas.md`）、文档路由表；不写目录树和架构概览。

每个功能区根下的 `INDEX.md` 固定格式：一句话用途 → 结构图 → 简要说明。

## 四、旧→新迁移对照

### 4.1 文档与规划

| 现路径 | 新路径 | 处理 | 入库 |
|---|---|---|---|
| `docs/README.md` | `docs/INDEX.md` | 重写，删掉当日纪要 | 是 |
| `docs/current-state.md` | 同路径 | 重写瘦身 | 是 |
| `docs/代码质量分析报告-2026-12-13.md` | `archive/…/legacy-docs/` | 移出库 | 否 |
| `docs/01-需求/产品文档_product-spec.md` | `docs/spec/product-spec.md` | 改名搬家 | 是 |
| `docs/01-需求/决策记录_decisions.md` | `docs/decisions/` 120 份 + `INDEX.md` | 脚本拆分 | 是 |
| `docs/03-技术/技术设计_tech-design.md` | `docs/tech/tech-design.md` | 改名搬家 | 是 |
| `docs/03-技术/接口契约_api-contract.md` | `docs/tech/api-contract.md` | 改名搬家；按册拆分在执行时评估 | 是 |
| `docs/03-技术/架构手册_agent-guide.md` | `docs/tech/architecture.md` | 搬家并更新依赖图 | 是 |
| `docs/90-参考/设计对照_方案A.md` | `docs/design/ui-baseline.md` | 改名搬家 | 是 |
| `docs/90-参考/动效规范_motion.md` | `docs/design/motion-spec.md` | 改名搬家 | 是 |
| `docs/90-参考/已知坑_known-pitfalls.md` | `docs/gotchas.md` | 搬家并按主题分节，编号不变 | 是 |
| `docs/90-参考/旧版对照_legacy-map.md` | `docs/reference/legacy-map.md` | 改名搬家 | 是 |
| `docs/90-参考/版权声明_copyright.md`、`LICENSE-CC-BY-NC-4.0.txt` | `crates/kz-app/assets/legal/` | 发行资产，移出 docs | 是 |
| 新建 | `docs/tech/debt.md` | 已知债务与现状 | 是 |
| `docs/04-计划/plan.md` | `plan/INDEX.md`、`plan/roadmap.md` | 拆分重写 | 否 |
| `docs/04-计划/卡兹大陆-2.0版本规划.md` | `plan/roadmap-v2.md` | 改名搬家 | 否 |
| `docs/04-计划/里程碑/M1…M5.md` | `archive/…/acceptance/m01…m05/` | 归档 | 否 |
| `docs/04-计划/里程碑/M6…M11.md` | `plan/tasks/active/m06…m11/INDEX.md` | 改为里程碑卡 | 否 |
| `docs/07-验收/M1…M5/` | `archive/…/acceptance/` | 归档，原文件名保留 | 否 |
| `docs/07-验收/M6…M11/` | `plan/tasks/active/` | 英文文件名，套任务分册模板 | 否 |
| `docs/07-验收/shots/`、`anim-lab/`、各里程碑下截图 | `local/shots/` | 物理移动 | 否 |
| `docs/05-进度/` | `archive/…/progress/` | 归档 | 否 |
| `docs/99-归档/` | `archive/…/legacy-docs/` | 归档 | 否 |
| `资料_reference/AI索引_ai-index/` | `docs/reference/ai-index/` | 改名搬家 | 是 |
| `资料_reference/卡牌数据库_cards-md/` | `docs/reference/cards-md/` | 改名搬家；国别目录保持原名 | 是 |

决策表拆成 ADR 的规则：决定列有删除线且理由列写明「被 #N 取代」的，`status: superseded`；有删除线但没有取代者的，`status: rejected`；其余 `status: accepted`。正文里的 `决策 #N` 引用写法不变。`#N` 与坑编号混用的问题用书写约定解决：裸 `#N` 指决策，坑一律写 `坑 #N`。

### 4.2 脚本、配置与本机入口

| 现路径 | 新路径 | 处理 |
|---|---|---|
| `脚本_scripts/工作流_workflow/release.ps1`、`Karzsland.iss`、`生成发行包.cmd` | `tools/release/` | 改名搬家 |
| `脚本_scripts/工作流_workflow/check-sync.ps1` | `tools/check/check_sync.ps1` | 搬家并重写路径规则 |
| `脚本_scripts/工作流_workflow/手动上传_manual-push.ps1` | `tools/git/manual_push.ps1` | 改名搬家 |
| `脚本_scripts/工作流_workflow/创建*快捷方式*.ps1`（2 个） | `tools/git/make_shortcuts.ps1` | 合并 |
| `脚本_scripts/subset-fonts.py` | `tools/data/subset_fonts.py` | 改名搬家 |
| `脚本_scripts/媒体_media/卡图轻量化_webp-containerize.py` | `tools/data/webp_containerize.py` | 改名；旧库与工具路径改为参数 |
| `脚本_scripts/取证/perf_build.py`、`perf_run.py` | `tools/perf/` | 改名搬家 |
| `脚本_scripts/取证/shot*.ps1`（6 个）、`媒体_media/perf_assets.py`、`perf_fonts.py` | `archive/…/scripts/` | 移出库 |
| `脚本_scripts/README.md` | `tools/INDEX.md` | 重写 |
| `客户端_clients/安卓_android/README.md`、`苹果_ios/README.md` | `clients/INDEX.md` | 合并 |
| `crates/README.md` | `crates/INDEX.md` | 改名 |
| `data/README.md` | `data/INDEX.md` | 改名 |
| `.config/nextest.toml` | 同路径 | 改注释里的旧路径 |
| `.github/workflows/check.yml` | 同路径 | 改脚本路径，加一步 `check_repo.py` |
| `.gitignore` | 同路径 | 按三区重写 |
| `.gitattributes` | 同路径 | 改卡组样例的新路径 |
| `上传卡兹大陆.bat` | 同名 | 改第 8、14 行的通配符 |
| `启动卡兹大陆.bat` | 同名 | 不用改 |

### 4.3 发行契约英文化

| 现名 | 新名 | 说明 |
|---|---|---|
| `data/官方导出_official/` | `data/official/` | 改名并同步读取路径 |
| `data/AI索引_ai-index/` | `data/ai-index/` | 改名并同步读取路径 |
| 用户数据目录 `用户数据_user` | `userdata` | 新名优先，旧名沿用，见下 |

用户数据目录的解析顺序（`crates/kz-app/src/runtime.rs`）：

```
KARZS_USER_DIR 环境变量
  → 开发构建：<仓库>/local/userdata
  → 便携版：exe 旁 userdata；不存在而 用户数据_user 存在 → 沿用旧目录
  → 安装版：%LOCALAPPDATA%\Karzsland\userdata；同理沿用旧目录
  → 都没有：新建 userdata
```

不写迁移逻辑。持久化数据里没有任何绝对路径或目录名，备份包内部全是相对路径，旧数据在新位置口径下照常可用。

配套改动：

- `check_resources()` 的资源清单同步新目录名。
- Inno Setup 加 `[InstallDelete]`，安装前清空 `{app}\data` 与 `{app}\assets`，避免覆盖升级后留下旧的中文子目录。安装版的用户数据在 `%LOCALAPPDATA%`，不受影响。
- 便携版发行说明写明：把新包覆盖解压到原目录，旧的用户数据目录会继续沿用，旧的 `data` 子目录可以手动删除。

### 4.4 本机数据与产物

| 现位置 | 新位置 | 处理 |
|---|---|---|
| `用户数据_user/` 的程序数据 | `local/userdata/` | 手动移动，约 35 MB |
| `用户数据_user/dev/` 的实验产物 | `archive/…/lab/` | 手动移动，约 1.4 GB |
| `发行产物/` 9 版 | `local/dist/` 只留最新一版 | 其余 8 版删除 |
| `target/` 53 GB | 清空 | 重构后全量重编 |

## 五、crate 结构整理

### 5.1 目标依赖图

```
kz-core   ──→ （无）
kz-render ──→ （无；不依赖 egui，不依赖任何 kz crate）
kz-store  ──→ kz-core
kz-media  ──→ （egui 纹理池；是否依赖 kz-render 由执行设计定，禁止反向）
kz-sw     ──→ （不得依赖 kz-app 的任何类型）
kz-api    ──→ kz-core  kz-store  kz-media
kz-app    ──→ 全部；持有主循环与 App 构造
```

### 5.2 纳入本次的 8 项

| # | 项 | 依据 | 风险 |
|---|---|---|---|
| 1 | 删除 `kz-ffi` | 12 行纯注释，唯一构建引用是根 `Cargo.toml` 一行；移动端说明并入 `clients/INDEX.md` | 低 |
| 2 | 依赖版本上提 `[workspace.dependencies]` | serde 等在 2–5 个 crate 各写一遍；现在只有 `image` 一项 | 低 |
| 3 | `pages/` 根下 9 个单文件模块归位成目录模块 | `decks` 1,795 行、`settings` 1,480 行与目录模块混放；对外 `use` 路径不变 | 低 |
| 4 | 演示 bin `official_baseline` 移出 `kz-core/src` | 它是 core 里唯一的文件 IO，无 CI 或脚本引用 | 低 |
| 5 | 拆 `kz-store/src/diy.rs`（3,649 行，占 crate 六成） | 按 CRUD / 文件落盘 / zip 导入导出分三个子模块 | 中 |
| 6 | 纯合成拆出 `kz-render` | `deck_image` + `diy_render` 共 4,132 行，零 egui、零 kz 依赖 | 中 |
| 7 | 解开渲染器对页面的反向回调 | `sw/frame.rs:290` 让底层渲染器调用白板导出函数，层次倒置 | 中 |
| 8 | 渲染器 `sw` 独立成 `kz-sw` | 1,617 行里有 7 处引用 app 内部符号 | 高 |

第 4 项的落点定为 `crates/kz-core/examples/official_baseline.rs`（cargo example），而不是提问时写的 `tools/`——它是 Rust 程序，放在 `tools/` 里没有构建配置；examples 不进正式产物，也不属于 lib。

### 5.3 `kz-sw` 的切分原则

1. `kz-sw` 不得依赖 `App`、`pages`、`widgets`、`style`、`state`、`runtime`、`splash`，由编译器守住。
2. 需要 app 提供的东西一律在启动时注入：清屏色、窗口类名、启动页完成回调、提示类型、白板导出的光栅结果。
3. winit 事件循环与 `App` 构造留在 `kz-app/src/shell/`；`kz-sw` 只提供建窗、帧调度、光栅化、统计、内存光栅出口。
4. 顺序：先在 `kz-app` 内解开反向回调并让接口稳定，再整体搬成 crate。
5. 搬完后 release 实测帧时间，cards / decks / editor 三页不得劣于现有口径（9.10 / 7.90 / 7.20 ms）5% 以上。

### 5.4 明确不做

不拆 `App` 结构体，不整理长函数。现状写进 `docs/tech/debt.md`，见第九节。

## 六、执行批次与门禁

| 批 | 内容 | 门禁 | 动手前要过目的清单 |
|---|---|---|---|
| 0 前置 | 跑基线门禁留数字；`git bundle` 备份并打 tag；发行包只留最新一版；清空 `target/`（先修 18 个目录的权限） | 基线数字留档；bundle 可校验 | 保留哪版发行包；删除哪些目录；修哪些目录的权限 |
| 1 骨架与门禁 | 建 `plan/` `archive/` `local/` `tools/` 骨架；写 `check_repo.py`，先以只报告模式跑出基线；重写 `.gitignore` | 脚本可运行、退出码正确 | `check_repo.py` 的断言清单 |
| 2 docs 体系 | 改名搬家；决策表拆 ADR；重写 `INDEX` / `current-state` / `extending` / `gotchas`；版权声明迁出；断链清零；本机路径移出库 | `check_repo.py` 与 `check_sync.ps1` 全绿 | ADR 状态回填结果；本机路径改写对照 |
| 3 plan / archive / local | 过程稿移出库并搬迁；进行中任务分册起英文名、套模板；截图、发行包、实验产物归位；登记 INDEX | `git ls-files` 里没有过程稿；脚本全绿 | 文件搬迁映射表；任务分册英文名对照 |
| 4 发行契约英文化 | `data/` 子目录改名；`runtime.rs` 解析顺序；读取路径与测试；`[InstallDelete]`；`release.ps1`；本机数据搬迁；bat 内容 | nextest 全量 + clippy + fmt + 快照 + 两种发行包构建 + 三个场景实测 | — |
| 5a crate 基础项 | 第 1–4 项 | 每项一次提交，全量门禁 | — |
| 5b `kz-render` | 第 6 项 | 全量门禁 | 公共 API 清单 |
| 5c `diy.rs` 拆分 | 第 5 项 | 全量门禁 | 子模块划分 |
| 5d `kz-sw` | 第 7、8 项，先解回调再搬 crate | 全量门禁 + release 性能复测 | 接口草案 |
| 6 入口层与收尾 | 重写 `AGENTS.md` / `README.md`；各功能区 `INDEX.md`；`process.md`；`debt.md`；ADR #121 起落档；CI 路径 | 脚本全绿 + 全量门禁 + 便携包冒烟 | `AGENTS.md` 定稿 |

批 4 的三个实测场景：全新安装；便携版覆盖解压到带旧 `用户数据_user/` 的目录（旧目录被沿用）；安装版覆盖升级（旧 `data` 子目录被清掉）。

每批一次提交。执行方是子智能体，主会话只做规划、汇总、文档同步和 git。

执行约束：

- 本机内存紧张，所有 cargo 命令前设 `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0`，同一时间只跑一个 cargo。
- 快照测试只用 `cargo nextest run`。
- 重建 release 前先确认没有正在运行的 `karzsland.exe`；需求方开着的实例要先问。
- 提交按文件精确 add，不卷入别的会话的在写文件。
- 任务书点名 2–4 个可读文件白名单，明令跳过 `archive/` 与 `local/`。
- 删除类动作先列清单留档，再执行。

## 七、已拍板的决策

| # | 事项 | 定论 | 放弃的方案 |
|---|---|---|---|
| 1 | 入库口径 | `plan/` `archive/` `local/` 整目录不入库；公开仓库只留现行文档、代码、数据 | `plan/` 继续入库；全部维持入库只改名 |
| 2 | 英文化范围 | 仓库全英文，发行契约一并英文化 | 仓库全英文但发行契约不动；仓库根保留中文目录 |
| 3 | 代码范围 | 顺带整理 crate 结构，8 项 | 只动路径层 |
| 4 | 进度日志 | 取消按日流水；现行状态只在 `current-state.md` 和任务分册状态字段 | 保留短交接档；维持三处同步 |
| 5 | 决策记录 | 升级 ADR 目录，一条一文件，编号不复用 | 单表加状态列；按里程碑分表 |
| 6 | 文件名 | 全部英文化；每个功能区留一份中文 `INDEX.md`，先结构图后简要说明 | 入库区英文而分册保留中文；文件名保留混合名 |
| 7 | 旧用户数据 | 不迁移，谁在用谁；旧目录存在就沿用 | 启动时一次性改名迁移；复制并保留旧目录 |
| 8 | 存量清理 | 断链清零、本机路径移出库、清空 `target/`、发行包只留最新一版 | 落选发行包移入 archive 不删 |
| 9 | 高风险项 | 不拆 `App`、不整理长函数，只写明现状留给后续会话 | 本次一并拆 |

文件名三类例外：内容型文件（`docs/reference/` 下的卡牌 md、卡组 txt，文件名即卡名）；`archive/` 里迁入的历史文档（只读区保持原名）；两个本机 bat（桌面快捷方式指着它们）。

以上在批 6 落为 ADR #121 起，一条一文件。

## 八、风险与回退

| 风险 | 应对 |
|---|---|
| 过程稿移出库后只存在本机 | 批 0 的 bundle 是第一道兜底；建议之后定期对 `plan/` `archive/` 的文本部分做本地备份 |
| `data/` 改名后旧版 exe 读不了新 data | 回退旧版必须用旧版发行包整体回退，发行说明写明 |
| 便携版覆盖解压后旧的中文 `data` 子目录残留 | 无害，约 4 MB；发行说明提示可手动删除 |
| `kz-sw` 拆分牵动主循环 | 排在最后一批；先解回调、先出接口草案；性能门禁不过就不合入 |
| 清空 `target/` 后 `perf-probe` 被测产物消失 | `tools/perf/perf_build.py` 可重建 |
| 18 个目录权限异常导致移动或删除失败 | 批 0 先修权限，清单过目后再动 |
| 77 张黄金快照与 3889 行白板页测试是最大回归面 | 批 4、5 每子批全量门禁，不通过不进下一子批 |

回退点：批 0 的 bundle 与 tag；之后每批一个提交，可按批回退。

## 九、留给后续会话的现状说明

以下内容在批 6 写入 `docs/tech/debt.md`，本次不动。

**`App` 结构体**：`crates/kz-app/src/app.rs` 4,417 行；`App` 有 57 个字段、单块 89 个方法。57 个字段被 27 个带内联测试的源文件直接赋值，拆分等于大面积改测试。`dispatch_page` 392 行。

**超过 300 行的函数（8 个）**：

| 位置 | 函数 | 行数 |
|---|---|---|
| `pages/decks.rs:236` | `show` | 726 |
| `kz-store/src/diy.rs:849` | `diy_zip_import` | 481（批 5c 拆模块时顺带评估） |
| `pages/cards/sidebar.rs:17` | — | 490 |
| `pages/diy/left.rs:563` | `mid_sections` | 401 |
| `app.rs:1896` | `dispatch_page` | 392 |
| `pages/board/tools.rs:172` | — | 387 |
| `pages/board/mod.rs:405` | `show` | 359 |
| `pages/cards/detail.rs:8` | — | 318 |

**其他三处**：

- `pages/deck_edit/list.rs:653` 手写「费用升序 + 名称」排序，与 kz-core 的排序口径语义重复。
- `pages/deck_new.rs` 的 `MAJORS` / `MINORS` 国家集常量被 `pages/decks.rs` 跨页引用 3 处，业务常量住在页面模块。
- `pages/analysis/params.rs:549` 调用 `pages/help.rs` 的 `guides`，帮助内容被分析页内嵌。

## 十、需求方操作变化清单

| 原来 | 重构后 |
|---|---|
| 双击 `脚本_scripts/工作流_workflow/生成发行包.cmd` | 双击 `tools/release/build-release.cmd` |
| 任务卡在 `docs/04-计划/里程碑/`，验收在 `docs/07-验收/` | 都在 `plan/tasks/active/<里程碑>/`，文件名英文，中文说明在 `INDEX.md` |
| 看决策翻一张大表 | `docs/decisions/INDEX.md` 通览，按编号开单个文件 |
| 历史进度日志在 `docs/05-进度/` | `archive/2026-12-19-restructure/progress/` |
| 截图在 `docs/07-验收/shots/` | `local/shots/` |
| 发行包在 `发行产物/` | `local/dist/` |
| 开发机用户数据在仓库根 `用户数据_user/` | `local/userdata/` |
| 每轮收尾写按日日志并三处同步 | 更新任务分册状态与 `current-state.md`，提交信息即流水 |
| 桌面「卡兹大陆」「卡兹大陆-上传」 | 不变 |
