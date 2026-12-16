//! DIY 数据层（T73）：五表 CRUD、发号、版本快照与回滚、图片落盘、卡牌库索引行。
//!
//! 表结构见迁移 v5（[`crate::db`]）；域模型 = [`kz_core::diy`]。纪律口径：
//! - diy_cards 全字段列存储（旧库 diy_cards 同构），diy_versions 快照整存
//!   fields_json（camelCase，[`kz_core::diy::DiyCardFull`] 序列化面）；
//! - 缩略图 / 插画 / 种类图 / 角标图落 db 父目录 / `diy`（tech-design §9.2 M9 行
//!   「用户数据_user/diy/」），文件名 = 码派生，列里只存相对路径；解码与魔数校验
//!   在 kz-core 纯函数，本层只落盘；
//! - 软删只置 deleted_at；回收站快照与 purge 随 T81 接入（任务书口径）；
//! - 发号 = kz-core [`kz_core::diy::next_code`] 纯函数 + diy_cards.id ∪
//!   diy_codes.code 双表判重（含软删行——码永不复用）。

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension, Row};
use serde::de::DeserializeOwned;

use kz_core::diy::{parse_rgb, DiyCard, DiyCardFull, DiyLayout, DiySideImage, DiyTemplatePreset};
use kz_core::Rng;

use crate::db::{now_iso, Error, Result, Store};

/// diy_versions 行（T78 版本历史列表 / 测试断言用；快照内容按需另读 fields_json）。
#[derive(Debug, Clone, PartialEq)]
pub struct DiyVersionEntry {
    pub id: String,
    pub card_id: String,
    pub version: u32,
    pub created_at: String,
}

/// diy_packs 导入包历史行（T79 消费；本轮只做记录与列表）。
#[derive(Debug, Clone, PartialEq)]
pub struct DiyPackEntry {
    pub id: String,
    pub count: usize,
    pub template_count: usize,
    pub created_at: String,
    pub note: Option<String>,
}

/// diy_cards 全列（INSERT / UPDATE 共用列序；id 与 created_at 在 UPDATE 里除外）。
const CARD_COLS: &str = "id, name, english_name, template, card_type, nation, cost, \
    action_cost, attack, defense, hq_defense, rarity, series, set_icon, text, keywords_json, \
    triggers_json, effects_json, targets_json, playable, image_rel, type_image_rel, \
    corner_image_rel, flash_color, flash_branch, flash_text, show_number, symbol_height, \
    overall_height, art_scale, art_height, offset_x, offset_y, name_size, name_color_deep, \
    name_dday, name_latin_offset, text_size, text_custom, text_offset, text_latin_offset, \
    keyword_height, cost_offset, action_offset, stat_offset, show_country, country_scale, \
    country_offset_x, country_offset_y, show_category, category_scale, category_offset_x, \
    category_offset_y, set_icon_scale, set_icon_offset_x, set_icon_offset_y, bar_show, bar_rgb, \
    show_footer, footer_text, footer_size, footer_offset_x, footer_offset_y, layout_version, \
    version, created_at, updated_at";

/// INSERT 语句（占位符按 [`CARD_COLS`] 列数程序化生成——67 列手写必错）。
fn card_insert_sql() -> String {
    let placeholders = vec!["?"; CARD_COLS.split(", ").count()].join(", ");
    format!("INSERT INTO diy_cards({CARD_COLS}) VALUES({placeholders})")
}

/// UPDATE 语句（全列覆盖，id / created_at 除外；`WHERE id = ?` 收尾）。
fn card_update_sql() -> String {
    let sets: Vec<String> = CARD_COLS
        .split(", ")
        .filter(|c| *c != "id" && *c != "created_at")
        .map(|c| format!("{c} = ?"))
        .collect();
    format!(
        "UPDATE diy_cards SET {} WHERE id = ? AND deleted_at IS NULL",
        sets.join(", ")
    )
}

/// 模板预设 id：`t` + 14 位时间戳 + 4 位小写随机（旧库 `_template_id` 同构）。
pub fn new_diy_template_id(rng: &mut Rng) -> String {
    let digits: String = now_iso().chars().filter(|c| c.is_ascii_digit()).collect();
    let suffix = kz_core::diy::random_suffix(rng).to_lowercase();
    format!("t{digits}{suffix}")
}

/// diy_packs 包历史 id：时间纳秒 + 进程内序号（前缀 p，boards 同法）。
fn new_diy_pack_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("p{nanos:032x}{seq:04x}")
}

