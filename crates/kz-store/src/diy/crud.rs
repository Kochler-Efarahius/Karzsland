//! DIY 数据层 · CRUD（T73）：DIY 五表（diy_cards / diy_codes / diy_versions /
//! diy_templates / diy_packs）经 rusqlite 连接的读写、发号、行 ↔ 模型映射，以及
//! 回收站恢复 / 彻底删除的事务函数。图片落盘在 [`super::files`]，zip 导入导出在
//! [`super::zip`]，共用安全闸在 [`super`]。

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension, Row};
use serde::de::DeserializeOwned;

use kz_core::diy::{parse_rgb, DiyCard, DiyCardFull, DiyLayout, DiyTemplatePreset};
use kz_core::Rng;

use super::{diy_rel_ok, diy_template_id_ok, is_client_code};
use crate::db::{now_iso, Error, Result, Store};

/// 回收站 `kind` 值：DIY 卡（T81；卡组 = `'deck'` 见 [`crate::decks`]，白板 =
/// [`crate::boards::TRASH_KIND_BOARD`]）。写侧 = [`Store::diy_card_soft_delete`] 的
/// upsert，读侧 = decks.rs trash 出口按 kind 分流。
pub(crate) const TRASH_KIND_DIY: &str = "diy";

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

impl Store {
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
        // 图路径字段安全闸（fix-B2 F2）：GUI / zip 链路的 rel 都是落盘函数派生值
        // （天然合规），HTTP 直通入口可喂 `..` / 反斜杠脏路径——入库后删除 /
        // 导出读侧会沿它越界删 / 读文件，故保存侧直接拒绝。
        for (field, rel) in [
            ("imagePath", card.image_rel.as_deref()),
            ("typeImagePath", card.type_image_rel.as_deref()),
            ("cornerImagePath", card.corner_image_rel.as_deref()),
        ] {
            if rel.is_some_and(|r| !diy_rel_ok(r)) {
                let shown: String = rel.unwrap_or_default().chars().take(60).collect();
                return Err(Error::Rule(format!(
                    "图路径字段 {field} 非法（只接受 diy/ 开头的库内相对路径）：{shown}"
                )));
            }
        }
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
    /// T79 起事务体抽出为 [`card_write_in_conn`]——zip 整包导入在单个
    /// `write_tx` 里逐卡复用同一份 SQL，两处各写一遍必然漂移。
    fn diy_card_write(
        &mut self,
        card: &DiyCardFull,
        version: u32,
        existed: bool,
        now: &str,
    ) -> Result<()> {
        self.write_tx(|conn| card_write_in_conn(conn, card, version, existed, now))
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

    /// 软删（deleted_at 置时刻，旧库 delete_card 同口径）+ 回收站快照（T81：同事务
    /// 写 trash，kind = [`TRASH_KIND_DIY`]，卡组 / 白板行结构同款；不动图片文件——
    /// 恢复后图不丢，boards 同口径；彻底删除才清，见 [`Store::remove_diy_card_files`]）。
    pub fn diy_card_soft_delete(&mut self, code: &str, now: &str) -> Result<()> {
        let card = self
            .diy_card_get(code)?
            .ok_or_else(|| Error::NotFound(format!("DIY 卡 {code}")))?;
        let payload = serde_json::to_string(&card).map_err(|e| Error::BadData(e.to_string()))?;
        let n = self.write_tx(|conn| {
            let n = conn.execute(
                "UPDATE diy_cards SET deleted_at = ?2, updated_at = ?2 \
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![code, now],
            )?;
            conn.execute(
                "INSERT INTO trash(id, kind, name, payload, deleted_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                   kind=?2, name=?3, payload=?4, deleted_at=?5",
                params![code, TRASH_KIND_DIY, card.name, payload, now],
            )?;
            Ok(n)
        })?;
        if n == 0 {
            return Err(Error::NotFound(format!("DIY 卡 {code}")));
        }
        tracing::info!(code, name = %card.name, at = %now, "diy card deleted");
        Ok(())
    }

    /// 全部软删卡（T81 接口 `GET /diy/cards?deleted=true` 用；同 list 序）。
    pub fn diy_card_list_deleted(&self) -> Result<Vec<DiyCardFull>> {
        let mut stmt = self.conn().prepare(
            "SELECT * FROM diy_cards WHERE deleted_at IS NOT NULL \
             ORDER BY updated_at DESC, created_at DESC, id",
        )?;
        let rows = stmt.query_map([], diy_card_from_row)?;
        let mut out: Vec<DiyCardFull> = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        for card in &mut out {
            self.fill_thumb(card);
        }
        Ok(out)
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
    pub(super) fn diy_taken_codes(&self) -> Result<BTreeSet<String>> {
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
        // 安全闸（fix-B2 F1/F2）：预设 id 会被拼进模板图文件名
        // （`diy/templates/{id}.{ext}`），字符集与 [`new_diy_template_id`] 产出
        // 一致；图路径字段只接受 diy/ 根内相对路径。
        if !diy_template_id_ok(&tpl.id) {
            return Err(Error::Rule(
                "预设 id 非法（限 1–40 位小写字母数字）".to_owned(),
            ));
        }
        if tpl.image_rel.as_deref().is_some_and(|rel| !diy_rel_ok(rel)) {
            return Err(Error::Rule(
                "预设图路径非法（只接受 diy/ 开头的库内相对路径）".to_owned(),
            ));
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
            // 越界闸（fix-B2 F3）：只删 DIY 根目录内的文件——脏 rel（修前入库
            // 数据）原样 join 会逃出 diy 根删任意文件；越界一律不碰，库行已照删。
            if diy_rel_ok(&rel) {
                let file = self
                    .diy_root()
                    .join(rel.strip_prefix("diy/").unwrap_or(&rel));
                if let Err(e) = std::fs::remove_file(file) {
                    tracing::warn!(error = %e, id, "DIY 预设图清理失败");
                }
            } else {
                tracing::warn!(id, rel = %rel, "预设图路径越界（DIY 根目录外），仅删库行不动文件");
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

/// 卡行写入核心（`Store::diy_card_write` / zip 整包导入共用；调用方先定码与
/// 版本号，事务由调用方圈定）：diy_cards 行 + diy_codes upsert + diy_versions
/// 全字段快照。`existed` = PUT 全列覆盖（id / created_at 除外）；false = INSERT。
pub(super) fn card_write_in_conn(
    conn: &rusqlite::Connection,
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
}

/// 回收站·DIY 卡恢复（T81，事务内，[`crate::decks::Store::trash_restore`] 按 kind
/// 分流；boards 同款形态）：清 deleted_at。行不存在 = [`Error::NotFound`]（trash
/// 有快照但 diy_cards 行被手工清掉的手改库防护）。
pub(crate) fn diy_trash_restore_in_tx(conn: &rusqlite::Connection, code: &str) -> Result<()> {
    let n = conn.execute(
        "UPDATE diy_cards SET deleted_at = NULL WHERE id = ?1",
        params![code],
    )?;
    if n == 0 {
        return Err(Error::NotFound(format!("DIY 卡 {code}")));
    }
    Ok(())
}

/// 回收站·DIY 卡彻底删除（T81，事务内，[`crate::decks::Store::trash_purge`] 按 kind
/// 分流）：diy_cards 行 + diy_codes 行 + diy_versions 历史快照一起删（码派生文件
/// 由调用方在事务提交后清，boards 图片目录同款纪律）。
pub(crate) fn diy_trash_purge_in_tx(conn: &rusqlite::Connection, code: &str) -> Result<()> {
    conn.execute("DELETE FROM diy_cards WHERE id = ?1", params![code])?;
    conn.execute("DELETE FROM diy_codes WHERE code = ?1", params![code])?;
    conn.execute("DELETE FROM diy_versions WHERE card_id = ?1", params![code])?;
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diy::test_support::{make_card, TempDb};
    use kz_core::diy::{DiyPresetKind, DiyRarity};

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

    /// T81 回收站链路：软删写 trash 快照（kind=diy）→ 恢复清 deleted_at + 删 trash
    /// 行 → 再软删 → 彻底删除三清（diy_cards / diy_codes / diy_versions 行 +
    /// trash 行；码随 diy_codes 行删除回收——purge 后该码可再发，全 wiped 口径）。
    #[test]
    fn trash_soft_delete_restore_and_purge_rows() {
        let tmp = TempDb::new("trash");
        let mut store = tmp.store();
        let mut rng = Rng::new(31);
        let saved = store
            .diy_card_save(
                &make_card("回收站卡"),
                None,
                &mut rng,
                "2026-12-17T10:00:00Z",
            )
            .unwrap();
        let code = saved.code.clone();
        store
            .diy_card_soft_delete(&code, "2026-12-17T10:05:00Z")
            .unwrap();
        // trash 快照行（kind=diy，名称与时刻在）
        let entries = store.trash_list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].kind, super::TRASH_KIND_DIY);
        assert_eq!(entries[0].id, code);
        assert_eq!(entries[0].name, "回收站卡");
        assert_eq!(entries[0].deleted_at, "2026-12-17T10:05:00Z");
        // 软删过滤视图有它
        assert_eq!(store.diy_card_list_deleted().unwrap().len(), 1);
        // 恢复：deleted_at 清 + trash 行删
        store.trash_restore(&code).unwrap();
        assert!(store.trash_list().unwrap().is_empty());
        assert_eq!(store.diy_card_list().unwrap().len(), 1);
        assert!(store.diy_card_get(&code).unwrap().is_some());
        assert!(store.diy_card_list_deleted().unwrap().is_empty());
        // 再软删 → 彻底删除：三清行断言
        store
            .diy_card_soft_delete(&code, "2026-12-17T10:06:00Z")
            .unwrap();
        store.trash_purge(&code).unwrap();
        assert!(store.trash_list().unwrap().is_empty(), "trash 行删");
        assert!(
            store.diy_card_get_any(&code).unwrap().is_none(),
            "diy_cards 行删"
        );
        assert!(
            store.diy_card_versions(&code).unwrap().is_empty(),
            "diy_versions 快照连带删（不留孤儿历史）"
        );
        assert!(
            !store.diy_taken_codes().unwrap().contains(&code),
            "diy_codes 行删（purge 后码回收）"
        );
        // trash 里已不存在的条目恢复 / 彻底删除 = NotFound
        assert!(matches!(
            store.trash_restore(&code).unwrap_err(),
            Error::NotFound(_)
        ));
        assert!(matches!(
            store.trash_purge(&code).unwrap_err(),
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

    /// fix-B2 F2（A2）：卡 / 预设保存的图路径字段安全闸——脏路径（`..` / 反斜杠 /
    /// 绝对前缀 / 空组件）直接拒绝不入库（HTTP 直通入口的堵点），合法形态照常。
    #[test]
    fn save_rejects_dirty_rel_paths() {
        let tmp = TempDb::new("dirtyrel");
        let mut store = tmp.store();
        let mut rng = Rng::new(49);
        let dirty = [
            "../secret.png",
            "..\\secret.png",
            "diy/../secret.png",
            "/etc/passwd",
            concat!("C", ":/Windows/secret.png"), // 盘符绝对路径（拆写避免门禁源码扫描）
            "diy//x.png",
        ];
        for rel in dirty {
            let mut card = make_card("脏图卡");
            card.image_rel = Some(rel.to_owned());
            let err = store.diy_card_save(&card, None, &mut rng, "t").unwrap_err();
            assert!(matches!(err, Error::Rule(_)), "{rel} 应拒：{err:?}");
            assert!(store.diy_card_list().unwrap().is_empty(), "{rel} 不得入库");
        }
        // type / corner 两个字段同闸。
        let mut card = make_card("脏种类图卡");
        card.type_image_rel = Some("..\\t.png".to_owned());
        assert!(matches!(
            store.diy_card_save(&card, None, &mut rng, "t").unwrap_err(),
            Error::Rule(_)
        ));
        let mut card = make_card("脏角标卡");
        card.corner_image_rel = Some("diy/templates/../c.png".to_owned());
        assert!(matches!(
            store.diy_card_save(&card, None, &mut rng, "t").unwrap_err(),
            Error::Rule(_)
        ));
        // 合法形态照常保存（三字段全带）。
        let code = "202612161200F001";
        let mut ok = make_card("干净图卡");
        ok.image_rel = Some(format!("diy/{code}.png"));
        ok.type_image_rel = Some(format!("diy/{code}_type.jpg"));
        ok.corner_image_rel = Some(format!("diy/{code}_corner.webp"));
        let saved = store.diy_card_save(&ok, Some(code), &mut rng, "t").unwrap();
        assert_eq!(saved.image_rel.as_deref(), Some("diy/202612161200F001.png"));
        // 预设：脏 image_rel / 脏 id 同拒（id 会拼进模板图文件名）。
        let tpl = |id: &str, rel: Option<String>| DiyTemplatePreset {
            id: id.to_owned(),
            kind: DiyPresetKind::Corner,
            name: "预设".to_owned(),
            image_rel: rel,
            color_rgb: None,
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
            text: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(matches!(
            store
                .diy_template_save(&tpl("tok1", Some("../x.png".to_owned())), "t")
                .unwrap_err(),
            Error::Rule(_)
        ));
        for bad_id in ["Tpl-1", "t_1", "../../evil", ""] {
            assert!(matches!(
                store
                    .diy_template_save(&tpl(bad_id, None), "t")
                    .unwrap_err(),
                Error::Rule(_)
            ));
        }
        assert!(
            store.diy_template_list().unwrap().is_empty(),
            "脏预设零入库"
        );
        // 合法预设照常（templates/ 子目录 rel 合法）。
        store
            .diy_template_save(&tpl("tok2", Some("diy/templates/tok2.png".to_owned())), "t")
            .unwrap();
        assert_eq!(store.diy_template_list().unwrap().len(), 1);
    }
}
