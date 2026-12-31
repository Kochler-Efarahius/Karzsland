# docs/reference/ · 第三级参考材料

> 一句话用途：非运行时的内容型参考材料——卡牌 md 数据库、官方规则册、AI 索引、旧版对照；按需查单个条目，不要全库通读（运行时只读的两件在 `../../data/ai-index/`）。

## 结构图（本目录）

```
docs/reference/
├── INDEX.md       本文件
├── cards-md/      卡牌 md 数据库 1829 个：11 国别目录（01德国…11中立）→类别子目录，另有关键词/标签/系列/总部/卡组（样例）；中文原名属内容例外
├── rules-md/      KARDS 官方规则参考册 5 册＋INDEX：01 对局流程／02 战场战斗／03 卡牌构筑／04 关键词词典／05 国家模式；中文文件名属内容例外
├── ai-index/      AI 索引 9 件：cards.index/text jsonl、relations、schema、keywords、tags、paths、deck-rules、diy_hqs
└── legacy-map.md  旧库结构 → 本仓路径映射
```

## 简要说明

- 查卡：cards-md/ 进国别目录再按类别找 md，文件名即卡名禁改名；查卡组样例：`cards-md/卡组/宇 宙 苏.txt`（kz-core/kz-api/kz-app 多个测试以其为实样）。
- 查规则：rules-md/ 按分册查（口径＝2026-12-08 Call to Arms 后现行版，采集 2027-01-01）；关键词译名以 04 册官方底本为准；带 ⚠️ 的数字引用时保留警示。
- 内容自决策 #100 迁出后逐字保真（check_sync.ps1 内容豁免区），改写即失真。
