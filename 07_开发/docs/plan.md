# 执行计划

最后更新：2026-11-30 02:40

> 规矩：一项一个会话能做完、有「完成标志」、没实测通过不挪进「已完成」。
> 每轮结束更新本文件，并在 `docs/progress/YYYY-MM-DD.md` 留记录。
> 版本控制：本库已建 git（`main`，基线 `f64fa72`）；每完成一项就 commit，消息写清 T 编号。未入库目录见 `.gitignore`。
> **方向已定（G5）**：走方案 A。已完成 A1（方案文档对齐）、A2（卡组库 zip）；下一步 A3/A4。

## 进行中

（空。下一步按方案 A 顺序取：A3 幽灵接口收尾 → A4 工程化 → A5 版本口径 → A6 v0.6.0/P9。）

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

### T11 · A1 方案文档对齐（把「文档承诺 vs 代码」拉平）
- 完成于：2026-11-30
- 目标：让方案文档不再出现「写了但不存在」的接口与模块。
- 改动：方案文档迁入 `07_开发/docs/卡兹大陆_程序方案.md`（原 `D:\桌面\卡兹陆\` 留路标）；§8 标注 2 条不实现（`/api/relations/{id}`、`/api/boards/{id}/links`）、修静态前缀列表；§10.2 补实现说明；§12.2 目录树按实际重写；新增 §13 验收矩阵、§14 与实况差异。
- 验证方式：文档里出现的每个 `backend/*.py` 都真实存在（`Get-ChildItem backend -Filter *.py` 对照）；§8 每条接口都能在 `server.py` 的 `ROUTES`/`_dispatch` 找到，或被标「不实现」；`/app/*` 已从文档删除。
- 遗留：文档没有版本号变更（留在 A6 统一升 v0.6.0）。

### T12 · A2 卡组库 zip 导入导出（方案 §10.2）
- 完成于：2026-11-30
- 目标：兑现「卡组库压缩包」——仅官方卡组，导入按代码解析、同名改名。
- 改动：新增 `backend/packs.py`（156 行）、`tests/test_packs.py`（193 行）；`server.py` 加 `GET /api/export/decks`、`POST /api/import/decks` 两条路由与 handler；`_dispatch` 静态分支支持「handler 返回 None = 二进制已写回」。
- 验证方式：`python -m unittest discover -s tests` → `Ran 68 tests OK`（61+7）；`test_packs` 覆盖往返、同名改名、DIY 跳过、坏包、缺 `decks.json`、可选图片、HTTP 200/400；临时实例（8899 端口，真实 user.db 只读）实测 `GET /api/export/decks` → 200 `application/zip` 1183 字节，包内 `manifest.json`/`decks.json`/`README.md`。
- 遗留：8787 上的旧进程还没有这两条路由，**需重启工作台**才生效；图片导出现在只有导出侧（导入忽略图片），方案 §10.2 未要求导入图片。

### T16 · DIY 编辑器页面样式丢失修复
- 完成于：2026-11-30
- 现象：DIY 页三栏塌成一列，画布按 1000×1404 原尺寸撑满、整页纵向溢出（用户截图 1806×959）。
- 根因：`frontend/css/pages.css` 里只剩一行注释 `/* P7 DIY 编辑器 */`，**该段所有 `.diy-*` 规则缺失**（P8 设置段紧接其后）；`diy.js` 的 DOM 与类名都在，所以不是 JS 问题，是样式整段被吞。
- 修复：按 `design/app-shots/53-diy.png`（P7 验收截图）与 `diy.js` 的 DOM 重建该段：三栏栅格 300/1fr/268、左侧分组表单、中间画布自适应（`calc(100vh - topbar)` + `max-height`）、右侧导入码/国家网格/DIY 库；补 `.diy-page [hidden]{display:none!important}` 与 `.diy-field:has(> [hidden])`，解决 `[hidden]` 被作者样式覆盖、以及「闪卡颜色」标签残留的问题。
- 验证方式：Edge headless 实测两档窗口——
  - 1806×959：`.diy-page` 1646×909，栅格 `300px 1078px 268px`，画布 583×818（等比缩放），无纵向溢出；
  - 1440×900：三栏正常，画布 540×758；
  - 两档均 `no console errors`；对照 `design/app-shots/53-diy.png` 的三栏结构与右侧面板一致。
  - 单测 68 项仍 `OK`；`tools/verify.py` 22 项全 PASS。
- 遗留：重建样式与 P7 原稿的像素级差异没有留档（原稿不在版本库里，git 基线已是丢失后的状态）。

## 未开始

- **T13 · A4 工程化**（合并原 T06/T07）— `server.log` 轮转（5 MB → `.1`，保留 1 份）+ `design/run-probes.ps1` 统一探针入口 + `run.ps1` 启动前跑 `verify.py`（失败只警告不阻断）。完成标志：连写 6 MB 后 `server.log` 与 `server.log.1` 并存且服务不重启；`run-probes.ps1` 一次跑完 acceptance/cards/decks/boards2/analysis/settings/audit 并汇总；启动日志里出现 verify 结果。
- **T14 · A5 版本口径统一** — 把「文字 v54 / 卡面 v53/zh-Hans」写成一条明确表述（总说明书、schema 生成器注释、AI_START_HERE）。HQ 图按 G7 不补。完成标志：全库搜 `v54`/`v53` 都能看到语境说明，不再互相打脸。
- **T15 · A6 v0.6.0 / P9 验收** — `server.py:33` 升 `0.6.0/P9`；写 `design/P9验收报告.md`（汇总 A1–A5）；同步 README/AGENTS 的版本与测试数；重启服务确认 `/api/health` 显示新版本。
- **T08 · `AI_START_HERE.md` 收口（完工前必做）** — 三选一：(a) 撤销 T04 的手改，回到 `docs/reference/AI_START_HERE-手改前-2026-11-30.md`；(b) 把 `AI_START_HERE.md` 并入 `build_ai_pack.py` 生成，从此不手改；(c) 在 `DO_NOT_EDIT.md` 里注明「AI_START_HERE 例外，可手改」。**不做完不许标 v1.0 完工。**
- **T10 · HQ 图（不做，归档留痕）** — G7 已确认「总部实际用不到图」：不补图、不改 `image_status`；只在 `数据库总说明书.md` 与 `tech-design.md` 写明「占位是既定状态」，避免以后又被当成任务捡起来。

## 待定 / 阻塞

- **G1 · git**（已决 2026-11-30）：`main`、基线 `f64fa72`；排除项见 `.gitignore`。要把 114 MB 图片移出仓库需另立任务并接受改写历史。
- **G2 · 方案文档**（已决）：原 `D:\桌面\卡兹陆\卡兹大陆_程序方案.md` 已迁入 `07_开发/docs/卡兹大陆_程序方案.md`（原路径留路标）。§12.2/§13/§14 已修（T11）。
- **G3 · 衍生物导入码口径**（已决）：可构筑卡 2 字符；衍生物不占卡组代码（84/85 张 2 字符、1 张 1 字符）。生成器与 `AI_START_HERE` 已同步。
- **G4 · `AI_START_HERE.md`**（已决：可手改，完工前收口）：已手改 3 行，原文在 `docs/reference/`；收口见 T08。
- **G5 · 下一阶段方向**（已决 2026-11-30）：**走方案 A**。A1（T11）、A2（T12）已完成；A3 已随 A1 完成；剩 A4（T13）、A5（T14）、A6（T15）。
- **G6 · 卡组库 zip**（已决：现在做）→ T12 已完成，68 项单测通过。
- **G7 · HQ 官方图**（已决：不需要管）→ T10 标为不做，仅保留文档说明。
