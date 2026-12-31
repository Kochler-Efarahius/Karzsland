---
最后核对：2026-12-20
状态：✅ 维护中（新文档必须先在这里登记一行，否则对任何会话都不存在）
---

# docs/ · 文档索引（_INDEX）

> 一句话用途：入库文档的唯一入口——每份文档一行「一句话用途 + 何时读」，加「做什么任务读什么」分流表。新会话必读 = 本文件 + `docs/process.md`（合计 ≤200 行），不要全库通读。

## 文档索引（docs/ 现行全部文件）

| 文档 | 一句话用途 | 何时读 |
|---|---|---|
| `_INDEX.md` | 本文件：索引 + 分流表 | 新会话开工、找文档 |
| `process.md` | 项目心跳：当前任务 / 下一步 / 阻塞 三行 + 挂账指针 | 每次恢复现场；停下前更新 |
| `roadmap.md` | 里程碑定义、完成定义与状态（唯一现行版） | 排期、收口对照、报进度 |
| `decisions.md` | 决策通览表：一行一条、只增不删，正文在只读归档 | 查「为什么这么做」；新增决策追加一行 |
| `tech.md` | 架构分层与依赖方向、质量目标执行、技术约定与防线、禁区 | 动代码前；新依赖 / 新 crate / 改架构 |
| `api-contract.md` | 接口契约正文：通用约定 + 八册一览 | 改接口（先改契约再动代码） |
| `api-contract.reference.md` | 接口契约参考件：八册端点全文与 curl 实证 | 写 / 改具体端点、对契约测试时按册查 |
| `debt.md` | 结构性债务清单：现状、拆法草案、回归面 | 拆 App / 长函数等结构性债务前 |
| `gotchas.md` | 踩坑全量记录，按主题分十节（编号永不复用） | 排错时查对应主题节 |
| `ui-baseline.md` | 界面逐项对照清单（方案 A） | 界面任务收口时逐行打勾 |
| `ui-baseline.reference.md` | 界面参考件：样机没画状态的补设计对照表 | 界面任务开工前查缺的状态 |
| `motion-spec.md` | 动效逐项清单 M-01–M-23（时长 / 缓动 / 档位） | 界面任务收口时按编号打勾 |
| `extending.md` | 扩编指南：落点 / 命名 / 预算 / 归档 / 模板 / 收尾 | 加文档、建文件前必读 |
| `changelog.md` | 变更日志：Unreleased 常开，每任务合入记一行 | 任务收尾记一行；发版收口时定版 |
| `spec/product-spec.md` | 产品规格正文：定位、复刻口径、事实源、页面一览 | 加 / 改规则时查对应节 |
| `spec/product-spec.reference.md` | 产品规格参考件：逐页规格全文 + 验收标准 106 条 | 做任务时按页查规格与验收条目 |
| `spec/new-project-workflow.md` | 外部规范原文照录：文档结构与流程的依据 | 开发流程 / 文档结构问题（与 AGENTS.md 冲突时以 AGENTS.md 为准） |
| `reference/INDEX.md` | 第三级参考材料入口（卡牌 md 1829 份 + 官方规则册 5 册 + AI 索引 + 旧版对照） | 按需查单卡、官方规则、AI 索引、旧版对照 |

## 分流表：做什么任务读什么

| 任务 | 必读 | 按需 |
|---|---|---|
| 新会话开工 | AGENTS.md → 本文件 → process.md | plan/INDEX.md「进行中与待过目」（不入库） |
| 改界面 | ui-baseline.md（逐行打勾）+ motion-spec.md（按编号） | gotchas.md「界面与交互」「渲染与像素」节 |
| 加 / 改规则或数据字段 | spec/product-spec.md 对应节 → spec/product-spec.reference.md | tech.md；gotchas.md「数据与存储」节 |
| 动用户库 / 改接口 | api-contract.md（先改契约）→ api-contract.reference.md 对应册 | tech.md；gotchas.md「数据与存储」节 |
| 做数据分析 / DIY 制卡 | spec/product-spec.reference.md 对应页 | data/INDEX.md（diy-assets 素材与许可） |
| 拆结构性债务 | debt.md + 决策 #129/#99 | tech.md §防线 |
| 发布打包 | tools/INDEX.md「release/」一节 | 决策 #119；data/INDEX.md 更新流程 |
| 查某条决策 | decisions.md 按编号 | archive/2026-12-20-docs-unify/decisions/ 正文（只读，纯文本路径） |
| 排错 | gotchas.md 对应主题节 | tech.md |
| 调研 | plan/research/INDEX.md（调研登记表，不入库） | extending.md（调研底稿落点 / 归档判定） |
| 查 KARDS 官方规则 | reference/rules-md/ 对应分册（01–05，入口 rules-md/INDEX.md） | 04 册关键词速查表＋官方译名底本 |
| 新增文档 / 建文件 | extending.md | tools/check/ 两道校验 |
| 开发流程 / 新建项目规范 | spec/new-project-workflow.md | —— |

## 不要读的

- `reference/cards-md/` 全文：1829 个卡牌 md 是逐字保真的内容数据，查单卡按需开。
- `archive/`（不入库）：归档区只读，开工、检索、同步一律跳过；仅点名追溯时进入。
