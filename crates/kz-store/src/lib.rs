//! kz-store · 存储层（占位）
//!
//! 规划内容（v3 重设计，不复刻旧版 16 表）：
//! - 官方数据加载：`data/官方导出_official/cards.jsonl` 内存载入 + 索引（决策 #7，不依赖 SQLite 查官方库；
//!   同目录 kards.sqlite 仅存档备查，表名 card_relations 不是 relations）
//! - 用户库可写：`用户数据_user/user.db`（SQLite，从零三表：meta / settings / decks，
//!   卡组内容 cards_json 整存整取，决策 #19；SCHEMA_VERSION 从 1 起 + 顺序迁移函数）
//! - 数据安全基线（决策 #22）：启动滚动安全副本 ×3（用户数据_user/backups/）+ WAL/事务 +
//!   打开失败自动从副本恢复 + 删除留痕
