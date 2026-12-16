//! analysis_states 读写（T71）。每卡组一行（v4 迁移建表，见 [`crate::db`]）：
//! params_json = 数据分析页参数面原样 JSON（界面写入、接口原样带回——store 不
//! 解释内部字段，settings.value_json / boards.data_json 同口径）。
//! - 保存 = [`Store::analysis_state_put`]（整行覆盖 upsert，防抖落库的出口）；
//! - 恢复 = [`Store::analysis_state_get`]（缺行 = None → 界面按默认播种）；
//! - 「清空导入」（产品 81 后半）= [`Store::analysis_state_delete`]（幂等删行）。
//!
//! 卡组彻底删除（回收站 purge / purge_all）在原事务里连带删行；软删 / 恢复不动它。

use rusqlite::{params, OptionalExtension};

use crate::db::{Error, Result, Store};

impl Store {
    /// 保存（整行覆盖）：同一卡组重复保存 = 更新 params_json 与 updated_at。
    pub fn analysis_state_put(
        &mut self,
        deck_id: &str,
        params_json: &str,
        now: &str,
    ) -> Result<()> {
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO analysis_states(deck_id, params_json, updated_at) VALUES(?1, ?2, ?3)
                 ON CONFLICT(deck_id) DO UPDATE SET
                   params_json = excluded.params_json, updated_at = excluded.updated_at",
                params![deck_id, params_json, now],
            )?;
            Ok(())
        })
    }

    /// 读该卡组的参数 JSON（缺行 = None）。
    pub fn analysis_state_get(&self, deck_id: &str) -> Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT params_json FROM analysis_states WHERE deck_id = ?1",
                params![deck_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(Error::from)
    }

    /// 读该卡组的参数 JSON + 最后保存时刻（接口 GET /analysis/state 用；缺行 = None）。
    pub fn analysis_state_get_row(&self, deck_id: &str) -> Result<Option<(String, String)>> {
        self.conn()
            .query_row(
                "SELECT params_json, updated_at FROM analysis_states WHERE deck_id = ?1",
                params![deck_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(Error::from)
    }

    /// 删行（「清空导入」）：幂等——无行也算成功；返回 true = 本次确实删了一行
    /// （界面提示 / 测试断言用）。
    pub fn analysis_state_delete(&mut self, deck_id: &str) -> Result<bool> {
        let n = self.write_tx(|conn| {
            Ok(conn.execute(
                "DELETE FROM analysis_states WHERE deck_id = ?1",
                params![deck_id],
            )?)
        })?;
        Ok(n > 0)
    }

    /// purge 事务内连带删行（[`crate::decks::Store::trash_purge`] / `trash_purge_all`
    /// 的 deck 分支调用）：彻底删除卡组不留孤儿参数行。
    pub(crate) fn analysis_state_delete_in_tx(
        conn: &rusqlite::Connection,
        deck_id: &str,
    ) -> Result<()> {
        conn.execute(
            "DELETE FROM analysis_states WHERE deck_id = ?1",
            params![deck_id],
        )?;
        Ok(())
    }
}
