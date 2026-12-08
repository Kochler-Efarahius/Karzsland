//! kz-store · 存储层（占位）
//!
//! 规划内容：
//! - 官方库只读：`data/official/kards.sqlite`（表 cards / card_keywords / card_relations / metadata，
//!   注意表名是 card_relations 不是 relations）
//! - 用户库可写：`data/user/user.db`，SCHEMA_VERSION 6 同构新建
//!   （settings / decks / deck_cards / boards / board_links / board_assets / analysis_states /
//!    diy_cards / diy_codes / diy_versions / diy_templates / diy_nations / diy_keywords /
//!    diy_packs / trash / schema_migrations；删除为软删，回收站统一在 trash 表）
//! - 每日自动备份（保留 7 份）+ 手动备份（另 7 份）+ 恢复前安全副本
