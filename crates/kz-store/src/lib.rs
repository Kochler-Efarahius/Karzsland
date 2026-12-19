//! kz-store · 存储层
//!
//! - 用户库可写：`userdata/user.db`（旧名 `用户数据_user` 存在则沿用；
//!   SQLite；打开路径由调用方注入，平台无关）
//!   表随里程碑增量迁移（meta / settings / decks / trash / boards / board_assets /
//!   analysis_states），聚合内部用 JSON 列整存整取（决策 #19、#20）
//!   schema 迭代 = meta.schema_version + 顺序迁移函数（见 [`db`]）
//! - 数据安全基线（决策 #22）：全部写入走事务；启动安全副本 / 坏库自愈在 T26 接入

pub mod analysis;
pub mod backup;
pub mod boards;
pub mod db;
pub mod decks;
pub mod diy;
pub mod packs;
pub mod settings;

pub use backup::{
    backup_valid, create_backup, daily_backup_needed, daily_backup_needed_full, images_zip_path,
    list_backups, prune_backups, restore, today_utc, BackupItem, BackupKind, RestoreReport,
    BACKUP_KEEP,
};
pub use boards::{new_board_id, BoardAsset};
pub use db::{now_iso, open_user_db, Error, OpenReport, Result, Store};
pub use decks::{new_deck_id, TrashEntry};
pub use diy::{diy_zip_probe, DiyZipProbe};
pub use packs::{
    import_needs_confirm, pack_probe, ImportReport, ImportedDeck, PackProbe, IMPORT_CONFIRM_BYTES,
};
