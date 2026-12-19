---
最后核对：2026-12-19
状态：✅ 维护中
---

# docs/ · 文档总索引

> 一句话用途：入库文档的唯一入口——目录结构、「做什么任务读什么」分流表、子目录说明。新会话开工只读本文 + `current-state.md`，不要全库通读。

## 结构图（docs/ 当前实际目录）

```
docs/
├── INDEX.md            本文件：分流表 + 子目录说明
├── current-state.md    现状一页（唯一事实入口，每轮收尾必更新）
├── extending.md        扩编指南：落点 / 命名 / 预算 / 归档 / 模板 / 校验 / 收尾清单
├── gotchas.md          已知坑，按主题分节（坑 #N 编号永不复用）
├── decisions/          决策记录 ADR：一条一文件，入口 decisions/INDEX.md
├── spec/               产品规格（product-spec.md，验收标准按需查）
├── tech/               技术设计 / 架构手册 / 接口契约 / 技术债清单
├── design/             设计对照_方案A / 动效规范
└── reference/          第三级参考材料：卡牌 md 数据库 + AI 索引 + 旧版对照（入口 reference/INDEX.md）
```

## 分流表：做什么任务读什么

| 任务类型 | 必读 | 按需 |
|---|---|---|
| 新会话开工 | AGENTS.md → 本文件 → current-state.md | plan/INDEX.md「进行中与待过目」（不入库） |
| 改界面 | design/ui-baseline.md（逐行打勾）+ design/motion-spec.md（按编号） | gotchas.md「界面与交互」「渲染与像素」节 |
| 加或改规则（卡组 / 筛选 / 数据字段） | spec/product-spec.md 对应节 | tech/tech-design.md；gotchas.md「数据与存储」节 |
| 动用户库（表 / 迁移 / 备份） | tech/tech-design.md §9.2 | gotchas.md「数据与存储」节 |
| 改接口（路由 / 字段） | tech/api-contract.md（先改契约再动代码） | tech/architecture.md §3/§4 |
| 做数据分析 | tech/tech-design.md 引擎章节 | spec/product-spec.md 数据分析节 |
| DIY 制卡 | tech/tech-design.md DIY 章节 | data/INDEX.md（diy-assets 素材与许可） |
| 发布打包 | tools/INDEX.md「release/」一节 | 决策 #119；data/INDEX.md 更新流程 |
| 查某条决策 | decisions/INDEX.md 通览表按编号开文件 | —— |
| 排错 | gotchas.md 对应主题节 | tech/architecture.md |
| 新增文档 / 建文件 | extending.md | tools/check/ 两道校验 |
| 新建项目 / 开发流程规范 | spec/new-project-workflow.md（外部规范原文照录；与 AGENTS.md 冲突时以 AGENTS.md 为准） | —— |

## 各子目录一行说明

- `decisions/`：ADR，文件名 `NNNN-slug.md`，编号永不复用；status 三值 accepted / superseded / rejected；正文中出现的「本机路径表」指不入库的 `local/machine.json`。
- `spec/`：产品规格全文；做任务时只查对应页面的「验收标准」节，不通读。另有外部规范 `new-project-workflow.md`（agent 新建项目标准流程，原文照录；与 AGENTS.md 冲突时以 AGENTS.md 为准）。
- `tech/`：技术设计（tech-design.md）、架构手册（architecture.md，依赖方向 §2）、接口契约（api-contract.md，随里程碑追加）、技术债清单（debt.md，App 结构体与超长函数的现状与拆法草案，决策 #129）。
- `design/`：界面任务按 ui-baseline.md 逐行打勾；动效按 motion-spec.md 编号打勾（证据口径 = 决策 #48）。
- `reference/`：卡牌 md（1829 份，按国别目录）+ AI 索引 9 件 + 旧版对照；第三级材料按需查，入口 reference/INDEX.md。

## 不要读的

- `reference/cards-md/` 全文：1829 个卡牌 md 是逐字保真的内容数据，查单卡按需开。
- `archive/`（不入库）：归档区只读，开工、检索、同步一律跳过。

## 新会话读取顺序

1. `AGENTS.md`（仓库根）
2. 本文件 + `current-state.md`
3. `plan/INDEX.md`「进行中与待过目」区领任务（不入库）
4. 命中的专项文档与任务分册（细节见分流表）
