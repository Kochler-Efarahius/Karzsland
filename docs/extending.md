---
最后核对：2026-12-20
状态：✅ 维护中
---

# 扩编指南 · extending

> 一句话用途：往仓库加东西的全部规则——落点、参考文件机制、命名、预算、归档、模板、校验、收尾；新增文档 / 建文件前先读本文。
> 文档结构总规范 = `docs/spec/new-project-workflow.md`（决策 #137）；与 AGENTS.md 冲突时以 AGENTS.md 为准。

## 本文件结构

加东西放哪 → 参考文件机制 → 命名 → 预算 → 归档判定 → 引用不入库区的写法 → 任务分册模板 → 决策写法 → 功能区索引模板 → 提交前校验 → 收尾清单。

## 加东西放哪

| 产物 | 落点 | 入库 |
|---|---|---|
| 代码 | `crates/<对应 crate>/src/`（依赖方向见 docs/tech.md §2） | ✅ |
| 现行状态 | `docs/process.md` 心跳三行（每次停下前更新） | ✅ |
| 决策 | `docs/decisions.md` 追加一行（编号 = 最大 +1，结论 ≤60 字；原文归档） | ✅ |
| 已知坑 | `docs/gotchas.md` 对应主题节末尾追加 | ✅ |
| 现行文档 | `docs/` 平铺（先在 docs/_INDEX.md 登记一行，否则对任何会话不存在） | ✅ |
| 里程碑 / 排期 | `docs/roadmap.md`（唯一现行版，禁 v2 并存） | ✅ |
| 任务合入记录 | `docs/changelog.md` Unreleased 记一行 | ✅ |
| 任务分册 | `plan/tasks/active/<里程碑或专项目录>/tNN-<slug>.md` | ❌ 不入库 |
| 调研底稿 | `plan/research/`（先在 plan/research/INDEX.md 登记一行） | ❌ 不入库 |
| 截图 / 动效帧取证 | `local/shots/`（按里程碑分子目录） | ❌ 不入库 |
| 发行产物 | `local/dist/`（不入 git；公开发布走 GitHub Releases） | ❌ 不入库 |
| 本机配置 | `local/machine.json`（新增键同步登记进 `local/machine.md`） | ❌ 不入库 |
| 用户数据 | `userdata/`（开发机 = `local/userdata/`；旧名 `用户数据_user` 存在则沿用，决策 #29） | ❌ 绝不入库 |

## 参考文件机制（`<名>.md` 正文 + `<名>.reference.md` 参考件）

- 单份现行文档逼近 <200 行红线时：**正文留结论与指针，全文/逐条细节拆 `<名>.reference.md`**（如 `api-contract.reference.md`、`ui-baseline.reference.md`、`spec/product-spec.reference.md`）。
- 参考件豁免 <200 行红线；正文里必须有指针行（「全文见 `<名>.reference.md`」），并在 `docs/_INDEX.md` 各登记一行。
- 拆分原则：一个事实只出现一处——参考件拆出的节从正文删除，不两处重复；条目编号（如验收标准 106 条）保持连续不重排。

## 命名

- 目录与自建文件名：英文小写 + `[a-z0-9._-]`（`tools/check/check_repo.py` naming 组门禁，非 ASCII 段即失败）。
- 任务分册 `tNN-<slug>.md`；里程碑目录 `mNN-<slug>`；归档 ADR 正文 `NNNN-<slug>.md`（四位编号，永不复用）。
- 三类例外：①内容型文件（docs/reference/ 卡牌 md 与卡组样例 txt，文件名即卡名）；②`archive/` 迁入的历史文档保持原名（只读区不整形）；③两个本机 bat（桌面快捷方式指着，不入库）。

## 预算（`tools/check/check_repo.py` budget 组硬门禁）

| 对象 | 上限 |
|---|---|
| AGENTS.md | ≤120 行 |
| 单份现行文档（docs/ 平铺 + docs/spec/ 等） | <200 行（规范红线，决策 #137） |
| 新会话必读合计（docs/_INDEX.md + docs/process.md） | ≤200 行 |
| plan/INDEX.md | ≤200 行且 ≤25 KB |
| 任务分册 | <500 行（超了按章节边界拆参考件，主册留指针行） |

