# 变更日志 · changelog

> 一句话用途：每个任务合入在 Unreleased 记一行——「无聊、可预期、准确」；里程碑收口时把 Unreleased 改为版本号小节并新开空 Unreleased。
> 2026-12-20 起用（决策 #137）；此前历史看 git 提交信息（提交信息即流水，决策 #124）。

## Unreleased

- docs(reference): 新增 rules-md/ 官方规则参考册 5 册＋INDEX——对局流程／战场战斗／卡牌构筑／关键词词典／国家模式，来源三档标注＋反方评审，口径＝2026-12-08 Call to Arms 后现行版（采集 2027-01-01）。
- docs: 文档体系统一第二批——docs/ 平铺为单层（_INDEX / tech / api-contract / debt / ui-baseline / motion-spec / roadmap），current-state 分流取消，新增 process.md 与 changelog.md（决策 #137）。
- docs: 文档体系统一第一批——136 条 ADR 合并为 docs/decisions.md 通览表，gotchas 瘦身至 199 行，校验脚本重写决策与 <200 行断言（决策 #137 前置）。
- docs(spec): 收录外部规范《起步与运行指南（给 agent）》为 docs/spec/new-project-workflow.md，作为文档结构与流程依据。
- docs: 设计 tokens 唯一落点表述同步 kz-sw（决策 #136 垫片方案）。
- feat(api): 白板 PNG 导出实装——渲染链下沉 kz-sw，`format=png` 从恒 501 放开为正式实现（决策 #136）。
