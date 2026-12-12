//! decks 增删改查（T25）。行 ↔ [`kz_core::Deck`] 转换；软删行不出现在列表/详情。
//! 国家列存中文标签（「苏联」，[`kz_core::deck::nation_to_col`]），卡表 = cards_json 整存。

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension, Row};

use kz_core::deck::{nation_from_col, nation_to_col};
use kz_core::{next_default_name, Deck};

use crate::db::{Error, Result, Store};

/// 卡组 id：时间纳秒 + 进程内序号（单机唯一；导入携 id 场景 T40 另议）。
pub fn new_deck_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("d{nanos:032x}{seq:04x}")
}

const DECK_COLS: &str = "id, name, mode, main_nation, ally_nation, hq_name, cards_json, \
                         cover_card_id, highlighted, main_cap, ally_cap, ally_gold_allowed, \
                         created_at, updated_at";

impl Store {
    /// 新建卡组行（id 冲突视为程序错误——[`new_deck_id`] 保证单机唯一）。
    pub fn deck_insert(&mut self, deck: &Deck) -> Result<()> {
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO decks(id, name, mode, main_nation, ally_nation, hq_name, cards_json, \
                 cover_card_id, highlighted, main_cap, ally_cap, ally_gold_allowed, \
                 created_at, updated_at, deleted_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,NULL)",
                params![
                    deck.id,
                    deck.name,
                    deck.mode,
                    nation_to_col(deck.main_nation),
                    nation_to_col(deck.ally_nation),
                    deck.hq_name,
                    cards_json(deck)?,
                    deck.cover_card_id,
                    deck.highlighted as i64,
                    deck.main_cap.map(i64::from),
                    deck.ally_cap.map(i64::from),
                    deck.ally_gold_allowed.map(|b| b as i64),
                    deck.created_at,
                    deck.created_at, // 新建时 updated_at = created_at
                ],
            )?;
            Ok(())
        })
    }

    /// 全列覆盖更新（不含 created_at）；`now` = 新 updated_at（[`super::db::now_iso`]）。
    pub fn deck_update(&mut self, deck: &Deck, now: &str) -> Result<()> {
        self.write_tx(|conn| {
            let n = conn.execute(
                "UPDATE decks SET name=?2, mode=?3, main_nation=?4, ally_nation=?5, hq_name=?6, \
                 cards_json=?7, cover_card_id=?8, highlighted=?9, main_cap=?10, ally_cap=?11, \
                 ally_gold_allowed=?12, updated_at=?13 WHERE id=?1 AND deleted_at IS NULL",
                params![
                    deck.id,
                    deck.name,
                    deck.mode,
                    nation_to_col(deck.main_nation),
                    nation_to_col(deck.ally_nation),
                    deck.hq_name,
                    cards_json(deck)?,
                    deck.cover_card_id,
                    deck.highlighted as i64,
                    deck.main_cap.map(i64::from),
                    deck.ally_cap.map(i64::from),
                    deck.ally_gold_allowed.map(|b| b as i64),
                    now,
                ],
            )?;
            if n == 0 {
                return Err(Error::NotFound(format!("卡组 {}", deck.id)));
            }
            Ok(())
        })
    }

    /// 软删（deleted_at 置时刻）；留痕 = tracing 日志（决策 #22 删除留痕）。
    pub fn deck_delete(&mut self, id: &str, now: &str) -> Result<()> {
        let deck = self
            .deck_get(id)?
            .ok_or_else(|| Error::NotFound(format!("卡组 {id}")))?;
        self.write_tx(|conn| {
            conn.execute(
                "UPDATE decks SET deleted_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, now],
            )?;
            Ok(())
        })?;
        tracing::info!(deck_id = %deck.id, deck_name = %deck.name, at = %now, "deck deleted");
        Ok(())
    }

    /// 单个活动卡组（软删行视同不存在）。
    pub fn deck_get(&self, id: &str) -> Result<Option<Deck>> {
        self.conn()
            .query_row(
                &format!("SELECT {DECK_COLS} FROM decks WHERE id = ?1 AND deleted_at IS NULL"),
                params![id],
                deck_from_row,
            )
            .optional()
            .map_err(Error::from)
    }

    /// 全部活动卡组，按更新时间新→旧（任务卡步骤 2）。
    pub fn deck_list(&self) -> Result<Vec<Deck>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {DECK_COLS} FROM decks WHERE deleted_at IS NULL \
             ORDER BY updated_at DESC, created_at DESC, id DESC"
        ))?;
        let rows = stmt.query_map([], deck_from_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    /// 下一个默认名称「{主国}卡组 N」（同名最大 +1，规则在 kz-core 纯函数）。
    pub fn deck_next_default_name(&self, nation: kz_core::Nation) -> Result<String> {
        let mut stmt = self
            .conn()
            .prepare("SELECT name FROM decks WHERE deleted_at IS NULL")?;
        let names = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(next_default_name(&names, nation))
    }

    /// 加 1 张卡（T31）：kz-core `can_add` 把关——违规 = [`Error::Rule`]，整次调用不写库
    /// （「能不能加」只认这一个出口，界面置灰与将来接口都走它）。返回卡组名供提示。
    pub fn deck_add_card(
        &mut self,
        id: &str,
        card: &kz_core::Card,
        data: &kz_core::OfficialData,
        now: &str,
    ) -> Result<String> {
        let mut deck = self
            .deck_get(id)?
            .ok_or_else(|| Error::NotFound(format!("卡组 {id}")))?;
        kz_core::deck::can_add(card, &deck, data, deck.card_count(&card.id))
            .map_err(Error::Rule)?;
        deck.add_card(&card.id, 1);
        self.deck_update(&deck, now)?;
        Ok(deck.name)
    }
}

fn cards_json(deck: &Deck) -> Result<String> {
    serde_json::to_string(&deck.cards).map_err(|e| Error::BadData(e.to_string()))
}

fn deck_from_row(r: &Row<'_>) -> rusqlite::Result<Deck> {
    let cards_json: String = r.get("cards_json")?;
    let cards = serde_json::from_str(&cards_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(6, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(Deck {
        id: r.get("id")?,
        name: r.get("name")?,
        mode: r.get("mode")?,
        main_nation: get_nation(r, "main_nation")?,
        ally_nation: get_nation(r, "ally_nation")?,
        hq_name: r.get("hq_name")?,
        cards,
        cover_card_id: r.get("cover_card_id")?,
        highlighted: r.get::<_, i64>("highlighted")? != 0,
        main_cap: r.get("main_cap")?,
        ally_cap: r.get("ally_cap")?,
        ally_gold_allowed: r
            .get::<_, Option<i64>>("ally_gold_allowed")?
            .map(|v| v != 0),
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

fn get_nation(r: &Row<'_>, col: &str) -> rusqlite::Result<kz_core::Nation> {
    let s: String = r.get(col)?;
    nation_from_col(&s).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("未知国家标签「{s}」").into(),
        )
    })
}
