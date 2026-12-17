//! kz-core · 领域层：官方数据模型 / 加载 / 内存索引（T05）。
//!
//! 平台无关纪律（决策 #27）：本 crate 零 std::fs、零时钟、零随机——数据一律 `impl Read`
//! 进出，文件句柄由调用方（kz-store / bin / 测试）打开。
//!
//! 后续（T09 起，勿在本层提前实现）：卡组规则引擎（39 主卡 + 总部占位 1、盟国必选且
//! ≠ 主国、同名铁4铜3银2金1、盟国 ≤12 无金卡——决策 #30）与 `%%` 卡组码 / 文本卡表
//! 编解码；行为基线 = 旧库 90 项单测期望值移植为测试。

pub mod analysis;
pub mod board;
pub mod deck;
pub mod deck_image;
pub mod deckcode;
pub mod diy;
pub mod error;
pub mod export;
pub mod filter;
pub mod index;
pub mod loader;
pub mod model;
pub mod packs;
pub mod random;
pub mod settings;
pub mod sha256;

pub use error::KzError;
pub use filter::{
    cost_bucket, has_relation_flag, nation_from_label, nation_label, rarity_from_label,
    rarity_label, search_hits, search_matches, search_matches_entry, series_rank, sort_entry_hits,
    sort_hits, sort_series_newest_first, CategoryFilter, Dim, FilterState, SortKey,
    COST_BUCKET_MAX, NON_RELEASE_SERIES, RELATION_LABELS, SERIES_ORDER,
};
pub use index::OfficialData;
pub use loader::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
};
pub use model::{Card, Category, Hq, Nation, Rarity, Relation};
pub use random::{random_buildable_card, random_buildable_sample, Rng};

/// T18：DIY 卡模型 + 统一「卡片视图」（M9 前只有模型，无数据源）。
pub use diy::{CardEntry, DiyCard};

/// T63：数据分析引擎基础层——起手/调度分布（F1/F2/F3/F26/F27/F30-E[d]）；
/// T64：调度层单趟 DP 与指标（series_dp / metrics / core_for_hand）；
/// T65：检索（F35）、多路线容斥（F36）与 `compute` 主入口（组装 + 自检）。
/// 公式对照表见 [`analysis`] 模块头，金样对拍 crates/kz-core/tests/analysis_golden.rs。
pub use analysis::{
    compute, core_for_hand, metrics_from_table, mulligan_distribution, retrieval_series, series_dp,
    start_distribution, AnalysisError, ComputeOutput, ComputeParams, DeckSpec, DrawOf, HandCore,
    HandDist, HandSide, Metrics, Strategy,
};
/// T54：测评白板模型与默认标题（对象字段语义 = 旧版 boards.js，决策 #105）。
pub use board::{next_default_title, Board, BoardData, BoardObject, ShapeKind, COLOR_BLACK};
/// T25：卡组模型与默认名；T26：设置键表（唯一事实源，kz-app hotkeys 由它生成）。
pub use deck::{
    card_kind_rank, cost_curve, deck_cover_pick, deck_search_hits, nation_line, next_default_name,
    ordered_entries, split_entries, CostCurve, Deck, DECK_CAP_TOTAL, MODE_DIY, MODE_OFFICIAL,
};
/// T45：卡组图版式规划（纯函数；像素合成在 kz-media）。
pub use deck_image::{
    deck_image_slots, hq_label, DeckImageSlot, DECK_IMAGE_CELLS, DECK_IMAGE_COLS, DECK_IMAGE_ROWS,
    HQ_LABEL_CHARS,
};
/// T41/T42：`%%` 卡组码与文本卡表编解码（决策 #95 口径）；T80：DIY 段生成 / 解析。
pub use deckcode::{
    build_code, build_code_with_diy, diy_code_counts, format_text, format_text_with_diy,
    nation_code, nation_en, nation_from_code, nation_from_en, parse_code, parse_diy_segment,
    parse_text, CodeError, DeckText, DiyTextLine, ParsedCode, ParsedText, TextError, DIY_CODE_SEP,
    DIY_SEG,
};
pub use settings::{default_shortcuts, keys as setting_keys, validate_shortcuts, validate_value};
/// T59：白板外部图片内容指纹（手写实现，见 [`sha256`]）。
pub use sha256::sha256_hex;
