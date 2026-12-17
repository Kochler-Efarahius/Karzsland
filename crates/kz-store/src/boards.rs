//! boards 增删改查（T54）。行 ↔ [`kz_core::board::Board`] 转换；软删行不出现在
//! 列表/详情；标签顺序 = sort_order 升序（§9.2）。
//! T59：外部图片资产（board_assets 落盘 + 板内 sha256 去重）。
//! T61：软删写 trash 快照进回收站；恢复/彻底删在 [`crate::decks`] 的 trash 出口
//! 按 kind 分流到本模块的两个事务内小件。**修正口径（主智能体 2026-12-16，覆盖
//! T59 拍板）：软删（[`Store::board_delete`]）不动图片文件与 board_assets 行——
//! 回收站要可恢复，恢复后图片不能丢（旧版 `soft_delete` 同样不清文件）；只在
//! 彻底删除（trash purge 白板）时清 board_assets 行 + `images/<boardId>/` 目录。

use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension, Row};

use kz_core::board::{BoardData, BoardObject, CardObj, Size};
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

/// board_assets 资产 id：时间纳秒 + 进程内序号（前缀 a，[`new_board_id`] 同法）。
fn new_asset_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("a{nanos:032x}{seq:04x}")
}

/// 一条外部图片资产登记（board_assets 行；文件 = `images/<boardId>/<sha256>.<ext>`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardAsset {
    pub board_id: String,
    pub sha256: String,
    pub ext: String,
    pub byte_len: i64,
    pub created_at: String,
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

    /// 外部图片落盘 + 登记（T59 / 任务拍板口径）：文件 = `images/<boardId>/<sha256>.<ext>`
    /// 按板分目录、板内按内容 sha256 去重——同内容只存一份文件一行 board_assets；
    /// 行已存在但文件缺失（被外部清理）时补写文件。返回 true = 本次新登记了行。
    ///
    /// `bytes` 的 sha256 由调用方算好传入（kz-core [`kz_core::sha256_hex`]）；
    /// 文件内容 = 原始字节原样落盘（解码/格式校验在 kz-media，store 只管落盘与登记）。
    pub fn board_asset_put(
        &mut self,
        board_id: &str,
        sha256: &str,
        ext: &str,
        bytes: &[u8],
    ) -> Result<bool> {
        // 文件先行（幂等）。内容寻址名 + `.tmp` 原子换名（A1 审计 F3）：写一半的
        // 崩溃绝不留半截正式名文件；已存在但长度不符 = 旧版直写残留的半截文件，
        // 补写修复（内容寻址名 = 正确内容就是 `bytes`，长度不符即坏）。
        let dir = self.images_root().join(board_id);
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{sha256}.{ext}"));
        let stale = match std::fs::metadata(&file) {
            Ok(m) => m.len() != bytes.len() as u64,
            Err(_) => true,
        };
        if stale {
            let tmp = dir.join(format!("{sha256}.{ext}.tmp"));
            std::fs::write(&tmp, bytes)?;
            std::fs::rename(&tmp, &file)?;
        }
        // 行去重（旧版：SELECT id ... WHERE board_id=? AND sha256=? 同口径）。
        let existing: Option<String> = self
            .conn()
            .query_row(
                "SELECT id FROM board_assets WHERE board_id=?1 AND sha256=?2",
                params![board_id, sha256],
                |r| r.get(0),
            )
            .optional()?;
        if existing.is_some() {
            return Ok(false);
        }
        let now = now_iso();
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO board_assets(id, board_id, sha256, ext, byte_len, created_at) \
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    new_asset_id(),
                    board_id,
                    sha256,
                    ext,
                    bytes.len() as i64,
                    now
                ],
            )?;
            Ok(())
        })?;
        Ok(true)
    }

    /// 某板的图片资产登记行（created_at 升序 = 旧版 `_image_assets` 同排序）。
    pub fn board_asset_list(&self, board_id: &str) -> Result<Vec<BoardAsset>> {
        let mut stmt = self.conn().prepare(
            "SELECT board_id, sha256, ext, byte_len, created_at FROM board_assets \
             WHERE board_id=?1 ORDER BY created_at, sha256",
        )?;
        let rows = stmt.query_map(params![board_id], |r| {
            Ok(BoardAsset {
                board_id: r.get(0)?,
                sha256: r.get(1)?,
                ext: r.get(2)?,
                byte_len: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    /// 软删（deleted_at 置时刻）+ 回收站快照（T61，kind=`board`，[`super::decks::deck_delete`]
    /// 同款 upsert）；留痕 = tracing 日志（决策 #22）。**不动**图片文件与 board_assets
    /// 行（修正口径见模块头——软删可恢复，文件留着恢复才完整）。
    pub fn board_delete(&mut self, id: &str, now: &str) -> Result<()> {
        let board = self
            .board_get(id)?
            .ok_or_else(|| Error::NotFound(format!("白板 {id}")))?;
        let payload = serde_json::to_string(&board).map_err(|e| Error::BadData(e.to_string()))?;
        self.write_tx(|conn| {
            conn.execute(
                "UPDATE boards SET deleted_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, now],
            )?;
            conn.execute(
                "INSERT INTO trash(id, kind, name, payload, deleted_at)
                 VALUES(?1, 'board', ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   kind='board', name=?2, payload=?3, deleted_at=?4",
                params![id, board.title, payload, now],
            )?;
            Ok(())
        })?;
        tracing::info!(board_id = %board.id, board_title = %board.title, at = %now, "board deleted");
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

    /// 活动白板数（T84 顶栏四统计「白板数」）：轻量 COUNT，逐帧读安全（boards
    /// 表行数量级小）；顶栏统计要求随数据变化，不引缓存失效钩子链。
    pub fn board_count(&self) -> Result<usize> {
        self.conn()
            .query_row(
                "SELECT COUNT(*) FROM boards WHERE deleted_at IS NULL",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n as usize)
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

    /// 加一张卡牌对象进板（T61 接口先行 / T62 产品 66 与界面同一出口）：同一块板
    /// 里同一张卡不重复——重复 = [`Error::Rule`]（内文「已在这块白板里」），整次
    /// 调用不写库。落板默认 = 旧版 Fabric `scaleToWidth(220)` + 1:1.4 卡面比
    /// （kz-core [`CardObj`] 文档口径）、默认无描边。返回更新后的板。
    pub fn board_add_card(
        &mut self,
        id: &str,
        card_id: &str,
        pos: kz_core::board::Pt,
        rotation: f32,
        now: &str,
    ) -> Result<Board> {
        let mut board = self
            .board_get(id)?
            .ok_or_else(|| Error::NotFound(format!("白板 {id}")))?;
        if board
            .data
            .objects
            .iter()
            .any(|o| matches!(o, BoardObject::Card(c) if c.card_id == card_id))
        {
            return Err(Error::Rule(format!(
                "已在这块白板里（同一张卡不重复）：{card_id}"
            )));
        }
        board.data.objects.push(BoardObject::Card(CardObj {
            card_id: card_id.to_owned(),
            pos,
            size: Size { w: 220.0, h: 308.0 },
            rotation,
            color: None,
        }));
        self.board_update(&board, now)?;
        Ok(board)
    }
}

fn data_json(board: &Board) -> Result<String> {
    serde_json::to_string(&board.data).map_err(|e| Error::BadData(e.to_string()))
}

/// trash 表 `kind` 值：白板（T61；卡组 = `'deck'` 字面见 [`crate::decks`]，DIY 随
/// T81 再扩）。写侧 = [`Store::board_delete`] 的 upsert，读侧 = decks.rs trash 出口。
pub(crate) const TRASH_KIND_BOARD: &str = "board";

/// 回收站·白板恢复（T61，事务内，[`crate::decks::Store::trash_restore`] 按 kind 分流；
/// 快照已由调用方解析成 [`Board`] 校验过）：软删行回活。**只翻 deleted_at**——
/// title / data / sort_order 从未离开 boards 行，恢复即原样回原处（快照值 = 行值）；
/// 图片文件从未删，board_assets 行原样在。
pub(crate) fn board_trash_restore_in_tx(conn: &rusqlite::Connection, board: &Board) -> Result<()> {
    conn.execute(
        "UPDATE boards SET deleted_at = NULL WHERE id = ?1",
        params![board.id],
    )?;
    Ok(())
}

/// 回收站·白板彻底删除（T61，事务内，[`crate::decks::Store::trash_purge`] 按 kind 分流）：
/// boards 行 + board_assets 行一起删；trash 行由调用方删。图片目录
/// `images/<boardId>/` 由调用方在事务提交后整删（[`remove_board_images_dir`]——
/// 文件 IO 不进事务，失败仅日志不回滚，同 [`Store::board_delete`] 的备份纪律）。
pub(crate) fn board_trash_purge_in_tx(conn: &rusqlite::Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM boards WHERE id = ?1", params![id])?;
    conn.execute("DELETE FROM board_assets WHERE board_id = ?1", params![id])?;
    Ok(())
}

/// 整删一块板的图片目录（purge 路径共用）：目录不存在 = 无事；失败仅日志
/// （调用方已提交事务，不回滚——残留目录无引用路径可清，同备份失败不阻断使用）。
pub(crate) fn remove_board_images_dir(images_root: &std::path::Path, board_id: &str) {
    let dir = images_root.join(board_id);
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(&dir) {
            tracing::warn!(error = %e, dir = %dir.display(), "白板图片目录清理失败");
        }
    }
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
