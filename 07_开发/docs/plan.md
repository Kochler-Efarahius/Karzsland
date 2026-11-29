# 执行计划

最后更新：2026-11-30 02:05

> 规矩：一项一个会话能做完、有「完成标志」、没实测通过不挪进「已完成」。
> 每轮结束更新本文件，并在 `docs/progress/YYYY-MM-DD.md` 留记录。
> 版本控制：本库已建 git（`main`，基线 `f64fa72`）；每完成一项就 commit，消息写清 T 编号。未入库目录见 `.gitignore`。

## 进行中

（空。下一项取决于 G5 的选择：走方案 A 则从 A1 开始；走方案 B 则从 B0 开始。）

## 已完成

### T01 · 交接文档骨架 + 只读基线校验工具
- 完成于：2026-11-30
- 目标：让下一个会话只读 `AGENTS.md` + 本目录，就能说清「做到哪、下一步干啥」，并能一条命令自证基线。
- 产出：`07_开发/{AGENTS.md,README.md}`、`docs/{product-spec,tech-design,plan}.md`、`docs/接手报告-2026-11-30.md`、`docs/一致性盘点-2026-11-30.md`、`docs/reference/`、`tools/verify.py`
- 验证方式：`python "07_开发\tools\verify.py" --url http://127.0.0.1:8787` → 数据 20 项 + 单测 61 项 + 运行 2 项，共 23 项 PASS，退出码 0；单测 `Ran 61 tests in 5.784s / OK`
- 遗留：只做了「读＋记录＋校验」，没有修任何数据或产品代码
- 依据：`docs/progress/2026-11-30.md`

### T02 · 文档事实与导航修正
- 完成于：2026-11-30
- 目标：把会误导接手 AI 的文档事实改对，并让 `07_开发` 从库根可发现（不改任何代码逻辑）。
- 改动：`README.md:38` 状态行 + 目录表、`结构说明书.md` 目录树 + 入口段、库根 `AGENTS.md` 入口、`05_KARDS 工作台/README.md:67` 测试数、`数据库总说明书.md:120` 依赖声明
- 验证方式：`Get-Content *.md | Select-String '尚未开发|（40 项）|无第三方依赖'` → 0 命中；根 `AGENTS.md`/`README.md`/`结构说明书.md` 三处均能命中 `07_开发`；改完重跑 `tools/verify.py --url` 仍全 PASS
- 遗留：`00_AI速读/schema.json` 的同类错误未动 → 由 T04 处理

### T03 · 清残留
- 完成于：2026-11-30
- 改动：删库根 `undefined/`（先把唯一脚本 `inspect_cards.py` 归档为 `06_归档/旧工具/undefined-temp-inspect_cards.py`）；删 4 个 `__pycache__`；`.gitignore` 挡住 `__pycache__`/`*.pyc`。
- 验证方式：`undefined` 不存在；`Get-ChildItem -Recurse -Directory -Filter __pycache__` 计数 0；`git status` 干净；61 项单测仍过。
- 遗留：无

### T04 · 修 AI 索引描述并重生成（含 git 首次提交）
- 完成于：2026-11-30
- 目标：改对会骗到 AI 的导入码说明；顺带验证「生成器 → 产物」链路没有暗改。
- 改动：`build_ai_pack.py:58` 改为「可构筑卡 2 字符；衍生物不占卡组代码（实际 84/85 张衍生物为 2 字符，1 张为 1 字符）」；重跑生成器；手改 `00_AI速读/AI_START_HERE.md` 的 `pool`/`importCode`/`tagSource` 三行（原文备份在 `docs/reference/AI_START_HERE-手改前-2026-11-30.md`）。
- 验证方式：重跑后 `git diff` 只有 3 个文件、3 行变化，且**额外发现** `cards.index.jsonl` 里 B-29 费用仍是 15（04_导出 是 12）——说明索引此前没跟上那次数据修正；重生成后已对齐。`tools/verify.py` 新增「索引与 04_导出 字段逐值比对」检查，现 21 项数据检查全 PASS。
- 遗留：AI_START_HERE 是手改的，**完工前必须处理**（见 T08）。