/// 客户端码收编条件（旧库 save_card 同口径）：16 位大写字母数字。
fn is_client_code(s: &str) -> bool {
    s.len() == 16
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

impl Store {
    /// DIY 文件根 = db 父目录 / `diy`（与 tech-design「用户数据_user/diy/」同源定位，
    /// images_root 同法；db.rs 白名单限迁移分支，故在此派生）。
    fn diy_root(&self) -> PathBuf {
        self.db_path()
            .parent()
            .map(|p| p.join("diy"))
            .unwrap_or_else(|| PathBuf::from("diy"))
    }

    // ========================================================================
    // 卡 CRUD
    // ========================================================================

    /// 保存 DIY 卡（新卡 POST 语义 / 覆盖 PUT 语义，旧库 save_card 同口径）：
    /// - `card.code` 非空 = PUT：行必须存在且未软删（否则 [`Error::NotFound`]），
    ///   version = 旧 version + 1；
    /// - `card.code` 空 = POST：码 = `client_code`（16 位大写字母数字且双表未占用 →
    ///   采用；被占用 → [`Error::Rule`]；缺省 / 非法 → [`Store::diy_card_next_code`]
    ///   发号），version = 1。
    ///
    /// 事务内：diy_cards 行 + diy_codes upsert + diy_versions 全字段快照。
    /// 硬校验 [`kz_core::diy::validate_card`] → [`Error::Rule`]；其余静默钳位
    /// [`kz_core::diy::DiyCardFull::normalized`]。返回保存后的卡（含最终码）。
    pub fn diy_card_save(
        &mut self,
        card: &DiyCardFull,
        client_code: Option<&str>,
        rng: &mut Rng,
        now: &str,
    ) -> Result<DiyCardFull> {
        kz_core::diy::validate_card(card).map_err(Error::Rule)?;
        let mut card = card.clone().normalized();
        let (existed, version) = if card.code.is_empty() {
            let code = match client_code {
                Some(cc) if is_client_code(cc) => {
                    if self.diy_taken_codes()?.contains(cc) {
                        return Err(Error::Rule(format!("导入码已被占用：{cc}")));
                    }
                    cc.to_owned()
                }
                _ => self.diy_card_next_code(rng)?,
            };
            card.code = code;
            (false, 1)
        } else {
            match self.diy_card_active_version(&card.code)? {
                Some(v) => (true, v + 1),
                None => return Err(Error::NotFound(format!("DIY 卡 {}", card.code))),
            }
        };
        self.diy_card_write(&card, version, existed, now)?;
        tracing::info!(code = %card.code, version, "diy card saved");
        Ok(card)
    }

    /// 写库核心（save / revert 共用；调用方先定码与版本号）。
    fn diy_card_write(
        &mut self,
        card: &DiyCardFull,
        version: u32,
        existed: bool,
        now: &str,
    ) -> Result<()> {
        let to_json = |v: &Vec<String>| -> Result<String> {
            serde_json::to_string(v).map_err(|e| Error::BadData(e.to_string()))
        };
        let keywords_json = to_json(&card.keywords)?;
        let triggers_json = to_json(&card.triggers)?;
        let effects_json = to_json(&card.effects)?;
        let targets_json = to_json(&card.targets)?;
        let bar_rgb = format!(
            "{},{},{}",
            card.layout.bar_rgb[0], card.layout.bar_rgb[1], card.layout.bar_rgb[2]
        );
        let fields_json = serde_json::to_string(card).map_err(|e| Error::BadData(e.to_string()))?;
        let code = card.code.clone();
        self.write_tx(|conn| {
            if existed {
                let n = conn.execute(
                    &card_update_sql(),
                    params![
                        card.name,
                        card.english_name,
                        card.template.as_str(),
                        card.card_type,
                        kz_core::diy::diy_nation_code(card.nation),
                        card.cost,
                        card.action_cost,
                        card.attack,
                        card.defense,
                        card.hq_defense,
                        card.rarity.as_str(),
                        card.series,
                        card.set_icon,
                        card.text,
                        keywords_json,
                        triggers_json,
                        effects_json,
                        targets_json,
                        card.playable,
                        card.image_rel,
                        card.type_image_rel,
                        card.corner_image_rel,
                        card.flash_color.as_str(),
                        card.flash_branch.as_str(),
                        card.flash_text.as_str(),
                        card.layout.show_number,
                        card.layout.symbol_height,
                        card.layout.overall_height,
                        card.layout.art_scale,
                        card.layout.art_height,
                        card.layout.offset_x,
                        card.layout.offset_y,
                        card.layout.name_size,
                        card.layout.name_color_deep,
                        card.layout.name_dday,
                        card.layout.name_latin_offset,
                        card.layout.text_size,
                        card.layout.text_custom,
                        card.layout.text_offset,
                        card.layout.text_latin_offset,
                        card.layout.keyword_height,
                        card.layout.cost_offset,
                        card.layout.action_offset,
                        card.layout.stat_offset,
                        card.layout.show_country,
                        card.layout.country_scale,
                        card.layout.country_offset_x,
                        card.layout.country_offset_y,
                        card.layout.show_category,
                        card.layout.category_scale,
                        card.layout.category_offset_x,
                        card.layout.category_offset_y,
                        card.layout.set_icon_scale,
                        card.layout.set_icon_offset_x,
                        card.layout.set_icon_offset_y,
                        card.layout.bar_show,
                        bar_rgb,
                        card.layout.show_footer,
                        card.layout.footer_text,
                        card.layout.footer_size,
                        card.layout.footer_offset_x,
                        card.layout.footer_offset_y,
                        card.layout.layout_version,
                        version,
                        now,
                        code,
                    ],
                )?;
                if n == 0 {
                    return Err(Error::NotFound(format!("DIY 卡 {code}")));
                }
            } else {
                conn.execute(
                    &card_insert_sql(),
                    params![
                        card.code,
                        card.name,
                        card.english_name,
                        card.template.as_str(),
                        card.card_type,
                        kz_core::diy::diy_nation_code(card.nation),
                        card.cost,
                        card.action_cost,
                        card.attack,
                        card.defense,
                        card.hq_defense,
                        card.rarity.as_str(),
                        card.series,
                        card.set_icon,
                        card.text,
                        keywords_json,
                        triggers_json,
                        effects_json,
                        targets_json,
                        card.playable,
                        card.image_rel,
                        card.type_image_rel,
                        card.corner_image_rel,
                        card.flash_color.as_str(),
                        card.flash_branch.as_str(),
                        card.flash_text.as_str(),
                        card.layout.show_number,
                        card.layout.symbol_height,
                        card.layout.overall_height,
                        card.layout.art_scale,
                        card.layout.art_height,
                        card.layout.offset_x,
                        card.layout.offset_y,
                        card.layout.name_size,
                        card.layout.name_color_deep,
                        card.layout.name_dday,
                        card.layout.name_latin_offset,
                        card.layout.text_size,
                        card.layout.text_custom,
                        card.layout.text_offset,
                        card.layout.text_latin_offset,
                        card.layout.keyword_height,
                        card.layout.cost_offset,
                        card.layout.action_offset,
                        card.layout.stat_offset,
                        card.layout.show_country,
                        card.layout.country_scale,
                        card.layout.country_offset_x,
                        card.layout.country_offset_y,
                        card.layout.show_category,
                        card.layout.category_scale,
                        card.layout.category_offset_x,
                        card.layout.category_offset_y,
                        card.layout.set_icon_scale,
                        card.layout.set_icon_offset_x,
                        card.layout.set_icon_offset_y,
                        card.layout.bar_show,
                        bar_rgb,
                        card.layout.show_footer,
                        card.layout.footer_text,
                        card.layout.footer_size,
                        card.layout.footer_offset_x,
                        card.layout.footer_offset_y,
                        card.layout.layout_version,
                        version,
                        now,
                        now,
                    ],
                )?;
            }
            conn.execute(
                "INSERT INTO diy_codes(code, card_id, issued_at, note) VALUES(?1, ?1, ?2, ?3)
                 ON CONFLICT(code) DO UPDATE SET card_id = excluded.card_id",
                params![card.code, now, "保存"],
            )?;
            conn.execute(
                "INSERT INTO diy_versions(id, card_id, version, fields_json, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                params![
                    format!("{}-v{}", card.code, version),
                    card.code,
                    version,
                    fields_json,
                    now
                ],
            )?;
            Ok(())
        })
    }

    /// 活动卡（未软删）的当前版本号。
    fn diy_card_active_version(&self, code: &str) -> Result<Option<u32>> {
        self.conn()
            .query_row(
                "SELECT version FROM diy_cards WHERE id = ?1 AND deleted_at IS NULL",
                params![code],
                |r| r.get(0),
            )
            .optional()
            .map_err(Error::from)
    }

    /// 活动卡（软删行视同不存在）。
    pub fn diy_card_get(&self, code: &str) -> Result<Option<DiyCardFull>> {
        let mut card = self
            .conn()
            .query_row(
                "SELECT * FROM diy_cards WHERE id = ?1 AND deleted_at IS NULL",
                params![code],
                diy_card_from_row,
            )
            .optional()
            .map_err(Error::from)?;
        if let Some(c) = card.as_mut() {
            self.fill_thumb(c);
        }
        Ok(card)
    }

    /// 行原样读取（**含软删行**；判删用：get 视为不存在而本方法命中 = 已软删未清）。
    pub fn diy_card_get_any(&self, code: &str) -> Result<Option<DiyCardFull>> {
        self.conn()
            .query_row(
                "SELECT * FROM diy_cards WHERE id = ?1",
                params![code],
                diy_card_from_row,
            )
            .optional()
            .map_err(Error::from)
    }

    /// 全部活动卡（软删过滤；旧库 list_cards 同序：更新新在前，同序按创建先后）。
    pub fn diy_card_list(&self) -> Result<Vec<DiyCardFull>> {
        let mut stmt = self.conn().prepare(
            "SELECT * FROM diy_cards WHERE deleted_at IS NULL \
             ORDER BY updated_at DESC, created_at DESC, id",
        )?;
        let rows = stmt.query_map([], diy_card_from_row)?;
        let mut out: Vec<DiyCardFull> = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        for card in &mut out {
            self.fill_thumb(card);
        }
        Ok(out)
    }

    /// 软删（deleted_at 置时刻，旧库 delete_card 同口径；回收站快照随 T81 接入，
    /// 本轮不动 trash 表；不动图片文件——恢复后图不丢，boards 同口径）。
    pub fn diy_card_soft_delete(&mut self, code: &str, now: &str) -> Result<()> {
        let n = self.write_tx(|conn| {
            Ok(conn.execute(
                "UPDATE diy_cards SET deleted_at = ?2, updated_at = ?2 \
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![code, now],
            )?)
        })?;
        if n == 0 {
            return Err(Error::NotFound(format!("DIY 卡 {code}")));
        }
        tracing::info!(code, at = %now, "diy card deleted");
        Ok(())
    }

    /// DIY 卡版本历史（版本降序；历史永不删——旧库 list_versions 同口径）。
    pub fn diy_card_versions(&self, code: &str) -> Result<Vec<DiyVersionEntry>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, card_id, version, created_at FROM diy_versions \
             WHERE card_id = ?1 ORDER BY version DESC",
        )?;
        let rows = stmt.query_map(params![code], |r| {
            Ok(DiyVersionEntry {
                id: r.get(0)?,
                card_id: r.get(1)?,
                version: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    /// 回滚版本（旧库 revert_version 同口径）：读快照 → 旧版换算
    ///（[`kz_core::diy::convert_legacy_snapshot`]：layout_version < 2 的倍数
    /// 语义 → pct / overall_height → art_height）→ 反序列化为全模型 → 按保存
    /// 语义写回（PUT），产生更高版本号；历史不删。快照缺失 → [`Error::NotFound`]；
    /// 快照损坏 → [`Error::BadData`]。
    pub fn diy_card_revert(&mut self, code: &str, version: u32, now: &str) -> Result<DiyCardFull> {
        let json: String = self
            .conn()
            .query_row(
                "SELECT fields_json FROM diy_versions WHERE card_id = ?1 AND version = ?2",
                params![code, version],
                |r| r.get(0),
            )
            .optional()
            .map_err(Error::from)?
            .ok_or_else(|| Error::NotFound(format!("DIY 版本 {code}-v{version}")))?;
        let mut value: serde_json::Value = serde_json::from_str(&json)
            .map_err(|e| Error::BadData(format!("版本快照损坏：{e}")))?;
        kz_core::diy::convert_legacy_snapshot(&mut value);
        let mut card: DiyCardFull = serde_json::from_value(value)
            .map_err(|e| Error::BadData(format!("版本快照损坏：{e}")))?;
        card.code = code.to_owned();
        card.thumb_rel = None;
        let existing = self
            .diy_card_active_version(code)?
            .ok_or_else(|| Error::NotFound(format!("DIY 卡 {code}")))?;
        let new_version = existing + 1;
        self.diy_card_write(&card, new_version, true, now)?;
        tracing::info!(
            code,
            version = new_version,
            from = version,
            "diy card reverted"
        );
        Ok(card)
    }

    // ========================================================================
    // 发号
    // ========================================================================

    /// 发号（kz-core [`kz_core::diy::next_code`] 纯函数 + 双表判重）：时钟 =
    /// [`now_iso`] 前 12 位数字（%Y%m%d%H%M）；随机源 [`Rng`] 注入（测试喂固定
    /// 种子）。已占集 = diy_cards.id ∪ diy_codes.code（含软删行——码永不复用）。
    /// 36^4 后缀空间占满 → [`Error::Rule`]（旧库「导入码发号失败」同语义）。
    pub fn diy_card_next_code(&self, rng: &mut Rng) -> Result<String> {
        let taken = self.diy_taken_codes()?;
        let prefix: String = now_iso()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(12)
            .collect();
        kz_core::diy::next_code_with_rng(&prefix, rng, &taken)
            .ok_or_else(|| Error::Rule("导入码发号失败：后缀空间已满".to_owned()))
    }

    /// 已占码集合（双表 UNION；含软删行）。
    fn diy_taken_codes(&self) -> Result<BTreeSet<String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT id FROM diy_cards UNION SELECT code FROM diy_codes")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut taken = BTreeSet::new();
        for r in rows {
            taken.insert(r?);
        }
        Ok(taken)
    }

    // ========================================================================
    // 卡牌库索引行（T80 消费）
    // ========================================================================

    /// DIY 卡牌库索引行（T18 [`DiyCard`] 视图；旧库 cards.py `_load_diy` 同口径：
    /// 缩略优先，无缩略退插画，都没有为空）。`refresh_diy` 的本轮预留面——
    /// T80 把它接进卡牌库混合 / DIY 模式。
    pub fn list_cards_for_index(&self) -> Result<Vec<DiyCard>> {
        Ok(self.diy_card_list()?.iter().map(DiyCard::from).collect())
    }

    /// 成品缩略存在性 → thumb_rel（旧库 _fields 同口径：文件在才给路径；
    /// thumb 按码命名，无插画也能有缩略）。
    fn fill_thumb(&self, card: &mut DiyCardFull) {
        let file = self.diy_root().join(format!("{}_thumb.png", card.code));
        if file.exists() {
            card.thumb_rel = Some(format!("diy/{}_thumb.png", card.code));
        }
    }

    // ========================================================================
    // 图片落盘（解码 + 魔数校验在 kz-core 纯函数；本层只落盘）
    // ========================================================================

    /// 插画落盘：`diy/{code}.{ext}`；同码旧扩展文件先清（旧库 save_image 同口径）。
    /// 返回相对路径 `diy/{code}.{ext}`。解码 / 魔数 / 尺寸校验错误 → [`Error::Rule`]。
    pub fn diy_image_put(&mut self, code: &str, data_url: &str) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{code}."));
        let name = format!("{code}.{ext}");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 成品缩略落盘：`diy/{code}_thumb.png`（旧库 _save_thumb 同口径：固定 png 名，
    /// 内容原样写，重传覆盖）。返回 `diy/{code}_thumb.png`。
    pub fn diy_thumb_put(&mut self, code: &str, data_url: &str) -> Result<String> {
        let (bytes, _ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        let name = format!("{code}_thumb.png");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 预设应用后的种类 / 角标图：`diy/{code}_{type|corner}.{ext}`（旧库
    /// _save_side_image 同口径：先清旧扩展再写，复制到卡名下——删预设不影响卡）。
    pub fn diy_side_image_put(
        &mut self,
        code: &str,
        side: DiySideImage,
        data_url: &str,
    ) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{code}_{}.", side.suffix()));
        let name = format!("{code}_{}.{}", side.suffix(), ext);
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 预设图落盘：`diy/templates/{id}.{ext}`（旧库 save_template 同口径：先清旧
    /// 扩展再写）。返回 `diy/templates/{id}.{ext}`。
    pub fn diy_template_image_put(&mut self, id: &str, data_url: &str) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root().join("templates");
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{id}."));
        let name = format!("{id}.{ext}");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/templates/{name}"))
    }

    // ========================================================================
    // 模板预设
    // ========================================================================

    /// 保存预设（新 / 覆盖 upsert；created_at 首建时刻保留，旧库 save_template
    /// 同口径）。校验：预设名 1–40 字 → [`Error::Rule`]。
    pub fn diy_template_save(&mut self, tpl: &DiyTemplatePreset, now: &str) -> Result<()> {
        let name = tpl.name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(Error::Rule("预设名需为 1–40 字".to_owned()));
        }
        let color_rgb = tpl.color_rgb.map(|c| format!("{},{},{}", c[0], c[1], c[2]));
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO diy_templates(id, kind, name, image_rel, color_rgb, offset_x, \
                 offset_y, scale, text, created_at, updated_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
                 ON CONFLICT(id) DO UPDATE SET kind = ?2, name = ?3, image_rel = ?4, \
                 color_rgb = ?5, offset_x = ?6, offset_y = ?7, scale = ?8, text = ?9, \
                 updated_at = ?10",
                params![
                    tpl.id,
                    tpl.kind.as_str(),
                    name,
                    tpl.image_rel,
                    color_rgb,
                    tpl.offset_x,
                    tpl.offset_y,
                    tpl.scale,
                    tpl.text,
                    now
                ],
            )?;
            Ok(())
        })
    }

    /// 全部预设（旧库 list_templates 同序：更新新在前）。
    pub fn diy_template_list(&self) -> Result<Vec<DiyTemplatePreset>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, kind, name, image_rel, color_rgb, offset_x, offset_y, scale, text, \
             created_at, updated_at FROM diy_templates ORDER BY updated_at DESC, created_at DESC",
        )?;
        let rows = stmt.query_map([], template_from_row)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }

    /// 单个预设。
    pub fn diy_template_get(&self, id: &str) -> Result<Option<DiyTemplatePreset>> {
        self.conn()
            .query_row(
                "SELECT id, kind, name, image_rel, color_rgb, offset_x, offset_y, scale, text, \
                 created_at, updated_at FROM diy_templates WHERE id = ?1",
                params![id],
                template_from_row,
            )
            .optional()
            .map_err(Error::from)
    }

    /// 删除预设（旧库同款硬删）+ 清预设图文件（best-effort，失败仅日志）。
    pub fn diy_template_delete(&mut self, id: &str) -> Result<()> {
        let existing = self
            .diy_template_get(id)?
            .ok_or_else(|| Error::NotFound(format!("模板预设 {id}")))?;
        self.write_tx(|conn| {
            conn.execute("DELETE FROM diy_templates WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        if let Some(rel) = existing.image_rel {
            let file = self
                .diy_root()
                .join(rel.strip_prefix("diy/").unwrap_or(&rel));
            if let Err(e) = std::fs::remove_file(file) {
                tracing::warn!(error = %e, id, "DIY 预设图清理失败");
            }
        }
        Ok(())
    }

    // ========================================================================
    // 导入包历史
    // ========================================================================

    /// 记一笔导入包历史（T79 整包导入后调用；本轮只做记录与列表）。
    pub fn diy_pack_log(
        &mut self,
        count: usize,
        template_count: usize,
        note: &str,
        now: &str,
    ) -> Result<()> {
        let id = new_diy_pack_id();
        self.write_tx(|conn| {
            conn.execute(
                "INSERT INTO diy_packs(id, count, template_count, created_at, note) \
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                params![id, count as i64, template_count as i64, now, note],
            )?;
            Ok(())
        })
    }

    /// 全部导入包历史（新的在前）。
    pub fn diy_pack_list(&self) -> Result<Vec<DiyPackEntry>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, count, template_count, created_at, note FROM diy_packs \
             ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(DiyPackEntry {
                id: r.get(0)?,
                count: usize::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                template_count: usize::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                created_at: r.get(3)?,
                note: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::from)
    }
}

/// 删除 `dir` 里以 `prefix` 开头的旧图（旧库 glob 清旧口径）；失败仅日志不阻断
/// （图落盘非事务路径，同 boards 备份纪律）。
fn remove_prefixed(dir: &std::path::Path, prefix: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            if let Err(e) = std::fs::remove_file(entry.path()) {
                tracing::warn!(error = %e, file = %entry.path().display(), "DIY 旧图清理失败");
            }
        }
    }
}

