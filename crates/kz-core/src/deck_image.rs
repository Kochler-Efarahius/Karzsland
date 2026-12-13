//! 卡组图版式规划（T45，纯函数零 IO）：卡组 → 4×10 = 40 格「每格放什么」。
//!
//! 像素合成在 kz-media（`deck_image.rs`）；本层只产出槽位序，依赖方向纪律
//! （core / media 互不依赖）由此保持。口径 = 决策 #95② 与需求方 2026-12-14 答复：
//! 费用从低到高、同费用按卡名；`mode = diy` 的卡组总部排第 1 格、卡从第 2 格起，
//! 官方卡组总部排最后 1 格；不足格用空位线框补齐。

use crate::deck::{Deck, MODE_DIY};
use crate::index::OfficialData;
use crate::model::Nation;

pub const DECK_IMAGE_COLS: usize = 10;
pub const DECK_IMAGE_ROWS: usize = 4;
/// 一格一槽，恒 40（旧版把 40 格画满，T45 沿用）。
pub const DECK_IMAGE_CELLS: usize = DECK_IMAGE_COLS * DECK_IMAGE_ROWS;
/// HQ 标签里总部名最多几个字（旧版 `[:6]`）。
pub const HQ_LABEL_CHARS: usize = 6;

/// 单个卡位。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckImageSlot {
    /// 卡图格（卡 id；图片路径由调用方按数据根拼）。
    Card(String),
    /// 总部槽：线框 + 国家图标 + 「HQ · 名称」。
    Hq { nation: Nation, label: String },
    /// 空位：线框 + 国家图标。
    Blank { nation: Nation },
}

/// 卡组 → 40 个槽位（顺序即画序：从左到右、从上到下）。
pub fn deck_image_slots(deck: &Deck, data: &OfficialData) -> Vec<DeckImageSlot> {
    // 逐张展开，顺序 = 导出规范序（费用升序 / 同费按卡名 / 未知码末尾；`ordered_entries`）。
    // shortcut: DIY 卡费用/名称未接（M9 才有 DIY 库）——未知卡码排末尾、按 id 兜底。
    let copies: Vec<String> = crate::deck::ordered_entries(deck, data)
        .into_iter()
        .flat_map(|(id, n)| std::iter::repeat_n(id, n as usize))
        .collect();

    let hq = deck
        .hq_name
        .clone()
        .or_else(|| data.hq_default(deck.main_nation).map(str::to_owned));
    let max_cards = if hq.is_some() {
        DECK_IMAGE_CELLS - 1
    } else {
        DECK_IMAGE_CELLS
    };
    let diy = deck.mode == MODE_DIY;

    let mut slots = Vec::with_capacity(DECK_IMAGE_CELLS);
    let push_hq = |slots: &mut Vec<DeckImageSlot>| {
        if let Some(name) = &hq {
            slots.push(DeckImageSlot::Hq {
                nation: deck.main_nation,
                label: hq_label(name),
            });
        }
    };
    if diy {
        push_hq(&mut slots);
    }
    for id in copies.iter().take(max_cards) {
        slots.push(DeckImageSlot::Card(id.clone()));
    }
    // 官方卡组：总部钉在最后一格（不满 40 时空位在前补足），与旧版一致。
    let fill_to = if diy || hq.is_none() {
        DECK_IMAGE_CELLS
    } else {
        DECK_IMAGE_CELLS - 1
    };
    while slots.len() < fill_to {
        slots.push(DeckImageSlot::Blank {
            nation: deck.main_nation,
        });
    }
    if !diy {
        push_hq(&mut slots);
    }
    debug_assert_eq!(slots.len(), DECK_IMAGE_CELLS);
    slots
}

/// 「HQ · 名称」标签（总部名按字符截断到 [`HQ_LABEL_CHARS`]）。
pub fn hq_label(name: &str) -> String {
    let short: String = name.chars().take(HQ_LABEL_CHARS).collect();
    format!("HQ · {short}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hq_label_truncates_by_chars() {
        assert_eq!(hq_label("布良斯克"), "HQ · 布良斯克");
        assert_eq!(
            hq_label("斯大林格勒要塞"),
            "HQ · 斯大林格勒要",
            "截到 6 字（旧版 [:6]）"
        );
    }
}