### T05 · git 建立与基线提交
- 完成于：2026-11-30
- 目标：把「改坏了能退回」变成常态，而不是只靠 `06_归档`。
- 改动：`.gitignore`（排除 `data/`、`thumbs`、`design` 截图、`06_归档`、Obsidian 插件与 workspace）；`git init` → 分支改名 `main`；本地身份 `Kards Dev <kards-dev@localhost>`；`core.autocrlf false`（避免行尾被改写）；首次提交 `f64fa72`，4138 个文件 / 179.75 MiB。
- 验证方式：`git status --short` 为空；`git log --oneline` 有 1 条；`git count-objects -vH` → 179.75 MiB。
- 遗留：图片（114 MB）与 DIY 素材（54 MB）入库，将来若嫌大可转 LFS，但要改写历史——见 README 的说明。

## 未开始

- **T06 · `server.log` 轮转** — `log_line` 加大小上限（5MB → `.1`）。完成标志：连续写入 6MB 后目录里是 `server.log` + `server.log.1`，服务不重启也能继续写。
- **T07 · 探针统一入口** — `design/run-probes.ps1`：一条命令跑 acceptance / cards / decks / boards2 / analysis / settings / audit，输出通过/失败汇总。完成标志：单次运行给出每支探针的结果与总耗时。
- **T08 · `AI_START_HERE.md` 收口（完工前必做）** — 三选一：(a) 撤销 T04 的手改，回到 `docs/reference/AI_START_HERE-手改前-2026-11-30.md`；(b) 把 `AI_START_HERE.md` 并入 `build_ai_pack.py` 生成，从此不手改；(c) 在 `DO_NOT_EDIT.md` 里注明「AI_START_HERE 例外，可手改」。**不做完不许标 v1.0 完工。**
- **T09 · 按选定方案开工** — 走方案 A 从 A1（方案文档对齐）开始；走方案 B 从 B0（契约快照）开始。见 `docs/下一阶段方案对比.md`。
- **T10 · HQ 卡图口径** — 取决于 G7（HQ 图有没有官方源）：有源就补 15 张图；没有就把 `image_status` 改成 `placeholder(official-art-missing)` 并在文档写明，不再让 `/api/hqs` 与说明书各说一套。

## 待定 / 阻塞

- **G1 · git 已建立**（已决，2026-11-30）：`main` 分支、基线 `f64fa72`；排除项见 `.gitignore`。若要把 114MB 图片移出仓库，需另立任务并接受改写历史。
- **G2 · 方案文档位置**（已决）：`D:\桌面\卡兹陆\卡兹大陆_程序方案.md`（670 行，v0.5.0）。已发现其 §12.2 目录树截断、缺 §13，且列了 3 个不存在的模块——由方案 A 的 A1 修。
- **G3 · 衍生物导入码口径**（已决）：按实际情况——可构筑卡 2 字符，衍生物不占卡组代码；84/85 张衍生物为 2 字符，1 张 1 字符。生成器与 `AI_START_HERE` 已同步。
- **G4 · `AI_START_HERE.md` 可手改**（已决：可以，但完工前要收口）：本轮已手改 3 行，原文备份在 `docs/reference/`；收口动作见 T08。
- **G5 · 下一阶段方向**（等你拍板）：详见 `docs/下一阶段方案对比.md`。建议先做方案 A（5–6 会话），B（12–15 会话）等页面变多再启动；折中可只做 B3（Vite 化构建链）。
- **G6 · 卡组库 zip 是否现在做** — 方案 §10.2 承诺、代码未实现；是方案 A 的 A2。需要你定优先级。
- **G7 · 15 张 HQ 官方图有无官方源** — 决定 T10 是 0.5 会话还是 3 个会话。