红线豁免清单（check_repo.py `DOC200_*` 常量）：`docs/reference/`（内容型，逐字保真）、`*.reference.md`（参考件）、`docs/spec/new-project-workflow.md`（外部规范原文照录，不可改写）。
超预算先瘦身或分流，不是放宽上限。

## 归档判定

- 任一命中即归档：被更新版本替代 / 结论已吸收进现行文档 / 里程碑或审图轮已收口。
- 双轨：入库文档的历史靠 git 提交历史与状态标记（如决策 `status: superseded by N`），不搬目录；不入库过程稿（任务分册、调研底稿）收口后移 `archive/`，并在 `archive/INDEX.md` 登记一行。
- `archive/` 只读：除登记新批次外任何会话不改；开工、检索、同步一律跳过。

## 引用不入库区的写法

`plan/`、`archive/`、`local/` 不随仓库分发。入库文档提到它们时**只写纯文本路径**（如 `plan/tasks/active/m11-release/INDEX.md`），不做 Markdown 链接——clone 下来的仓库没有这些目录，CI 断链检查会挂。

## 任务分册模板

```
---
id: tNN-slug
milestone: mNN-xxx 或 专项
status: active
updated: YYYY-MM-DD
---

# tNN · 任务名

一句话用途：……

## 本文件结构

……

## 目标与完成定义

……

## 验收标准

……

## 证据与实测输出

……（贴实际输出，不用「应该可以」）

## 待需求方过目

……（没有就写「无」）

## 交接

……（下一步 / 未决问题）
```

状态三值：`active` = 还有没做完的工作；`pending-review` = 全部落码、证据齐备，只差实机过目；`done` = 已过目关闭（移 `tasks/completed/`，里程碑收口后整目录移 `archive/`）。

## 决策写法（decisions.md 口径，决策 #137 取代 #125 的 ADR 目录制）

- 通览表 `docs/decisions.md`：一行一条、**只增不删**、编号取最大 +1 永不复用；结论 ≤60 字（含关键数字 / 路径）；状态 ∈ `accepted` / `superseded by <编号>`。
- 决定 / 理由 / **放弃的方案（必须至少一个）**写成归档正文 `archive/2026-12-20-docs-unify/decisions/NNNN-<slug>.md`（只读区，登记进该批次，不改已归档文件）。
- 正文引用一律写「决策 #N」；作废在原行把状态改为 `superseded by <新编号>`，原地保留不搬。

## 功能区索引模板

每个功能区根下的 `INDEX.md` 固定这个格式（现有范例：docs/_INDEX.md、tools/INDEX.md、crates/INDEX.md、data/INDEX.md、clients/INDEX.md、local/INDEX.md）：

```
# <目录>/ · <一句话定位>

> 一句话用途：……

## 结构图（本目录）

（目录树，每项一行注释）

## 简要说明

- 谁写 / AI 何时读 / 有何约定……
```

## 提交前校验

```
python tools/check/check_repo.py --report
powershell -NoProfile -ExecutionPolicy Bypass -File tools/check/check_sync.ps1
```

两道脚本检查 git **索引**——先 `git add` 再跑；有失败先撤出相关文件复查，不带病提交。

## 收尾清单（取代按日进度日志）

1. 更新任务分册：`status` 与 `updated` 字段、证据与交接节。
2. 更新 `docs/process.md` 心跳三行（当前任务 / 下一步 / 阻塞）。
3. 在 `docs/changelog.md` Unreleased 记一行（「无聊、可预期、准确」）。
4. 受影响的现行文档同步（架构 → tech.md；决策 → decisions.md 追加一行；坑 → gotchas.md）。
5. 跑上面两道校验，全绿才提交。
6. 按文件精确 `git add`（不用 `git add -A`，会把别的会话的在写文件卷进来），commit，`git push origin main`（决策 #107）。
