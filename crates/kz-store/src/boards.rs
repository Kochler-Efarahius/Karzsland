//! boards 增删改查（T54）。行 ↔ [`kz_core::board::Board`] 转换；软删行不出现在
//! 列表/详情；标签顺序 = sort_order 升序（§9.2）。删除进回收站 / 恢复 / 彻底删是
//! T61 的活，本任务先落软删字段本身（deleted_at 置时刻）。

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension, Row};

use kz_core::board::BoardData;
use kz_core::{next_default_title, Board};

use crate::db::{now_iso, Error, Result, Store};

/// 白板 id：时间纳秒 + 进程内序号（与卡组 id 同法，前缀 b）。
pub fn new_board_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("b{nanos:032x}{seq:04x}")
}

const BOARD_COLS: &str = "id, title, data_json, sort_order, created_at, updated_at";

impl Store {
    /// 新建白板行（id 冲突视为程序错误——[`new_board_id`] 保证单机唯一）。
    pub fn board_insert(&mut self, board: &Board) -> Result<()> {
        let data_json = data_json(board)?;
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO boards(id, title, data_json, sort_order, created_at, updated_at, \
                 deleted_at) VALUES(?1,?2,?3,?4,?5,?6,NULL)",
                params![
                    board.id,
                    board.title,
                    data_json,
                    board.sort_order,
                    board.created_at,
                    board.updated_at,
                ],
            )?;
            Ok(())
        })
    }

    /// 全列覆盖更新（不含 created_at）；`now` = 新 updated_at（[`super::db::now_iso`]）。
    /// 改名（标签栏）与自动保存（T60 整板 data_json）都走它。
    pub fn board_update(&mut self, board: &Board, now: &str) -> Result<()> {
        let data_json = data_json(board)?;
        self.write_tx(|conn| {
            let n = conn.execute(
                "UPDATE boards SET title=?2, data_json=?3, sort_order=?4, updated_at=?5 \
                 WHERE id=?1 AND deleted_at IS NULL",
                params![board.id, board.title, data_json, board.sort_order, now],
            )?;
            if n == 0 {
                return Err(Error::NotFound(format!("白板 {}", board.id)));
            }
            Ok(())
        })
    }

    /// 软删（deleted_at 置时刻，决策 #22 留痕 = tracing 日志）；回收站快照/恢复 T61 接。
    pub fn board_delete(&mut self, id: &str, now: &str) -> Result<()> {
        let title: String = self
            .conn()
            .query_row(
                "SELECT title FROM boards WHERE id=?1 AND deleted_at IS NULL",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::NotFound(format!("白板 {id}")))?;
        self.write_tx(|conn| {
            conn.execute(
                "UPDATE boards SET deleted_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, now],
            )?;
            Ok(())
        })?;
        tracing::info!(board_id = %id, board_title = %title, at = %now, "board deleted");
        Ok(())
    }

    /// 单块活动白板（软删行视同不存在）。
    pub fn board_get(&self, id: &str) -> Result<Option<Board>> {
        self.conn()
            .query_row(
                &format!("SELECT {BOARD_COLS} FROM boards WHERE id = ?1 AND deleted_at IS NULL"),
                params![id],
                board_from_row,
            )
            .optional()
            .map_err(Error::from)
    }

    /// 全部活动白板，按标签顺序（sort_order 升序；同序按创建先后稳定）。
    pub fn board_list(&self) -> Result<Vec<Board>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {BOARD_COLS} FROM boards WHERE deleted_at IS NULL \
             ORDER BY sort_order, created_at, id"
        ))?;
        let rows = stmt.query_map([], board_from_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    /// 下一个默认标题「测评白板 N」（活动标题里最大号 +1，规则在 kz-core 纯函数）。
    pub fn board_next_default_title(&self) -> Result<String> {
        let mut stmt = self
            .conn()
            .prepare("SELECT title FROM boards WHERE deleted_at IS NULL")?;
        let titles = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(next_default_title(&titles))
    }

    /// 第一次进白板页的兜底（任务卡步骤 4）：无活动白板时自动建一块空白板
    /// 「测评白板 N」；已有则返回标签顺序第一块。时间戳 = 当前时刻（实机路径，
    /// 坑 #74 允许）。
    pub fn ensure_default_board(&mut self) -> Result<Board> {
        if let Some(first) = self.board_list()?.into_iter().next() {
            return Ok(first);
        }
        let now = now_iso();
        let board = Board {
            id: new_board_id(),
            title: self.board_next_default_title()?,
            data: BoardData::default(),
            sort_order: 0,
            created_at: now.clone(),
            updated_at: now,
        };
        self.board_insert(&board)?;
        Ok(board)
    }
}

fn data_json(board: &Board) -> Result<String> {
    serde_json::to_string(&board.data).map_err(|e| Error::BadData(e.to_string()))
}

fn board_from_row(r: &Row<'_>) -> rusqlite::Result<Board> {
    let data_json: String = r.get("data_json")?;
    let data = serde_json::from_str(&data_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(Board {
        id: r.get("id")?,
        title: r.get("title")?,
        data,
        sort_order: r.get("sort_order")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}
