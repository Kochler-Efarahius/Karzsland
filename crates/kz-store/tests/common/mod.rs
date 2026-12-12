//! 集成测试公共件：临时库路径 + 标准卡组构造（T25/T26 共用）。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use kz_core::{Deck, Nation, MODE_OFFICIAL};

/// 每测试独立临时目录（cargo test 同进程并发：pid + tag + 纳秒防撞）。
pub fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "kz-store-test-{}-{tag}-{nanos}",
        std::process::id()
    ))
}

/// 标准 deck（可再改字段）；id 由调用方赋（new_deck_id / 手工指定）。各测试目标按需取用。
#[allow(dead_code)]
pub fn deck(id: &str, name: &str, created_at: &str) -> Deck {
    Deck {
        id: id.to_string(),
        name: name.to_string(),
        mode: MODE_OFFICIAL.to_string(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: None,
        cards: Default::default(),
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: created_at.to_string(),
        updated_at: created_at.to_string(),
    }
}