/// 列值 JSON 反解（数组列 = JSON 原文；枚举列 = 裸字符串如 "unit" / "普通"——
/// 裸值自动包引号后走 serde，坏值 = 行数据异常，按 boards 同款换行错误）。
fn col_json<T: DeserializeOwned>(r: &Row<'_>, col: &str) -> rusqlite::Result<T> {
    let s: String = r.get(col)?;
    let json = if s.starts_with(['[', '{', '"']) {
        s
    } else {
        format!("\"{s}\"")
    };
    serde_json::from_str(&json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

/// INTEGER → Option<u8>（越界视作无值；本库写入恒 0–99）。
fn opt_u8(v: Option<i64>) -> Option<u8> {
    v.and_then(|x| u8::try_from(x).ok())
}

/// diy_cards 行 → 全模型（thumb_rel 不读列——读侧按文件存在性另填）。
fn diy_card_from_row(r: &Row<'_>) -> rusqlite::Result<DiyCardFull> {
    Ok(DiyCardFull {
        code: r.get("id")?,
        name: r.get("name")?,
        english_name: r.get("english_name")?,
        template: col_json(r, "template")?,
        card_type: r.get("card_type")?,
        nation: col_json(r, "nation")?,
        cost: opt_u8(r.get("cost")?),
        action_cost: opt_u8(r.get("action_cost")?),
        attack: opt_u8(r.get("attack")?),
        defense: opt_u8(r.get("defense")?),
        hq_defense: r.get::<_, i64>("hq_defense")?.clamp(0, 999) as u16,
        rarity: col_json(r, "rarity")?,
        series: r.get("series")?,
        set_icon: r.get("set_icon")?,
        text: r.get("text")?,
        keywords: col_json(r, "keywords_json")?,
        triggers: col_json(r, "triggers_json")?,
        effects: col_json(r, "effects_json")?,
        targets: col_json(r, "targets_json")?,
        playable: r.get("playable")?,
        image_rel: r.get("image_rel")?,
        type_image_rel: r.get("type_image_rel")?,
        corner_image_rel: r.get("corner_image_rel")?,
        flash_color: col_json(r, "flash_color")?,
        flash_branch: col_json(r, "flash_branch")?,
        flash_text: col_json(r, "flash_text")?,
        thumb_rel: None,
        layout: DiyLayout {
            show_number: r.get("show_number")?,
            symbol_height: r.get("symbol_height")?,
            overall_height: r.get("overall_height")?,
            art_scale: r.get("art_scale")?,
            art_height: r.get("art_height")?,
            offset_x: r.get("offset_x")?,
            offset_y: r.get("offset_y")?,
            name_size: r.get("name_size")?,
            name_color_deep: r.get("name_color_deep")?,
            name_dday: r.get("name_dday")?,
            name_latin_offset: r.get("name_latin_offset")?,
            text_size: r.get("text_size")?,
            text_custom: r.get("text_custom")?,
            text_offset: r.get("text_offset")?,
            text_latin_offset: r.get("text_latin_offset")?,
            keyword_height: r.get("keyword_height")?,
            cost_offset: r.get("cost_offset")?,
            action_offset: r.get("action_offset")?,
            stat_offset: r.get("stat_offset")?,
            show_country: r.get("show_country")?,
            country_scale: r.get("country_scale")?,
            country_offset_x: r.get("country_offset_x")?,
            country_offset_y: r.get("country_offset_y")?,
            show_category: r.get("show_category")?,
            category_scale: r.get("category_scale")?,
            category_offset_x: r.get("category_offset_x")?,
            category_offset_y: r.get("category_offset_y")?,
            set_icon_scale: r.get("set_icon_scale")?,
            set_icon_offset_x: r.get("set_icon_offset_x")?,
            set_icon_offset_y: r.get("set_icon_offset_y")?,
            bar_show: r.get("bar_show")?,
            bar_rgb: r
                .get::<_, String>("bar_rgb")
                .ok()
                .and_then(|s| parse_rgb(&s))
                .unwrap_or([0, 0, 0]),
            show_footer: r.get("show_footer")?,
            footer_text: r.get("footer_text")?,
            footer_size: r.get("footer_size")?,
            footer_offset_x: r.get("footer_offset_x")?,
            footer_offset_y: r.get("footer_offset_y")?,
            layout_version: r.get("layout_version")?,
        },
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

/// diy_templates 行 → 预设（color_rgb 残值容错为 None——旧库读侧同款宽进）。
fn template_from_row(r: &Row<'_>) -> rusqlite::Result<DiyTemplatePreset> {
    let color_rgb: Option<String> = r.get("color_rgb")?;
    Ok(DiyTemplatePreset {
        id: r.get("id")?,
        kind: col_json(r, "kind")?,
        name: r.get("name")?,
        image_rel: r.get("image_rel")?,
        color_rgb: color_rgb.as_deref().and_then(parse_rgb),
        offset_x: r.get("offset_x")?,
        offset_y: r.get("offset_y")?,
        scale: r.get("scale")?,
        text: r.get("text")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
    })
}

// ============================================================================
// 测试（临时库 = std::env::temp_dir + pid/纳秒防撞 + Drop guard 改名即删；
// CARGO_TARGET_TMPDIR 仅集成测试目标可用，同文件 tests 模块取不到，故用
// user_db.rs 先例目录；guard 逻辑照 kz-app store_harness 同款先改名再删）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::diy::{DiyPresetKind, DiyRarity};

    /// 每测试独立临时目录；drop 时先改名再删（SQLite 句柄未释放时删除失败也只留
    /// 在系统临时目录，不再拖垮后续打开）。
    struct TempDb(PathBuf);

    impl TempDb {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("kz-store-diy-{}-{tag}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn db_path(&self) -> PathBuf {
            self.0.join("user.db")
        }

        fn store(&self) -> Store {
            Store::open(&self.db_path()).unwrap()
        }

        fn diy_dir(&self) -> PathBuf {
            self.0.join("diy")
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            let dead = self.0.with_file_name(format!(
                "{}-dead",
                self.0.file_name().unwrap_or_default().to_string_lossy()
            ));
            if std::fs::rename(&self.0, &dead).is_ok() {
                let _ = std::fs::remove_dir_all(dead);
            } else {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    /// 测试编码器（实现方向 = kz-core 解码严格字母表口径；生产无需编码）。
    fn b64(bytes: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            let pad = 3 - chunk.len();
            let chars: String = (0..4 - pad)
                .map(|i| T[((n >> (18 - i * 6)) & 63) as usize] as char)
                .collect();
            out.push_str(&chars);
            for _ in 0..pad {
                out.push('=');
            }
        }
        out
    }

    fn data_url(bytes: &[u8]) -> String {
        format!("data:image/png;base64,{}", b64(bytes))
    }

    fn make_card(name: &str) -> DiyCardFull {
        DiyCardFull {
            name: name.to_owned(),
            ..DiyCardFull::default()
        }
    }

    fn schema_version(store: &Store) -> u32 {
        store
            .conn()
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
            .parse()
            .unwrap()
    }

    fn table_names(store: &Store) -> Vec<String> {
        store
            .conn()
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap()
    }

    #[test]
    fn save_new_then_update_bumps_versions() {
        let tmp = TempDb::new("save");
        let mut store = tmp.store();
        let mut rng = Rng::new(11);
        let card = make_card("试作一号");
        let saved = store
            .diy_card_save(&card, None, &mut rng, "2026-12-16T10:00:00Z")
            .unwrap();
        assert_eq!(saved.code.len(), 16, "POST 自动发 16 位码");
        assert_eq!(saved.rarity, DiyRarity::Normal, "默认拍板：普通");
        assert_eq!(saved.series, "基础", "默认拍板：基础");
        assert_eq!(saved.set_icon, "基础");
        assert_eq!(
            store.diy_card_versions(&saved.code).unwrap().len(),
            1,
            "首存 v1"
        );
        // 空名 / 非法兵种硬校验
        assert!(matches!(
            store
                .diy_card_save(&make_card(""), None, &mut rng, "t")
                .unwrap_err(),
            Error::Rule(_)
        ));
        let mut bad = make_card("兵种错");
        bad.card_type = "导弹".to_owned();
        assert!(matches!(
            store.diy_card_save(&bad, None, &mut rng, "t").unwrap_err(),
            Error::Rule(_)
        ));

        // PUT：改字段再存 → v2
        let mut card = saved.clone();
        card.name = "试作二号".to_owned();
        card.layout.name_size = 120.0;
        let saved2 = store
            .diy_card_save(&card, None, &mut rng, "2026-12-16T10:01:00Z")
            .unwrap();
        assert_eq!(saved2.code, saved.code);
        let vs = store.diy_card_versions(&saved.code).unwrap();
        assert_eq!(vs.len(), 2, "两次保存两条版本");
        assert_eq!(vs[0].version, 2, "版本降序");
        assert_eq!(vs[1].version, 1);
        let got = store.diy_card_get(&saved.code).unwrap().unwrap();
        assert_eq!(got.name, "试作二号");
        assert_eq!(got.layout.name_size, 120.0);
        assert_eq!(
            got.created_at, "2026-12-16T10:00:00Z",
            "PUT 不动 created_at"
        );
        assert_eq!(got.updated_at, "2026-12-16T10:01:00Z");
        assert_eq!(store.diy_card_list().unwrap().len(), 1, "同码覆盖列表一条");
        assert!(store.diy_taken_codes().unwrap().contains(&saved.code));
    }

    #[test]
    fn client_code_adopt_and_conflict() {
        let tmp = TempDb::new("client");
        let mut store = tmp.store();
        let mut rng = Rng::new(3);
        let card = make_card("收编卡");
        let saved = store
            .diy_card_save(
                &card,
                Some("ABCDEFGH12345678"),
                &mut rng,
                "2026-12-16T10:00:00Z",
            )
            .unwrap();
        assert_eq!(saved.code, "ABCDEFGH12345678", "未占用客户端码被采用");
        // 同码再发 → 报错给上层
        let other = make_card("撞码卡");
        let err = store
            .diy_card_save(&other, Some("ABCDEFGH12345678"), &mut rng, "t")
            .unwrap_err();
        assert!(matches!(err, Error::Rule(_)));
        assert!(err.to_string().contains("已被占用"));
        // 小写非法码 → 回落发号（旧库同口径）
        let saved2 = store
            .diy_card_save(
                &make_card("回落卡"),
                Some("abcdefgh12345678"),
                &mut rng,
                "t",
            )
            .unwrap();
        assert_ne!(saved2.code, "abcdefgh12345678");
        assert_eq!(saved2.code.len(), 16);
        // PUT 不存在的码 → NotFound
        let mut ghost = make_card("幽灵");
        ghost.code = "ZZZZZZZZZZZZZZ99".to_owned();
        assert!(matches!(
            store
                .diy_card_save(&ghost, None, &mut rng, "t")
                .unwrap_err(),
            Error::NotFound(_)
        ));
    }

    #[test]
    fn soft_delete_hides_from_list_but_keeps_row() {
        let tmp = TempDb::new("del");
        let mut store = tmp.store();
        let mut rng = Rng::new(4);
        let saved = store
            .diy_card_save(&make_card("软删卡"), None, &mut rng, "2026-12-16T10:00:00Z")
            .unwrap();
        store
            .diy_card_soft_delete(&saved.code, "2026-12-16T10:05:00Z")
            .unwrap();
        assert!(
            store.diy_card_list().unwrap().is_empty(),
            "软删后 list 不出"
        );
        assert!(
            store.diy_card_get(&saved.code).unwrap().is_none(),
            "get 判删"
        );
        assert!(
            store.diy_card_get_any(&saved.code).unwrap().is_some(),
            "行仍在（软删未清）"
        );
        assert_eq!(
            store.diy_card_versions(&saved.code).unwrap().len(),
            1,
            "版本历史不随软删消失"
        );
        // 二次软删 = NotFound（旧库 delete_card 返回 None 同语义）
        assert!(matches!(
            store.diy_card_soft_delete(&saved.code, "t").unwrap_err(),
            Error::NotFound(_)
        ));
    }

    #[test]
    fn revert_legacy_snapshot_converts_and_keeps_history() {
        let tmp = TempDb::new("revert");
        let mut store = tmp.store();
        let mut rng = Rng::new(6);
        let saved = store
            .diy_card_save(
                &make_card("试作一号"),
                None,
                &mut rng,
                "2026-12-16T10:00:00Z",
            )
            .unwrap();
        let mut v2 = saved.clone();
        v2.name = "试作二号".to_owned();
        store
            .diy_card_save(&v2, None, &mut rng, "2026-12-16T10:01:00Z")
            .unwrap();
        // 把 v1 快照换成旧版形态（layoutVersion 缺失 = 旧版；倍数 / 插画 pct 语义）
        let legacy = serde_json::json!({
            "code": saved.code, "name": "旧名一号", "template": "unit",
            "type": "步兵单位", "nation": "04苏联", "rarity": "普通", "series": "基础",
            "symbolHeight": 2.0, "overallHeight": 150.0
        });
        store
            .write_tx(|conn| {
                conn.execute(
                    "UPDATE diy_versions SET fields_json = ?1 WHERE card_id = ?2 AND version = 1",
                    params![legacy.to_string(), saved.code],
                )?;
                Ok(())
            })
            .unwrap();
        let reverted = store
            .diy_card_revert(&saved.code, 1, "2026-12-16T10:05:00Z")
            .unwrap();
        assert_eq!(reverted.name, "旧名一号");
        assert_eq!(reverted.layout.symbol_height, 100.0, "倍数 2.0 → pct 100");
        assert_eq!(
            reverted.layout.art_height, 2.5,
            "插画 pct 150 → art_height 2.5"
        );
        assert_eq!(reverted.layout.overall_height, 0.0, "旧位清零");
        let vs = store.diy_card_versions(&saved.code).unwrap();
        assert_eq!(vs.len(), 3, "回滚产生 v3");
        assert_eq!(vs[0].version, 3);
        assert_eq!(vs[1].version, 2);
        assert_eq!(vs[2].version, 1, "v1/v2 历史仍在");
        // 回滚不存在的版本 → NotFound
        assert!(matches!(
            store.diy_card_revert(&saved.code, 9, "t").unwrap_err(),
            Error::NotFound(_)
        ));
        // 正常回滚 v2 → v4
        let r4 = store
            .diy_card_revert(&saved.code, 2, "2026-12-16T10:06:00Z")
            .unwrap();
        assert_eq!(r4.name, "试作二号");
        assert_eq!(store.diy_card_versions(&saved.code).unwrap().len(), 4);
    }

    #[test]
    fn migration_v5_fresh_and_from_v4() {
        // 全新库：open 后 schema_version = 5，五表齐
        let tmp = TempDb::new("mig");
        let store = tmp.store();
        assert_eq!(schema_version(&store), 5);
        let tables = table_names(&store);
        for t in [
            "diy_cards",
            "diy_codes",
            "diy_versions",
            "diy_templates",
            "diy_packs",
        ] {
            assert!(tables.iter().any(|x| x == t), "缺表 {t}");
        }
        drop(store);

        // v4 旧库（手工建最小表）→ 打开无损升 v5
        let tmp4 = TempDb::new("mig4");
        {
            let conn = rusqlite::Connection::open(tmp4.db_path()).unwrap();
            conn.execute_batch(
                "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO meta VALUES('schema_version', '4');
                 CREATE TABLE analysis_states(deck_id TEXT PRIMARY KEY, params_json TEXT NOT NULL,
                     updated_at TEXT NOT NULL);
                 INSERT INTO analysis_states VALUES('d1', '{}', '2026-12-12T00:00:00Z');",
            )
            .unwrap();
        }
        let mut store = Store::open(&tmp4.db_path()).unwrap();
        assert_eq!(schema_version(&store), 5, "v4 → v5 顺序迁移");
        let deck: String = store
            .conn()
            .query_row(
                "SELECT deck_id FROM analysis_states WHERE deck_id = 'd1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(deck, "d1", "v4 数据无损");
        let mut rng = Rng::new(5);
        let saved = store
            .diy_card_save(&make_card("升版卡"), None, &mut rng, "2026-12-16T10:00:00Z")
            .unwrap();
        assert_eq!(saved.code.len(), 16, "升版后 DIY 表可用");
    }

    #[test]
    fn next_code_avoids_both_tables() {
        let tmp = TempDb::new("code");
        let mut store = tmp.store();
        let mut rng = Rng::new(77);
        let saved = store
            .diy_card_save(&make_card("占码卡"), None, &mut rng, "2026-12-16T10:00:00Z")
            .unwrap();
        store
            .write_tx(|conn| {
                conn.execute(
                    "INSERT INTO diy_codes(code, card_id, issued_at) \
                     VALUES('202612161200ZZZZ', 'other', 'x')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let code = store.diy_card_next_code(&mut rng).unwrap();
        assert_ne!(code, saved.code, "diy_cards 判重");
        assert_ne!(code, "202612161200ZZZZ", "diy_codes 判重");
        assert_eq!(code.len(), 16);
    }

    #[test]
    fn image_put_lifecycle() {
        let tmp = TempDb::new("img");
        let mut store = tmp.store();
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let jpg = [0xFFu8, 0xD8, 0xFF, 0xE0];
        // 插画：落盘 + 相对路径
        let rel = store
            .diy_image_put("202612161200AAAA", &data_url(&png))
            .unwrap();
        assert_eq!(rel, "diy/202612161200AAAA.png");
        assert!(tmp.diy_dir().join("202612161200AAAA.png").exists());
        // 换格式重传 → 旧扩展清掉（旧库 save_image 同口径）
        let rel2 = store
            .diy_image_put("202612161200AAAA", &data_url(&jpg))
            .unwrap();
        assert_eq!(rel2, "diy/202612161200AAAA.jpg");
        assert!(!tmp.diy_dir().join("202612161200AAAA.png").exists());
        // 缩略 / 种类 / 角标 / 预设图
        assert_eq!(
            store
                .diy_thumb_put("202612161200AAAA", &data_url(&png))
                .unwrap(),
            "diy/202612161200AAAA_thumb.png"
        );
        assert_eq!(
            store
                .diy_side_image_put("202612161200AAAA", DiySideImage::Type, &data_url(&jpg))
                .unwrap(),
            "diy/202612161200AAAA_type.jpg"
        );
        assert_eq!(
            store
                .diy_side_image_put("202612161200AAAA", DiySideImage::Corner, &data_url(&jpg))
                .unwrap(),
            "diy/202612161200AAAA_corner.jpg"
        );
        assert_eq!(
            store
                .diy_template_image_put("t20261216120000abcd", &data_url(&png))
                .unwrap(),
            "diy/templates/t20261216120000abcd.png"
        );
        assert!(tmp
            .diy_dir()
            .join("templates/t20261216120000abcd.png")
            .exists());
        // 伪造魔数 / 超 8MB → 拒
        assert!(store.diy_image_put("x", &data_url(b"MZ")).is_err());
        let mut big = vec![0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        big.resize(8 * 1024 * 1024 + 1, 0);
        assert!(store.diy_image_put("y", &data_url(&big)).is_err());
        // 缩略按文件存在性填充到 get / 索引行
        let saved = store
            .diy_card_save(&make_card("有图卡"), None, &mut Rng::new(9), "t")
            .unwrap();
        store.diy_thumb_put(&saved.code, &data_url(&png)).unwrap();
        let got = store.diy_card_get(&saved.code).unwrap().unwrap();
        assert_eq!(
            got.thumb_rel.as_deref(),
            Some(format!("diy/{}_thumb.png", saved.code).as_str())
        );
        let idx = store.list_cards_for_index().unwrap();
        assert_eq!(idx.len(), 1);
        assert_eq!(idx[0].thumb_rel, format!("diy/{}_thumb.png", saved.code));
    }

    #[test]
    fn index_view_maps_fields() {
        let tmp = TempDb::new("idx");
        let mut store = tmp.store();
        let mut rng = Rng::new(13);
        let saved = store
            .diy_card_save(&make_card("映射卡"), None, &mut rng, "2026-12-16T10:00:00Z")
            .unwrap();
        let idx = store.list_cards_for_index().unwrap();
        assert_eq!(idx.len(), 1);
        assert_eq!(idx[0].code, saved.code);
        assert_eq!(idx[0].name, "映射卡");
        assert_eq!(
            idx[0].rarity,
            kz_core::Rarity::Iron,
            "普通 → 铁卡（T18 视图档位近似）"
        );
        assert_eq!(idx[0].thumb_rel, "", "无图无缩略为空");
        assert_eq!(idx[0].layout["nameSize"], 90.0, "版式原样收存");
    }

    #[test]
    fn template_crud() {
        let tmp = TempDb::new("tpl");
        let mut store = tmp.store();
        let mut rng = Rng::new(21);
        let id = new_diy_template_id(&mut rng);
        let tpl = DiyTemplatePreset {
            id: id.clone(),
            kind: DiyPresetKind::Corner,
            name: "角标一号".to_owned(),
            image_rel: None,
            color_rgb: Some([255, 0, 0]),
            offset_x: 10.0,
            offset_y: -5.0,
            scale: 1.5,
            text: Some("国境".to_owned()),
            created_at: String::new(),
            updated_at: String::new(),
        };
        store
            .diy_template_save(&tpl, "2026-12-16T10:00:00Z")
            .unwrap();
        let got = store.diy_template_get(&id).unwrap().unwrap();
        assert_eq!(got.name, "角标一号");
        assert_eq!(got.color_rgb, Some([255, 0, 0]));
        assert_eq!(got.created_at, "2026-12-16T10:00:00Z");
        // 覆盖存 → created_at 保留、updated_at 前移
        let mut tpl2 = got.clone();
        tpl2.name = "角标改".to_owned();
        store
            .diy_template_save(&tpl2, "2026-12-16T10:01:00Z")
            .unwrap();
        let got = store.diy_template_get(&id).unwrap().unwrap();
        assert_eq!(got.name, "角标改");
        assert_eq!(got.created_at, "2026-12-16T10:00:00Z");
        assert_eq!(got.updated_at, "2026-12-16T10:01:00Z");
        assert_eq!(store.diy_template_list().unwrap().len(), 1);
        // 空名硬校验
        let mut bad = tpl.clone();
        bad.name = "  ".to_owned();
        assert!(matches!(
            store.diy_template_save(&bad, "t").unwrap_err(),
            Error::Rule(_)
        ));
        // 删除
        store.diy_template_delete(&id).unwrap();
        assert!(store.diy_template_get(&id).unwrap().is_none());
        assert!(matches!(
            store.diy_template_delete(&id).unwrap_err(),
            Error::NotFound(_)
        ));
    }

    #[test]
    fn pack_log_and_list() {
        let tmp = TempDb::new("pack");
        let mut store = tmp.store();
        store
            .diy_pack_log(5, 2, "第一次导入", "2026-12-16T10:00:00Z")
            .unwrap();
        store
            .diy_pack_log(1, 0, "", "2026-12-16T10:01:00Z")
            .unwrap();
        let list = store.diy_pack_list().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].count, 1, "新的在前");
        assert_eq!(list[1].count, 5);
        assert_eq!(list[1].template_count, 2);
        assert_eq!(list[1].note.as_deref(), Some("第一次导入"));
    }
}
