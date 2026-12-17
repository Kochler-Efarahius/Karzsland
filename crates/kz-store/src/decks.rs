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
        self.write_tx(|conn| insert_deck_in_tx(conn, deck, &deck.created_at))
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

    /// 软删（deleted_at 置时刻）+ 回收站快照（T50：同事务写 trash，恢复/彻底删除的后盾）；
    /// 留痕 = tracing 日志（决策 #22 删除留痕）。
    pub fn deck_delete(&mut self, id: &str, now: &str) -> Result<()> {
        let deck = self
            .deck_get(id)?
            .ok_or_else(|| Error::NotFound(format!("卡组 {id}")))?;
        let payload = serde_json::to_string(&deck).map_err(|e| Error::BadData(e.to_string()))?;
        self.write_tx(|conn| {
            conn.execute(
                "UPDATE decks SET deleted_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, now],
            )?;
            conn.execute(
                "INSERT INTO trash(id, kind, name, payload, deleted_at)
                 VALUES(?1, 'deck', ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   kind='deck', name=?2, payload=?3, deleted_at=?4",
                params![id, deck.name, payload, now],
            )?;
            Ok(())
        })?;
        tracing::info!(deck_id = %deck.id, deck_name = %deck.name, at = %now, "deck deleted");
        Ok(())
    }

    /// 回收站条目（T50 列卡组、T61 起含白板）：轻量行，新→旧。`kind` 供界面分组
    /// 与恢复/彻底删除的分流（`deck` / `board`）。
    pub fn trash_list(&self) -> Result<Vec<TrashEntry>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, kind, name, deleted_at FROM trash \
             ORDER BY deleted_at DESC, id DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(TrashEntry {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    deleted_at: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// 恢复（T50 卡组、T61 起含白板、T81 起 DIY 卡）：按 kind 分流回原表 + trash 行
    /// 删除（同事务；id 唯一不冲突）。快照先解析成原类型校验（坏快照不写库）；
    /// 白板行回活走 [`crate::boards::board_trash_restore_in_tx`]，DIY 行回活走
    /// [`crate::diy::diy_trash_restore_in_tx`]。卡组行回活遇未删除同名 →
    /// [`kz_core::packs::unique_name`] 改「(2)」后恢复（fix-B6a 任务 4，与 zip
    /// 导入通道口径统一；无重名原名恢复）。
    pub fn trash_restore(&mut self, id: &str) -> Result<()> {
        let (kind, payload): (String, String) = self
            .conn()
            .query_row(
                "SELECT kind, payload FROM trash WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("回收站条目 {id}")))?;
        let name = self.write_tx(|conn| {
            let name = if kind == crate::boards::TRASH_KIND_BOARD {
                let board: kz_core::Board =
                    serde_json::from_str(&payload).map_err(|e| Error::BadData(format!("{e}")))?;
                crate::boards::board_trash_restore_in_tx(conn, &board)?;
                board.title
            } else if kind == crate::diy::TRASH_KIND_DIY {
                let card: kz_core::diy::DiyCardFull =
                    serde_json::from_str(&payload).map_err(|e| Error::BadData(format!("{e}")))?;
                crate::diy::diy_trash_restore_in_tx(conn, id)?;
                card.name
            } else {
                // 恢复遇未删除同名卡组 → zip 导入同款 `unique_name` 改「(2)」
                //（fix-B6a 任务 4，A7 挂账拍板 A：两条「进库」路径口径统一）。
                // 决策 #76「软删名号复用」只关于默认名编号，此处不动。
                deck_trash_restore_in_tx(conn, id)?
            };
            conn.execute("DELETE FROM trash WHERE id = ?1", params![id])?;
            Ok(name)
        })?;
        tracing::info!(entry_id = %id, %kind, %name, "trash restored");
        Ok(())
    }

    /// 彻底删除（T50 卡组、T61 起含白板、T81 起 DIY 卡）：原表行 + trash 行一起删
    /// （调用方先二次确认）。白板分支连 board_assets 行一起删，事务提交后整删图片
    /// 目录（[`crate::boards::remove_board_images_dir`]，失败仅日志）；DIY 分支连
    /// diy_codes / diy_versions 行一起删（[`crate::diy::diy_trash_purge_in_tx`]），
    /// 事务提交后清码派生文件（[`crate::diy::Store::remove_diy_card_files`]）。
    /// 卡组分支连带删 analysis_states 行（T71——彻底删除不留孤儿参数行）。
    pub fn trash_purge(&mut self, id: &str) -> Result<()> {
        let kind: String = self
            .conn()
            .query_row("SELECT kind FROM trash WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("回收站条目 {id}")))?;
        self.write_tx(|conn| {
            if kind == crate::boards::TRASH_KIND_BOARD {
                crate::boards::board_trash_purge_in_tx(conn, id)?;
            } else if kind == crate::diy::TRASH_KIND_DIY {
                crate::diy::diy_trash_purge_in_tx(conn, id)?;
            } else {
                conn.execute("DELETE FROM decks WHERE id = ?1", params![id])?;
                crate::Store::analysis_state_delete_in_tx(conn, id)?;
            }
            conn.execute("DELETE FROM trash WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        if kind == crate::boards::TRASH_KIND_BOARD {
            crate::boards::remove_board_images_dir(self.images_root(), id);
        }
        if kind == crate::diy::TRASH_KIND_DIY {
            self.remove_diy_card_files(id);
        }
        tracing::info!(entry_id = %id, %kind, "trash purged");
        Ok(())
    }

    /// 全部恢复（T50 / #101④；T61 起含白板、T81 起 DIY 卡）：处理条目数返回
    /// （toast 报数用）。卡组条目与单条恢复走同一份同名改名（fix-B6b-2 任务 5，
    /// fix-B6a 挂账的另一半）——批量内逐套过 [`deck_trash_restore_in_tx`]，
    /// 同批多套同名一起恢复也逐套错开「(2)/(3)」，不再并存。
    pub fn trash_restore_all(&mut self) -> Result<usize> {
        let entries = self.trash_with_boards()?;
        self.write_tx(|conn| {
            for (e, board) in &entries {
                match board {
                    Some(b) => crate::boards::board_trash_restore_in_tx(conn, b)?,
                    None if e.kind == crate::diy::TRASH_KIND_DIY => {
                        crate::diy::diy_trash_restore_in_tx(conn, &e.id)?;
                    }
                    None => {
                        deck_trash_restore_in_tx(conn, &e.id)?;
                    }
                }
                conn.execute("DELETE FROM trash WHERE id = ?1", params![e.id])?;
            }
            Ok(())
        })?;
        Ok(entries.len())
    }

    /// 全部彻底删除（T50 / #101④；T61 起含白板、T81 起 DIY 卡）：调用方先二次确认。
    /// 白板的图片目录 / DIY 卡的码派生文件在事务提交后清（失败仅日志）。卡组分支
    /// 连带删 analysis_states 行（T71）。
    pub fn trash_purge_all(&mut self) -> Result<usize> {
        let entries = self.trash_list()?;
        self.write_tx(|conn| {
            for e in &entries {
                if e.kind == crate::boards::TRASH_KIND_BOARD {
                    crate::boards::board_trash_purge_in_tx(conn, &e.id)?;
                } else if e.kind == crate::diy::TRASH_KIND_DIY {
                    crate::diy::diy_trash_purge_in_tx(conn, &e.id)?;
                } else {
                    conn.execute("DELETE FROM decks WHERE id = ?1", params![e.id])?;
                    crate::Store::analysis_state_delete_in_tx(conn, &e.id)?;
                }
                conn.execute("DELETE FROM trash WHERE id = ?1", params![e.id])?;
            }
            Ok(())
        })?;
        for e in entries
            .iter()
            .filter(|e| e.kind == crate::boards::TRASH_KIND_BOARD)
        {
            crate::boards::remove_board_images_dir(self.images_root(), &e.id);
        }
        for e in entries
            .iter()
            .filter(|e| e.kind == crate::diy::TRASH_KIND_DIY)
        {
            self.remove_diy_card_files(&e.id);
        }
        Ok(entries.len())
    }

    /// （私有）trash 轻量行 + 白板条目的预解析快照——恢复批在进事务前整体校验，
    /// 坏快照一条 = 整批拒绝不写库（deck 快照不在列表路径解析，恢复行内现解）。
    fn trash_with_boards(&self) -> Result<Vec<(TrashEntry, Option<kz_core::Board>)>> {
        self.trash_list()?
            .into_iter()
            .map(|e| {
                let board = if e.kind == crate::boards::TRASH_KIND_BOARD {
                    let payload: String = self.conn().query_row(
                        "SELECT payload FROM trash WHERE id = ?1",
                        params![e.id],
                        |r| r.get(0),
                    )?;
                    Some(
                        serde_json::from_str::<kz_core::Board>(&payload)
                            .map_err(|err| Error::BadData(format!("{err}")))?,
                    )
                } else {
                    None
                };
                Ok((e, board))
            })
            .collect()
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

    /// 下一个 DIY 默认名「{主国}DIY卡组 N」（全库全局号 +1，T98 / #91⑤）。
    pub fn deck_next_default_diy_name(&self, nation: kz_core::Nation) -> Result<String> {
        let mut stmt = self
            .conn()
            .prepare("SELECT name FROM decks WHERE deleted_at IS NULL")?;
        let names = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(kz_core::deck::next_default_diy_name(&names, nation))
    }

    /// T98 分类迁移落库（#91，只改名字不写 mode——mode 是用户显式状态）：全表（含软删行）
    /// 读出 → kz-core `migrate_deck_names` 就地重算默认名形态 → 变更行只 UPDATE name
    /// （**不 bump updated_at**，#91⑤）。幂等：无变更零写入，返回 0。
    pub fn migrate_deck_classification(&mut self, data: &kz_core::OfficialData) -> Result<usize> {
        let patches = {
            let mut stmt = self
                .conn()
                .prepare(&format!("SELECT {DECK_COLS} FROM decks"))?;
            let mut decks = stmt
                .query_map([], deck_from_row)?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            kz_core::deck::migrate_deck_names(&mut decks, data)
        };
        let n = patches.len();
        if n > 0 {
            self.write_tx(|conn| {
                for (id, name) in &patches {
                    conn.execute("UPDATE decks SET name=?2 WHERE id=?1", params![id, name])?;
                }
                Ok(())
            })?;
        }
        Ok(n)
    }

    /// 克隆（T48 / T52 接口共用一份逻辑）：复制卡表与全部字段，新 id + 克隆名序号
    /// （[`kz_core::deck::next_clone_name`]），created/updated = `now`（排序排最前）。
    /// 返回新卡组。
    pub fn deck_clone(&mut self, id: &str, now: &str) -> Result<Deck> {
        let src = self
            .deck_get(id)?
            .ok_or_else(|| Error::NotFound(format!("卡组 {id}")))?;
        let list = self.deck_list()?;
        let mut d = src;
        d.id = new_deck_id();
        d.name = kz_core::deck::next_clone_name(
            &list.iter().map(|x| x.name.clone()).collect::<Vec<_>>(),
            &d.name,
        );
        d.created_at = now.to_owned();
        d.updated_at = now.to_owned();
        self.deck_insert(&d)?;
        Ok(d)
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

/// INSERT 一行 decks（[`Store::deck_insert`] 与包导入 T51 事务内共用一份 SQL——
/// 两处各写一遍必然漂移）。`updated_at` 由调用方给：新建 = `created_at`，
/// 包导入 = 批次时刻。
pub(crate) fn insert_deck_in_tx(
    conn: &rusqlite::Connection,
    deck: &Deck,
    updated_at: &str,
) -> Result<()> {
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
            updated_at,
        ],
    )?;
    Ok(())
}

fn cards_json(deck: &Deck) -> Result<String> {
    serde_json::to_string(&deck.cards).map_err(|e| Error::BadData(e.to_string()))
}

/// trash 卡组行回活（事务内共用一份：[`Store::trash_restore`] 单条 +
/// [`Store::trash_restore_all`] 批量——fix-B6a 任务 4 + fix-B6b-2 任务 5）：
/// 快照解析成 Deck 校验（坏快照不写库）→ 收集活动同名（`deleted_at IS NULL`，
/// 不含本行）→ zip 导入同款 [`kz_core::packs::unique_name`] 改「(2)」→
/// `deleted_at` 复位 + 写回新名，返回恢复后的名字。批量路径逐套过这里：先恢复
/// 进库的名立即出现在 `deleted_at IS NULL` 里，同批多套同名逐套错开不并存。
pub(crate) fn deck_trash_restore_in_tx(conn: &rusqlite::Connection, id: &str) -> Result<String> {
    let payload: String = conn.query_row(
        "SELECT payload FROM trash WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let deck: Deck = serde_json::from_str(&payload).map_err(|e| Error::BadData(format!("{e}")))?;
    let mut taken: std::collections::BTreeSet<String> = {
        let mut stmt =
            conn.prepare("SELECT name FROM decks WHERE deleted_at IS NULL AND id <> ?1")?;
        let rows = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows.into_iter().collect()
    };
    let name = kz_core::packs::unique_name(&deck.name, &mut taken);
    conn.execute(
        "UPDATE decks SET deleted_at = NULL, name = ?2 WHERE id = ?1",
        params![id, name],
    )?;
    Ok(name)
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

/// 回收站条目（T50）：列表用轻量行（payload 不出 store——恢复在 store 内解释）。
/// `kind` = `deck` / `board`（T61 白板接入；DIY 随 T81 再扩）。
#[derive(Debug, Clone, PartialEq)]
pub struct TrashEntry {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub deleted_at: String,
}
