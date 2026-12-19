# docs/reference/ · 第三级参考材料

> 一句话用途：非运行时的内容型参考材料——卡牌 md 数据库、AI 索引、旧版对照；按需查单个条目，不要全库通读。

## 结构图（本目录）

```
docs/reference/
├── INDEX.md       本文件
├── cards-md/      卡牌 md 数据库：1829 个 md；11 个国别目录（01德国 … 11中立）下按类别分子目录，
│                  另有关键词 / 标签 / 系列 / 类别 / 总部 / 卡组（样例）与各报告——目录保持中文原名属内容例外
├── ai-index/      AI 索引 9 件：cards.index / cards.text jsonl、relations.jsonl、schema、keywords、
│                  tags、paths、deck-rules、diy_hqs
└── legacy-map.md  旧版对照：旧库结构 → 本仓路径映射
```

## 简要说明

- 查一张卡：`cards-md/` 进对应国别目录（01德国 … 11中立），再按类别子目录（如 5费）找 md；文件名即卡名（内容型命名例外，禁改名）。
- 查一个卡组样例：公开样例「宇 宙 苏」在 `cards-md/卡组/宇 宙 苏.txt`。
- 依赖这里的测试：`kz-core/tests/deckcode.rs`、`kz-core/tests/deck_image_slots.rs`、`kz-api/tests/contract.rs`、`kz-app/tests/deck_image_export.rs` 都以「宇 宙 苏.txt」为实样文件。
- 来源与口径：决策 #100 从 data/ 迁出的纯资料件；内容逐字保真（`tools/check/check_sync.ps1` 内容豁免区），改写即失真。
- 定位：第三级参考材料，按需读，不要全库通读；运行时只读 AI 索引的两件在 `data/AI索引_ai-index/`（见 data/INDEX.md）。
