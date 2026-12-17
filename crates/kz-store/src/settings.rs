//! settings 读写（T26 步骤 2）：`settings(key, value_json)` 每键一行、整键覆盖。
//! 写入前统一过 [`kz_core::settings::validate_value`]——调用方无法绕过校验。

use std::collections::BTreeMap;

use rusqlite::{params, OptionalExtension};

use kz_core::settings::{keys, validate_value};

use crate::db::{Error, Result, Store};

impl Store {
    /// 读单键原始 value_json（缺行 = None；读取方按 kz-core 默认值补齐）。
    pub fn setting_get(&self, key: &str) -> Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(Error::from)
    }

    /// 全部设置（key → value_json）。
    pub fn settings_all(&self) -> Result<BTreeMap<String, String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT key, value_json FROM settings ORDER BY key")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<std::result::Result<BTreeMap<_, _>, _>>()
            .map_err(Error::from)
    }

    /// 整键覆盖写入；先校验形状（未知键 / 类型不符 / 键位表冲突一律拒绝）。
    pub fn setting_set(&mut self, key: &str, value_json: &str) -> Result<()> {
        validate_value(key, value_json).map_err(Error::InvalidSetting)?;
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO settings(key, value_json) VALUES(?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
                params![key, value_json],
            )?;
            Ok(())
        })
    }

    /// 读单键并反序列化为具体类型（缺行用 kz-core 缺省值兜底；已存坏 JSON——
    /// 旧版直写库 / 迁移残留——同样回落缺省值并留痕，不让坏行打死读侧）。
    pub fn setting_get_typed<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T> {
        let raw = match self.setting_get(key)? {
            Some(s) => s,
            None => kz_core::settings::default_value_json(key)
                .ok_or_else(|| Error::InvalidSetting(format!("未知设置键「{key}」")))?
                .to_string(),
        };
        match serde_json::from_str(&raw) {
            Ok(v) => Ok(v),
            Err(e) => {
                // fix-B6a 任务 3（A1 挂账拍板 A）：解析失败回落默认值 + 警告。
                tracing::warn!(key, error = %e, "设置值反序列化失败，回落默认值");
                let fallback = kz_core::settings::default_value_json(key)
                    .ok_or_else(|| Error::InvalidSetting(format!("未知设置键「{key}」")))?;
                serde_json::from_str(fallback).map_err(|e| Error::BadData(format!("{key}: {e}")))
            }
        }
    }
}

/// T26 交付给 T92/T32 的便利口径：键位表读侧（缺行 = 默认表）。
pub fn shortcuts_or_default(
    store: &Store,
) -> Result<std::collections::BTreeMap<String, Vec<String>>> {
    store.setting_get_typed(keys::SHORTCUTS)
}
