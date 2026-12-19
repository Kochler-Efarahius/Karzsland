---
最后核对：2026-12-19
状态：✅ 维护中
---

# 扩编指南 · extending

> 一句话用途：往仓库加东西的全部规则——落点、命名、预算、归档、模板、校验、收尾；新增文档 / 建文件前先读本文。

## 本文件结构

加东西放哪 → 命名 → 预算 → 归档判定 → 引用不入库区的写法 → 任务分册模板 → 决策模板 → 功能区索引模板 → 提交前校验 → 收尾清单。

## 加东西放哪

| 产物 | 落点 | 入库 |
|---|---|---|
| 代码 | `crates/<对应 crate>/src/`（依赖方向见 docs/tech/architecture.md §2） | ✅ |
| 现行状态 | `docs/current-state.md`（每轮收尾更新） | ✅ |
| 决策 | `docs/decisions/`（一条一文件 + INDEX 登记一行） | ✅ |
| 已知坑 | `docs/gotchas.md` 对应主题节末尾追加 | ✅ |
| 现行文档 | `docs/` 对应子目录（先看 docs/INDEX.md 分流表） | ✅ |
| 任务分册 | `plan/tasks/active/<里程碑或专项目录>/tNN-<slug>.md` | ❌ 不入库 |
| 调研底稿 | `plan/research/` | ❌ 不入库 |
| 截图 / 动效帧取证 | `local/shots/`（按里程碑分子目录） | ❌ 不入库 |
| 发行产物 | `local/dist/`（不入 git；公开发布走 GitHub Releases） | ❌ 不入库 |
| 本机配置 | `local/machine.json`（新增键同步登记进 `local/machine.md`） | ❌ 不入库 |
| 用户数据 | `userdata/`（开发机 = `local/userdata/`；旧名 `用户数据_user` 存在则沿用，决策 #29） | ❌ 绝不入库 |

## 命名

- 目录与自建文件名：英文小写 + `[a-z0-9._-]`（`tools/check/check_repo.py` naming 组门禁，非 ASCII 段即失败）。
- 任务分册 `tNN-<slug>.md`；里程碑目录 `mNN-<slug>`；决策 `NNNN-<slug>.md`（四位编号，永不复用）。
- 三类例外：①内容型文件（docs/reference/ 卡牌 md 与卡组样例 txt，文件名即卡名）；②`archive/` 迁入的历史文档保持原名（只读区不整形）；③两个本机 bat（桌面快捷方式指着，不入库）。

## 预算（`tools/check/check_repo.py` budget 组硬门禁）

| 对象 | 上限 |
|---|---|
| AGENTS.md | ≤120 行 |
| docs/INDEX.md | ≤120 行 |
| docs/current-state.md | ≤200 行且 ≤25 KB |
| 必读合计（docs/INDEX.md + docs/current-state.md） | ≤200 行 |
| plan/INDEX.md | ≤200 行且 ≤25 KB |
| plan/roadmap.md | ≤300 行 |
| 任务分册 / 单条决策 | <500 行（超了按章节边界拆 `<原名>.evidence.md` 附件，主册留指针行） |

超预算先瘦身或分流，不是放宽上限。

## 归档判定

- 任一命中即归档：被更新版本替代 / 结论已吸收进现行文档 / 里程碑或审图轮已收口。
- 双轨：入库文档的历史靠 git 提交历史与状态标记（如决策 `status: superseded`），不搬目录；不入库过程稿（任务分册、进度记录）收口后移 `archive/`，并在 `archive/INDEX.md` 登记一行。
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

## 决策模板

```
---
id: NNN
date: YYYY-MM-DD
status: accepted
superseded-by:
---

# NNN · 标题

> 一句话用途：……

## 决定

……（正文出现本机路径时写「（路径见本机路径表 `paths.<键>`）」；键值在 local/machine.json，键目在 local/machine.md）

## 理由

……

## 放弃的方案

……（必须至少一个）
```

新增决策的做法见 `docs/decisions/INDEX.md`「新增决策的做法」。

## 功能区索引模板

每个功能区根下的 `INDEX.md` 固定这个格式（现有范例：tools/INDEX.md、crates/INDEX.md、data/INDEX.md、clients/INDEX.md、local/INDEX.md）：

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
2. 更新 `docs/current-state.md`：文件头「最后核对」日期与受影响小节。
3. 跑上面两道校验，全绿才提交。
4. 按文件精确 `git add`（不用 `git add -A`，会把别的会话的在写文件卷进来），commit，`git push origin main`（决策 #107）。
