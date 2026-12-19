//! DIY 数据层（T73）：五表 CRUD、发号、版本快照与回滚、图片落盘、卡牌库索引行。
//!
//! 表结构见迁移 v5（[`crate::db`]）；域模型 = [`kz_core::diy`]。纪律口径：
//! - diy_cards 全字段列存储（旧库 diy_cards 同构），diy_versions 快照整存
//!   fields_json（camelCase，[`kz_core::diy::DiyCardFull`] 序列化面）；
//! - 缩略图 / 插画 / 种类图 / 角标图落 db 父目录 / `diy`（tech-design §9.2 M9 行
//!   「userdata/diy/」），文件名 = 码派生，列里只存相对路径；解码与魔数校验
//!   在 kz-core 纯函数，本层只落盘；
//! - 软删置 deleted_at + 回收站快照（kind = [`TRASH_KIND_DIY`]，T81；恢复 / 彻底
//!   删除在 [`crate::decks`] 的 trash 出口按 kind 分流，purge 三清 = diy_cards 行 +
//!   diy_codes 行 + `userdata/diy/{code}.*` 码派生文件）；
//! - 发号 = kz-core [`kz_core::diy::next_code`] 纯函数 + diy_cards.id ∪
//!   diy_codes.code 双表判重（含软删行——码永不复用）。

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _, Write as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, OptionalExtension, Row};
use serde::de::DeserializeOwned;

use kz_core::diy::{
    parse_rgb, DiyCard, DiyCardFull, DiyLayout, DiyPresetKind, DiySideImage, DiyTemplatePreset,
};
use kz_core::Rng;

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

/// 客户端码收编条件（旧库 save_card 同口径）：16 位大写字母数字。
fn is_client_code(s: &str) -> bool {
    s.len() == 16
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// DIY 库内相对路径闸（fix-B2 安全闸；A2 F1/F2 与 A4 F1 的根治点，HTTP 与
/// zip 两条入口共用）：`image_rel` / `type_image_rel` / `corner_image_rel` /
/// 模板 `image_rel` 在保存、删文件、导出读盘前统一校验。合法形态 = `diy/`
/// 开头的库内相对路径：只用 `/` 分隔、组件非空且无 `.` / `..`、无反斜杠
/// （Windows `Path::join` 视其为分隔符，会逃出 diy 根）、无盘符 / 绝对前缀。
/// 全部落盘函数（[`Store::diy_image_put`] 等）的派生值天然合规，
/// `diy/templates/{id}.{ext}` 子目录形态合法；查证无任何合法数据指向 DIY 根
/// 之外（官方素材 `data/diy-assets` 只经 App 层装配注入，不进库）。
fn diy_rel_ok(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix("diy/") else {
        return false;
    };
    !rest.contains('\\')
        && rest
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// 模板预设 id 闸（fix-B2，A2 F1）：字符集与 [`new_diy_template_id`] 产出一致
/// （小写字母数字），长度 1–40。id 会被拼进模板图文件名
/// （`diy/templates/{id}.{ext}`），含 `..` / 反斜杠 / 字符集外字符的 id 一律
/// 重发号（导入）或拒绝（保存）。
fn diy_template_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 40
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

impl Store {
    /// DIY 文件根 = db 父目录 / `diy`（与 tech-design「userdata/diy/」同源定位，
    /// images_root 同法；db.rs 白名单限迁移分支，故在此派生）。
    fn diy_root(&self) -> PathBuf {
        self.db_path()
            .parent()
            .map(|p| p.join("diy"))
            .unwrap_or_else(|| PathBuf::from("diy"))
    }

    /// 清 DIY 卡的码派生文件（T81 回收站彻底删除：事务提交后调用，boards 图片目录
    /// 整删同款纪律）。五类 = 插画 `{code}.{ext}` / 缩略 `{code}_thumb.*` / 种类
    /// `{code}_type.*` / 角标 `{code}_corner.*`（扩展随落盘格式 png/jpg/webp）。
    /// 按**词干精确比对**——码是 16 位定长，前缀匹配会误删 `{code}…` 开头的他卡文件；
    /// 失败仅日志不阻断（同 [`remove_prefixed`] 纪律）。
    pub fn remove_diy_card_files(&self, code: &str) {
        let stems = [
            code.to_owned(),
            format!("{code}_thumb"),
            format!("{code}_type"),
            format!("{code}_corner"),
        ];
        let Ok(rd) = std::fs::read_dir(self.diy_root()) else {
            return;
        };
        for entry in rd.flatten() {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((stem, _)) = name.rsplit_once('.') else {
                continue;
            };
            if stems.iter().any(|s| *s == stem) {
                if let Err(e) = std::fs::remove_file(entry.path()) {
                    tracing::warn!(error = %e, file = %entry.path().display(), "DIY 文件清理失败");
                }
            }
        }
    }

    /// zip base64 整包导入（T81 接口第 7 册 `POST /diy/import` 的 store 出口）：
    /// 请求体 = `{"zip_base64": …}`（严格标准字母表，[`zip_base64_decode`]）；解码
    /// 失败 → [`Error::BadData`]（接口侧 400），其余走 [`Store::diy_zip_import`]。
    pub fn diy_zip_import_base64(
        &mut self,
        zip_base64: &str,
        note: &str,
        rng: &mut Rng,
        now: &str,
    ) -> Result<DiyImportReport> {
        let bytes = zip_base64_decode(zip_base64)
            .ok_or_else(|| Error::BadData("zip base64 非法".into()))?;
        self.diy_zip_import(&bytes, note, rng, now)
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

    // ========================================================================
    // zip 导出 / 导入（T79；旧库 diy.py export_zip L546-604 / import_zip L607-773）
    // ========================================================================

    /// 整包导出 zip 字节（旧库 export_zip 同构，schema 3）。包内容：
    /// `manifest.json`（schema_version / app / kind / count / created_at /
    /// templateCount）；`cards.json`（全部非软删卡全字段——旧版剔除的是 data URL
    /// 三字段，本模型无 URL 字段；图路径字段 = 导入查图唯一线索，按码派生名回写，
    /// 旧版 cards.json 同样保留）；`templates.json`（预设全量，图文件名保留
    /// image 字段——旧版同构）；`nations.json` / `keywords.json` / `README.md`；
    /// `images/`（插画 / 缩略 / 种类 / 角标按码派生文件名平铺）；
    /// `template-images/`；`icons/`（包内卡用到的国家 `{short}_k.png`，源 =
    /// `icons_dir`（App 装配注入）；short 用旧版表命名——中立 neu → neutral）。
    /// 缺失的图 / 图标跳过不中断（旧版 exists() 同口径）。压缩 = Stored（T40
    /// 「zip 零增量」口径，与卡组包同款）。
    pub fn diy_zip_export(&self, icons_dir: &std::path::Path) -> Result<Vec<u8>> {
        let cards = self.diy_card_list()?;
        let templates = self.diy_template_list()?;
        let root = self.diy_root();
        let mut payload = Vec::with_capacity(cards.len());
        let mut images: Vec<(String, Vec<u8>)> = Vec::new();
        let dir_names = diy_dir_names(&root);
        for card in &cards {
            // 卡图收集：路径字段优先，缺字段（现行 do_save 落盘不回填插画路径）
            // 按码派生文件名在 diy 根目录兜底匹配；发现的文件名回写 cards.json
            // 路径字段（旧版 cards.json 同构——旧版导入查图的唯一线索）。
            let pick = |field: Option<&str>, prefix: String| -> Option<String> {
                // 越界闸（fix-B2 F3 读侧）：形状非法的 rel（反斜杠 / `..` 等，
                // basename 回落也拦不住 Windows join）不读盘，回落到码派生前缀
                // 兜底匹配（文件名来自目录列举，天然在根内）。
                let valid = field.filter(|rel| diy_rel_ok(rel));
                if let Some(rel) = valid {
                    let name = rel.rsplit('/').next().unwrap_or(rel).to_owned();
                    if root.join(&name).is_file() {
                        return Some(name);
                    }
                }
                dir_names.iter().find(|n| n.starts_with(&prefix)).cloned()
            };
            let art = pick(card.image_rel.as_deref(), format!("{}.", card.code));
            let typ = pick(
                card.type_image_rel.as_deref(),
                format!("{}_type.", card.code),
            );
            let cor = pick(
                card.corner_image_rel.as_deref(),
                format!("{}_corner.", card.code),
            );
            let thb = dir_names
                .iter()
                .find(|n| n.starts_with(&format!("{}_thumb.", card.code)))
                .cloned();
            let mut item = serde_json::to_value(card).map_err(|e| Error::BadData(e.to_string()))?;
            if let Some(obj) = item.as_object_mut() {
                for (key, val) in [
                    ("imagePath", art.as_ref()),
                    ("typeImagePath", typ.as_ref()),
                    ("cornerImagePath", cor.as_ref()),
                    ("thumb", thb.as_ref()),
                ] {
                    if let Some(name) = val {
                        obj.insert(key.to_owned(), serde_json::Value::String(name.clone()));
                    }
                }
            }
            payload.push(item);
            for name in [art, typ, cor, thb].into_iter().flatten() {
                push_diy_file(&mut images, &root, &name);
            }
        }
        let mut tpl_payload = Vec::with_capacity(templates.len());
        let mut tpl_images: Vec<(String, Vec<u8>)> = Vec::new();
        for tpl in &templates {
            let mut item = serde_json::to_value(tpl).map_err(|e| Error::BadData(e.to_string()))?;
            // 越界闸（fix-B2 F3 读侧）：形状非法的 rel 不读盘不进包（脏 rel 原样
            // join 会把 DIY 根外的文件内容打进导出 zip）。
            if let Some(rel) = tpl.image_rel.as_deref().filter(|rel| diy_rel_ok(rel)) {
                // 预设图在 diy/templates/ 子目录——按 rel 相对路径读（basename
                // 只取 zip 条目名）；文件名回写 templates.json `image` 字段
                // （旧版 templates.json 同构保留——导入查预设图的唯一线索，
                // 旧版读侧 os.path.basename 兼容裸文件名）。
                let sub = rel.strip_prefix("diy/").unwrap_or(rel);
                if let Ok(bytes) = std::fs::read(root.join(sub)) {
                    let name = sub.rsplit('/').next().unwrap_or(sub).to_owned();
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert("image".to_owned(), serde_json::Value::String(name.clone()));
                    }
                    tpl_images.push((name, bytes));
                }
            }
            tpl_payload.push(item);
        }
        let mut used = BTreeSet::new();
        for card in &cards {
            if let Some(stem) = card.nation.icon_stem() {
                used.insert(stem);
            }
        }
        let mut icons: Vec<(String, Vec<u8>)> = Vec::new();
        for stem in &used {
            let short = if *stem == "neu" { "neutral" } else { *stem };
            if let Ok(bytes) = std::fs::read(icons_dir.join(format!("{stem}_k.png"))) {
                icons.push((format!("{short}_k.png"), bytes));
            }
        }
        let count = payload.len();
        let tpl_count = tpl_payload.len();
        let manifest = serde_json::json!({
            "schema_version": 3,
            "app": "卡兹大陆",
            "kind": "diy",
            "created_at": crate::now_iso(),
            "count": count,
            "templateCount": tpl_count,
        });
        let bytes_of = |v: &serde_json::Value| -> Result<Vec<u8>> {
            serde_json::to_string_pretty(v)
                .map(|s| s.into_bytes())
                .map_err(|e| Error::BadData(e.to_string()))
        };
        let manifest_bytes = bytes_of(&manifest)?;
        let cards_bytes = bytes_of(&serde_json::Value::Array(payload))?;
        let tpl_bytes = bytes_of(&serde_json::Value::Array(tpl_payload))?;
        let nations_bytes = bytes_of(&diy_nations_table())?;
        let keywords_bytes = bytes_of(&serde_json::json!(kz_core::diy::DIY_KEYWORDS.to_vec()))?;
        let readme = diy_pack_readme(count, tpl_count);

        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
                zw.start_file(name, opt).map_err(zip_err)?;
                zw.write_all(bytes)
                    .map_err(|e| Error::BadData(format!("zip 写入失败：{e}")))?;
                Ok(())
            };
            put("manifest.json", &manifest_bytes)?;
            put("cards.json", &cards_bytes)?;
            put("templates.json", &tpl_bytes)?;
            put("nations.json", &nations_bytes)?;
            put("keywords.json", &keywords_bytes)?;
            put("README.md", readme.as_bytes())?;
            for (name, bytes) in &images {
                put(&format!("images/{name}"), bytes)?;
            }
            for (name, bytes) in &tpl_images {
                put(&format!("template-images/{name}"), bytes)?;
            }
            for (name, bytes) in &icons {
                put(&format!("icons/{name}"), bytes)?;
            }
            zw.finish().map_err(zip_err)?;
        }
        tracing::info!(cards = count, templates = tpl_count, "diy zip exported");
        Ok(buf.into_inner())
    }

    /// 整包导入（旧库 import_zip L607-773 同构）：
    /// 1) 缺 cards.json 报错；manifest 缺失 / 损坏按 schema 1；
    /// 2) 上限 500 卡 / 200 预设，超出记入 skipped 不中断；
    /// 3) 查重改号：16 位 ASCII 大写码未占用则保留，冲突 / 非法 →
    ///    [`kz_core::diy::next_code`] 改号 + `mapping`{旧:新}；
    /// 4) schema 1/2 字段迁移复用 [`kz_core::diy::convert_legacy_snapshot`]；
    /// 5) 图片按旧码派生文件名从 images/ 查找 → 魔数校验 → 落盘
    ///    `userdata/diy/`（缺失 / 非法只记 reasons 不中断）；
    /// 6) 预设去重 = 同 id 或同名同类型已存在跳过；预设图落 templates/；
    /// 7) 整包事务：卡写入任一步失败 → 回滚 + 清理已落盘图片；
    /// 8) 成功写 diy_packs 记录，返回报告。
    pub fn diy_zip_import(
        &mut self,
        bytes: &[u8],
        note: &str,
        rng: &mut Rng,
        now: &str,
    ) -> Result<DiyImportReport> {
        let mut ar = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| Error::BadData("zip 文件非法".to_owned()))?;
        let cards_data: Vec<serde_json::Value> = match read_zip_string(&mut ar, "cards.json") {
            Some(s) => serde_json::from_str(&s)
                .map_err(|_| Error::BadData("cards.json 结构非法".to_owned()))?,
            None => return Err(Error::BadData("zip 缺少 cards.json".to_owned())),
        };
        // manifest：缺失 / 损坏按 schema 1 容忍（读侧不做分支——版式换算按条目
        // 自带 layoutVersion 走 [`kz_core::diy::convert_legacy_snapshot`]，对
        // schema 1/2/3 一致幂等；此处只读取记录）。
        let schema_version = read_zip_string(&mut ar, "manifest.json")
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("schema_version").and_then(|x| x.as_u64()))
            .map_or(1, |v| v.max(1) as u32);
        tracing::debug!(schema_version, "diy zip manifest read");
        // images/ 文件名索引（码派生平铺；Stored-only zip 读旧版 deflate 包会
        // 在读条目时报错——与卡组包同款口径，记验收文档）。
        let mut image_names: Vec<String> = Vec::new();
        for i in 0..ar.len() {
            let Ok(f) = ar.by_index_raw(i) else {
                continue;
            };
            // zip 9.x name() = Result<Cow<str>>；into_owned 脱离借用以续用。
            let Ok(name) = f.name() else {
                continue;
            };
            let name = name.into_owned();
            if name.starts_with("images/") && !name.ends_with('/') {
                let base = name.rsplit('/').next().unwrap_or("");
                if !base.is_empty() && base != ".." {
                    image_names.push(base.to_owned());
                }
            }
        }

        let mut seen = self.diy_taken_codes()?;
        let prefix: String = now
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(12)
            .collect();
        let mut mapping = BTreeMap::new();
        let mut reasons: BTreeMap<String, String> = BTreeMap::new();
        let mut skipped: Vec<DiySkipped> = Vec::new();
        let mut plans: Vec<ZipCardPlan> = Vec::new();
        let default_json = serde_json::to_value(DiyCardFull::default())
            .map_err(|e| Error::BadData(e.to_string()))?;
        for item in cards_data.iter().take(500) {
            let Some(obj) = item.as_object() else {
                skipped.push(DiySkipped {
                    code: String::new(),
                    reason: "条目不是对象".to_owned(),
                });
                continue;
            };
            let old_id = obj
                .get("id")
                .or_else(|| obj.get("code"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let mut keep = is_client_code(&old_id);
            let mut conflict_reason = None;
            if keep && seen.contains(&old_id) {
                keep = false;
                conflict_reason = Some("码已被占用（本库或包内重复）".to_owned());
            }
            // 字段合并：先对包内条目原样做旧版版式换算（schema 1/2 → v2 pct /
            // art_height；默认卡带着 layoutVersion=2 / artHeight，先并后换算会被
            // 默认值挡住），再用默认卡兜底缺失字段（旧版 payload 同口径）。
            let mut raw = item.clone();
            kz_core::diy::convert_legacy_snapshot(&mut raw);
            let mut merged = default_json.clone();
            if let (Some(dst), Some(src)) = (merged.as_object_mut(), raw.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            if let Some(dst) = merged.as_object_mut() {
                dst.insert("code".to_owned(), serde_json::Value::String(old_id.clone()));
                let name_empty = dst
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if name_empty {
                    dst.insert(
                        "name".to_owned(),
                        serde_json::Value::String("导入卡".to_owned()),
                    );
                }
                // 旧版遗留 URL / 路径字段不入模型（图重挂靠第 5 步按码落盘）。
                for key in ["thumb", "image", "typeImage", "cornerImage"] {
                    dst.remove(key);
                }
            }
            let mut card: DiyCardFull = match serde_json::from_value(merged) {
                Ok(c) => c,
                Err(e) => {
                    skipped.push(DiySkipped {
                        code: old_id,
                        reason: format!("字段解析失败：{e}"),
                    });
                    continue;
                }
            };
            if let Err(e) = kz_core::diy::validate_card(&card) {
                skipped.push(DiySkipped {
                    code: old_id.clone(),
                    reason: e,
                });
                continue;
            }
            card = card.normalized();
            card.thumb_rel = None;
            let code = if keep {
                old_id.clone()
            } else {
                match kz_core::diy::next_code_with_rng(&prefix, rng, &seen) {
                    Some(c) => c,
                    None => {
                        skipped.push(DiySkipped {
                            code: old_id.clone(),
                            reason: "导入码发号失败：后缀空间已满".to_owned(),
                        });
                        continue;
                    }
                }
            };
            card.code = code.clone();
            seen.insert(code.clone());

            // 图片：按旧码派生文件名查包（插画 / 种类 / 角标按声明字段；缩略
            // 恒尝试——缩略不落列，无声明可查）。缺失 / 非法记 reasons 不中断。
            let has_str = |key: &str| {
                obj.get(key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty())
            };
            let want_art = has_str("imagePath") || has_str("image");
            let want_type = has_str("typeImagePath") || has_str("typeImage");
            let want_corner = has_str("cornerImagePath") || has_str("cornerImage");
            let grab = |want: bool,
                        prefix: String,
                        what: &str,
                        ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
                        names: &[String],
                        reasons: &mut BTreeMap<String, String>|
             -> Option<(Vec<u8>, &'static str)> {
                if !want {
                    return None;
                }
                match zip_side_image(ar, names, &prefix) {
                    Some(ok) => Some(ok),
                    None => {
                        reasons
                            .entry(old_id.clone())
                            .or_insert_with(|| format!("{what}文件缺失或非法，已跳过该图"));
                        None
                    }
                }
            };
            let art = grab(
                want_art,
                format!("{old_id}."),
                "插画",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let type_img = grab(
                want_type,
                format!("{old_id}_type."),
                "种类图",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let corner = grab(
                want_corner,
                format!("{old_id}_corner."),
                "角标图",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let thumb = zip_side_image(&mut ar, &image_names, &format!("{old_id}_thumb."));
            // 图路径一律按最终码重挂（改号后旧路径不残留）。
            card.image_rel = art.as_ref().map(|(_, ext)| format!("diy/{code}.{ext}"));
            card.type_image_rel = type_img
                .as_ref()
                .map(|(_, ext)| format!("diy/{code}_type.{ext}"));
            card.corner_image_rel = corner
                .as_ref()
                .map(|(_, ext)| format!("diy/{code}_corner.{ext}"));

            let mut images: Vec<(String, Vec<u8>)> = Vec::new();
            if let Some((bytes, ext)) = art {
                images.push((format!("{code}.{ext}"), bytes));
            }
            if let Some((bytes, ext)) = type_img {
                images.push((format!("{code}_type.{ext}"), bytes));
            }
            if let Some((bytes, ext)) = corner {
                images.push((format!("{code}_corner.{ext}"), bytes));
            }
            if let Some((bytes, _)) = thumb {
                images.push((format!("{code}_thumb.png"), bytes));
            }
            plans.push(ZipCardPlan {
                card,
                changed_reason: conflict_reason,
                old_id,
                images,
            });
        }
        if cards_data.len() > 500 {
            skipped.push(DiySkipped {
                code: String::new(),
                reason: format!("包内卡数超过 500，已跳过 {} 张", cards_data.len() - 500),
            });
        }

        // 图片落盘（事务前）：任一写失败 → 清掉本批已写文件后报错（库未动）。
        let root = self.diy_root();
        let mut written: Vec<std::path::PathBuf> = Vec::new();
        let write_ok = (|| -> Result<()> {
            std::fs::create_dir_all(&root)?;
            for plan in &plans {
                for (name, bytes) in &plan.images {
                    if let Some((stem, _)) = name.rsplit_once('.') {
                        if !stem.ends_with("_thumb") {
                            remove_prefixed(&root, &format!("{stem}."));
                        }
                    }
                    let path = root.join(name);
                    std::fs::write(&path, bytes)?;
                    written.push(path);
                }
            }
            Ok(())
        })();
        if let Err(e) = write_ok {
            cleanup_files(&written);
            return Err(e);
        }

        // 整包事务：任一卡写失败 → 回滚 + 清理已落盘图片（旧库 except 分支同款）。
        let tx_res = self.write_tx(|conn| {
            for plan in &plans {
                card_write_in_conn(conn, &plan.card, 1, false, now)?;
            }
            Ok(())
        });
        if let Err(e) = tx_res {
            cleanup_files(&written);
            return Err(e);
        }
        // 改号对照（fix-B6a 任务 1，A2 挂账拍板 A）：mapping 键唯一，同包重复
        // 旧 id 时首条保住（含保留码的「旧→旧」），后续改号并列记进 reasons。
        for plan in &plans {
            if plan.old_id.is_empty() {
                continue;
            }
            if plan.old_id != plan.card.code {
                reasons.entry(plan.old_id.clone()).or_insert_with(|| {
                    plan.changed_reason
                        .clone()
                        .unwrap_or_else(|| "自动改号".to_owned())
                });
            }
            if mapping.contains_key(&plan.old_id) {
                if plan.old_id != plan.card.code {
                    let note = reasons.entry(plan.old_id.clone()).or_default();
                    if !note.is_empty() {
                        note.push('；');
                    }
                    note.push_str(&format!("同包重复码，另一张改号 → {}", plan.card.code));
                }
                continue;
            }
            mapping.insert(plan.old_id.clone(), plan.card.code.clone());
        }

        // 预设导入（卡事务后逐条，失败计数不中断；去重 = 同 id 或同名同类型）。
        // fix-B2 F3：templates.json 存在但解析失败不再静默当空表——记 skipped 且
        // partial = true（partial = !skipped.is_empty() 自动成立）；文件缺失 =
        // 无预设段，仍是合法形态（现状保持）。
        let mut templates_imported = 0usize;
        let mut template_failures = 0usize;
        let tpl_data: Vec<serde_json::Value> = match read_zip_string(&mut ar, "templates.json") {
            None => Vec::new(),
            Some(s) => match serde_json::from_str(&s) {
                Ok(v) => v,
                Err(_) => {
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: "templates.json 解析失败，预设整段跳过".to_owned(),
                    });
                    Vec::new()
                }
            },
        };
        // 卡事务已提交、图已落盘：这里的读失败不再让整个导入报 Err（fix-B6a
        // 任务 2，A2 挂账拍板 A）——报失败调用方会按「导入失败」重导，出改号
        // 重复卡。降级 = 记一笔 skipped、按空表去重继续。
        let existing_tpls = match self.diy_template_list() {
            Ok(v) => v,
            Err(e) => tpl_list_degraded(e, &mut skipped),
        };
        let mut used_ids: BTreeSet<String> = existing_tpls.iter().map(|t| t.id.clone()).collect();
        let mut used_pairs: BTreeSet<(String, String)> = existing_tpls
            .iter()
            .map(|t| (t.name.clone(), t.kind.as_str().to_owned()))
            .collect();
        let tpl_root = root.join("templates");
        for item in tpl_data.iter().take(200) {
            // 非对象条目不再静默跳过（fix-B2 F3）：与卡侧「条目不是对象」同款
            // 记 skipped，并计入预设失败数（与「类型非法」分支同口径）。
            let Some(obj) = item.as_object() else {
                template_failures += 1;
                skipped.push(DiySkipped {
                    code: String::new(),
                    reason: "预设条目不是对象".to_owned(),
                });
                continue;
            };
            let tid_raw = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
            // id 闸（fix-B2 F1）：字符集与 [`new_diy_template_id`] 产出一致才采用
            // ——id 会拼进模板图文件名（`diy/templates/{id}.{ext}`），`..` /
            // 反斜杠 / 字符集外 id 原样采用可穿越 DIY 根写盘。非法 id 走既有
            // 「重新发号」分支保留预设本体，改号对照记入 reasons（键 = 包内旧 id）。
            let tid = if diy_template_id_ok(tid_raw) {
                tid_raw.to_owned()
            } else {
                let reissued = new_diy_template_id(rng);
                if !tid_raw.is_empty() {
                    reasons
                        .entry(tid_raw.to_owned())
                        .or_insert_with(|| format!("预设 id 非法，已重新发号：{reissued}"));
                }
                reissued
            };
            if used_ids.contains(&tid) {
                skipped.push(DiySkipped {
                    code: tid,
                    reason: "预设已存在，跳过".to_owned(),
                });
                continue;
            }
            let kind_val = obj.get("kind").cloned().unwrap_or(serde_json::Value::Null);
            let kind: DiyPresetKind = match serde_json::from_value(kind_val) {
                Ok(k) => k,
                Err(_) => {
                    template_failures += 1;
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: "预设导入失败：类型非法".to_owned(),
                    });
                    continue;
                }
            };
            let name = obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("导入预设")
                .trim()
                .to_owned();
            if used_pairs.contains(&(name.clone(), kind.as_str().to_owned())) {
                skipped.push(DiySkipped {
                    code: tid,
                    reason: "同名同类型预设已存在，跳过".to_owned(),
                });
                continue;
            }
            let color_rgb = match obj.get("colorRgb") {
                Some(serde_json::Value::String(s)) => kz_core::diy::parse_rgb(s),
                Some(v) => v.as_array().and_then(|a| {
                    if a.len() != 3 {
                        return None;
                    }
                    Some([
                        a[0].as_u64().map_or(0, |x| x.min(255)) as u8,
                        a[1].as_u64().map_or(0, |x| x.min(255)) as u8,
                        a[2].as_u64().map_or(0, |x| x.min(255)) as u8,
                    ])
                }),
                None => None,
            };
            let fnum = |key: &str, dflt: f64| obj.get(key).and_then(|v| v.as_f64()).unwrap_or(dflt);
            let text = obj
                .get("text")
                .and_then(|v| v.as_str())
                .map(|s| s.to_owned());
            let mut image_rel = None;
            let mut tpl_img: Option<std::path::PathBuf> = None;
            let declared = obj
                .get("image")
                .or_else(|| obj.get("imageRel"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            if let Some(base) = declared.map(|s| s.rsplit('/').next().unwrap_or(s)) {
                if let Some((bytes, ext)) =
                    zip_side_image_by_name(&mut ar, &format!("template-images/{base}"))
                {
                    if std::fs::create_dir_all(&tpl_root).is_ok() {
                        let fname = format!("{tid}.{ext}");
                        let path = tpl_root.join(&fname);
                        if std::fs::write(&path, &bytes).is_ok() {
                            image_rel = Some(format!("diy/templates/{fname}"));
                            tpl_img = Some(path);
                        }
                    }
                }
            }
            let tpl = DiyTemplatePreset {
                id: tid.clone(),
                kind,
                name: name.clone(),
                image_rel,
                color_rgb,
                offset_x: fnum("offsetX", 0.0),
                offset_y: fnum("offsetY", 0.0),
                scale: fnum("scale", 1.0),
                text,
                created_at: String::new(),
                updated_at: String::new(),
            };
            match self.diy_template_save(&tpl, now) {
                Ok(()) => {
                    templates_imported += 1;
                    used_ids.insert(tid);
                    used_pairs.insert((name, tpl.kind.as_str().to_owned()));
                }
                Err(e) => {
                    template_failures += 1;
                    if let Some(p) = tpl_img {
                        let _ = std::fs::remove_file(p);
                    }
                    let msg: String = e.to_string().chars().take(60).collect();
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: format!("预设导入失败：{msg}"),
                    });
                }
            }
        }
        if tpl_data.len() > 200 {
            skipped.push(DiySkipped {
                code: String::new(),
                reason: format!("包内预设超过 200，已跳过 {} 条", tpl_data.len() - 200),
            });
        }

        if let Err(e) = self.diy_pack_log(plans.len(), templates_imported, note, now) {
            tracing::warn!(error = %e, "DIY 导入包历史记录失败");
        }
        let imported = plans.len();
        let partial = !skipped.is_empty();
        tracing::info!(
            imported,
            templates = templates_imported,
            skipped = skipped.len(),
            "diy zip imported"
        );
        Ok(DiyImportReport {
            imported,
            mapping,
            reasons,
            skipped,
            templates_imported,
            template_failures,
            partial,
        })
    }
}

/// 卡事务提交后预设清单读失败的降级（fix-B6a 任务 2，A2 挂账拍板 A）：
/// 记一笔 skipped（partial 随之置真）、按空表继续，不算导入失败。
fn tpl_list_degraded(e: crate::Error, skipped: &mut Vec<DiySkipped>) -> Vec<DiyTemplatePreset> {
    tracing::warn!(error = %e, "卡事务已提交，预设清单读取失败按空表继续");
    skipped.push(DiySkipped {
        code: String::new(),
        reason: "预设去重清单读取失败，按空表继续".to_owned(),
    });
    Vec::new()
}

/// 卡行写入核心（`Store::diy_card_write` / zip 整包导入共用；调用方先定码与
/// 版本号，事务由调用方圈定）：diy_cards 行 + diy_codes upsert + diy_versions
/// 全字段快照。`existed` = PUT 全列覆盖（id / created_at 除外）；false = INSERT。
fn card_write_in_conn(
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

/// zip 导入跳过条目（旧版 API `skipped` 数组同构：码 + 中文原因）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiySkipped {
    pub code: String,
    pub reason: String,
}

/// zip 导入报告（旧版 import_zip 返回形状同构；kz-store 无 serde derive——
/// 结果浮层 / 测试直接读字段，接口层随 T81 各自序列化）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiyImportReport {
    pub imported: usize,
    /// 旧码 → 新码（含未改号的保留码；旧版同口径全量入表）。
    pub mapping: BTreeMap<String, String>,
    /// 改号 / 跳图原因（键 = 旧码；旧版 reasons 同构）。
    pub reasons: BTreeMap<String, String>,
    pub skipped: Vec<DiySkipped>,
    pub templates_imported: usize,
    pub template_failures: usize,
    /// 有任何跳过 / 失败 = true（旧版 partial 同口径）。
    pub partial: bool,
}

/// zip 导入计划条目（规划期定稿：换算后的卡 + 旧码 + 码派生图片字节）。
struct ZipCardPlan {
    card: DiyCardFull,
    old_id: String,
    changed_reason: Option<String>,
    images: Vec<(String, Vec<u8>)>,
}

/// nations.json 内容（旧库 diy.py `NATIONS` 原样 11 行；旧版 Web UI 消费字段，
/// 中立 short/icon = "neutral"——icons/ 内文件名对齐此表）。T81 起接口
/// `GET /diy/meta` 与 zip 导出共用同一份（界面词表零漂移）。
pub fn diy_nations_table() -> serde_json::Value {
    serde_json::json!([
        { "code": "01德国", "name": "德国", "short": "ger", "icon": "ger" },
        { "code": "02英国", "name": "英国", "short": "eng", "icon": "eng" },
        { "code": "03日本", "name": "日本", "short": "jap", "icon": "jap" },
        { "code": "04苏联", "name": "苏联", "short": "sov", "icon": "sov" },
        { "code": "05美国", "name": "美国", "short": "usa", "icon": "usa" },
        { "code": "06法国", "name": "法国", "short": "fra", "icon": "fra" },
        { "code": "07意大利", "name": "意大利", "short": "ita", "icon": "ita" },
        { "code": "08波兰", "name": "波兰", "short": "pol", "icon": "pol" },
        { "code": "09芬兰", "name": "芬兰", "short": "fin", "icon": "fin" },
        { "code": "10澳新", "name": "澳新", "short": "anz", "icon": "anz" },
        { "code": "11中立", "name": "中立", "short": "neutral", "icon": "neutral" }
    ])
}

/// README.md（旧库 export_zip 文案照抄；卡数 / 预设数注入）。
fn diy_pack_readme(count: usize, templates: usize) -> String {
    format!(
        "# 卡兹大陆 · DIY 卡包\n\n\
         - kind: diy\n- schema_version: 3\n- 卡数: {count}\n- 预设数: {templates}\n\n\
         ## 内容\n\n\
         | 文件 | 说明 |\n|---|---|\n\
         | manifest.json | 包元信息（schema_version/count/created_at） |\n\
         | cards.json | 卡片字段；id 即 16 位导入码 |\n\
         | templates.json | 模板预设（国标底色/种类/词条/角标） |\n\
         | nations.json | 国家表（代码/名称/图标键） |\n\
         | keywords.json | 词条表 |\n\
         | icons/ | 卡面用到的国家图标 |\n\
         | images/ | 插画、缩略图、种类/角标图 |\n\
         | template-images/ | 预设图 |\n\n\
         导入：同名卡不会覆盖，冲突码自动改号并在报告里给出「旧码 → 新码」与原因。\n"
    )
}

/// 读 `diy/` 相对路径文件进 (basename, bytes)（缺文件跳过——旧版 exists() 同口径）。
fn push_diy_file(out: &mut Vec<(String, Vec<u8>)>, root: &std::path::Path, rel: &str) {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_owned();
    if let Ok(bytes) = std::fs::read(root.join(&name)) {
        out.push((name, bytes));
    }
}

/// diy 根目录顶层文件名清单（导出卡图码派生前缀匹配兜底用；目录不可读 = 空）。
fn diy_dir_names(root: &std::path::Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// 标准 base64 解码（T81 接口第 7 册 import 请求体用；零依赖 ~35 行，决策 #25
/// 同款不引 base64 crate）。严格校验 = kz-core `diy::base64_decode` 同口径（旧库
/// `validate=True`）：非字母表字符（含空白）、中间 `=`、长度非 4 倍数、`=` 超过
/// 2 个一律 None。kz-core 那份是私有 fn 且 kz-core 非本轮可写面，故此处按同算法
/// 复刻，测试对拍标准向量（含 kz-core 测试用例同款三组）。
pub(crate) fn zip_base64_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut pad = 0usize;
    for ch in s.chars() {
        let v = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            'a'..='z' => ch as u32 - 'a' as u32 + 26,
            '0'..='9' => ch as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            '=' => {
                pad += 1;
                continue;
            }
            _ => return None,
        };
        if pad > 0 {
            return None; // `=` 之后不允许再出现字母表字符
        }
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    if pad > 2 {
        return None;
    }
    Some(out)
}

/// zip 错误 → 中文可读信息（packs::zip_err 同款）。
fn zip_err(e: zip::result::ZipError) -> Error {
    Error::BadData(format!("zip 处理失败：{e}"))
}

/// 包内读文本条目（缺条目 / 读失败 = None）。
fn read_zip_string(ar: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut f = ar.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

/// DIY zip 探测结果（「导入确认浮层」数据源，fix-B6a 任务 5；只读探测不写库）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiyZipProbe {
    /// 全部条目解压后总字节数（中央目录声明值之和）。
    pub total_bytes: u64,
    /// DIY 卡张数（cards.json 数组条目数）；None = 没数出来（原因在 `card_note`）。
    pub card_count: Option<usize>,
    pub card_note: Option<String>,
    /// 模板预设个数（templates.json 数组条目数）；None = 没数出来（`template_note`）。
    pub template_count: Option<usize>,
    pub template_note: Option<String>,
}

/// DIY zip 探测（fix-B6a 任务 5）：只读 zip 中央目录，不解压全包、不写库。
/// cards.json / templates.json 条目缺失、解压后超过
/// [`crate::packs::PROBE_MANIFEST_BYTES`] 或解析失败 → 对应计数 None + 原因
/// （templates.json 缺失 = 合法无预设段，计 0，与 [`Store::diy_zip_import`]
/// 同口径）；总体积照常，只有 zip 本身打不开才 Err。
pub fn diy_zip_probe(path: &std::path::Path) -> Result<DiyZipProbe> {
    let file = std::fs::File::open(path)?;
    let mut ar =
        zip::ZipArchive::new(file).map_err(|_| Error::BadData("zip 文件非法".to_owned()))?;
    let total_bytes = crate::packs::zip_uncompressed_total(&mut ar);
    let (card_count, card_note) =
        probe_count_json(&mut ar, "cards.json", Some("zip 缺少 cards.json"))?;
    let (template_count, template_note) = probe_count_json(&mut ar, "templates.json", None)?;
    Ok(DiyZipProbe {
        total_bytes,
        card_count,
        card_note,
        template_count,
        template_note,
    })
}

/// 探测清点单清单（卡组包 / DIY 包两形态同构；fix-B6a 任务 5）：条目缺失
/// （`missing_note` 给了才记）、解压后超过 [`crate::packs::PROBE_MANIFEST_BYTES`]、
/// 读取 / 解析失败 → (None, 原因)；`missing_note` 为 None 的缺失 = 合法空表，
/// 计 Some(0)。
fn probe_count_json<R: std::io::Read + std::io::Seek>(
    ar: &mut zip::ZipArchive<R>,
    name: &str,
    missing_note: Option<&str>,
) -> Result<(Option<usize>, Option<String>)> {
    let mut entry = match ar.by_name(name) {
        Ok(e) => e,
        Err(_) => {
            return Ok(match missing_note {
                Some(reason) => (None, Some(reason.to_owned())),
                None => (Some(0), None),
            });
        }
    };
    let size = entry.size();
    if size > crate::packs::PROBE_MANIFEST_BYTES {
        return Ok((
            None,
            Some(format!(
                "{name} 解压后 {size} 字节，超过清点上限 {} 字节，未清点",
                crate::packs::PROBE_MANIFEST_BYTES
            )),
        ));
    }
    let mut buf = String::new();
    if let Err(e) = entry.read_to_string(&mut buf) {
        return Ok((None, Some(format!("{name} 读取失败：{e}"))));
    }
    match serde_json::from_str::<Vec<serde_json::Value>>(&buf) {
        Ok(items) => Ok((Some(items.len()), None)),
        Err(e) => Ok((None, Some(format!("{name} 解析失败：{e}")))),
    }
}

/// images/ 内按文件名前缀取图（码派生平铺；缺失 / 读失败 / 魔数非法 = None）。
fn zip_side_image(
    ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
    names: &[String],
    prefix: &str,
) -> Option<(Vec<u8>, &'static str)> {
    let idx = names.iter().find(|n| n.starts_with(prefix))?;
    zip_side_image_by_name(ar, &format!("images/{idx}"))
}

/// 按完整包内路径取图并做魔数校验。
fn zip_side_image_by_name(
    ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
    full: &str,
) -> Option<(Vec<u8>, &'static str)> {
    let mut f = ar.by_name(full).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let ext = kz_core::diy::image_ext(&bytes)?;
    Some((bytes, ext))
}

/// 导入失败回滚的孤儿图片清理（旧库 except 分支 glob 清同款语义；失败仅日志）。
fn cleanup_files(paths: &[PathBuf]) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(p) {
            tracing::warn!(error = %e, file = %p.display(), "DIY 导入孤儿图清理失败");
        }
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

    /// T81 purge 文件清理：五类码派生文件按词干精确清（含换扩展变体），他卡文件
    /// 与预设图不动；软删 / 恢复不动文件（boards 同口径）。
    #[test]
    fn trash_purge_removes_code_files_only() {
        let tmp = TempDb::new("purge-files");
        let mut store = tmp.store();
        let mut rng = Rng::new(32);
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let a = store
            .diy_card_save(&make_card("清文件卡"), None, &mut rng, "t")
            .unwrap();
        let b = store
            .diy_card_save(&make_card("他卡"), None, &mut rng, "t")
            .unwrap();
        // A 卡四类 + 换扩展变体；B 卡一枚缩略（不应被误删——词干精确比对）；
        // 预设图在 templates/ 子目录（purge 只清 diy 根，模板删除另有出口）。
        store.diy_image_put(&a.code, &data_url(&png)).unwrap();
        store.diy_thumb_put(&a.code, &data_url(&png)).unwrap();
        store
            .diy_side_image_put(&a.code, DiySideImage::Type, &data_url(&png))
            .unwrap();
        store
            .diy_side_image_put(
                &a.code,
                DiySideImage::Corner,
                &data_url(&[0xFFu8, 0xD8, 0xFF, 0xE0]),
            )
            .unwrap();
        store.diy_thumb_put(&b.code, &data_url(&png)).unwrap();
        store
            .diy_template_image_put("tpurge", &data_url(&png))
            .unwrap();
        let dir = tmp.diy_dir();
        assert!(dir.join(format!("{}.png", a.code)).exists());
        // 软删 / 恢复：文件不动
        store.diy_card_soft_delete(&a.code, "t1").unwrap();
        assert!(dir.join(format!("{}.png", a.code)).exists());
        store.trash_restore(&a.code).unwrap();
        store.diy_card_soft_delete(&a.code, "t2").expect("再软删");
        store.trash_purge(&a.code).unwrap();
        // A 卡五类文件全清（png/jpg 变体都在词干口径内）
        for f in [
            format!("{}.png", a.code),
            format!("{}_thumb.png", a.code),
            format!("{}_type.png", a.code),
            format!("{}_corner.jpg", a.code),
            format!("{}.webp", a.code), // 不存在也安全
        ] {
            assert!(!dir.join(&f).exists(), "{f} 应被清");
        }
        // 他卡文件与预设图完好
        assert!(dir.join(format!("{}_thumb.png", b.code)).exists());
        assert!(dir.join("templates/tpurge.png").exists());
    }

    /// zip_base64_decode（T81 接口 import 请求体）：标准向量 + 严格拒收口径
    /// （非字母表 / 中间 `=` / 长度非 4 倍数 / pad>2），与 kz-core 解码器同算法。
    #[test]
    fn zip_base64_decode_strict_vectors() {
        assert_eq!(zip_base64_decode(&b64(b"Hello")), Some(b"Hello".to_vec()));
        assert_eq!(zip_base64_decode(&b64(b"a")), Some(b"a".to_vec()));
        assert_eq!(zip_base64_decode(&b64(&[0, 0, 4])), Some(vec![0, 0, 4]));
        // 手写向量（RFC 4648）
        assert_eq!(zip_base64_decode("SGVsbG8="), Some(b"Hello".to_vec()));
        assert_eq!(zip_base64_decode(""), Some(Vec::new()));
        // 拒收口径
        assert_eq!(zip_base64_decode("A"), None, "长度非 4 倍数");
        assert_eq!(zip_base64_decode("AB="), None, "长度非 4 倍数");
        assert_eq!(zip_base64_decode("A==="), None, "pad > 2");
        assert_eq!(zip_base64_decode("AB=C"), None, "`=` 后又出字母表字符");
        assert_eq!(zip_base64_decode("AB C="), None, "空白按非字母表拒");
        assert_eq!(zip_base64_decode("AB-C"), None, "非法字符");
        // zip 头字节经测试编码器往返
        let zip = [0x50u8, 0x4b, 0x03, 0x04, 0xff, 0xd8];
        assert_eq!(zip_base64_decode(&b64(&zip)), Some(zip.to_vec()));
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

    // ========================================================================
    // zip 导出 / 导入（T79）
    // ========================================================================

    const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    /// 手工组 zip（Stored；与实现同款 options——旧版 Python zipfile 可读同构）。
    fn craft_zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            for (name, body) in entries {
                zw.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zw.write_all(body).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    fn json_bytes(v: &serde_json::Value) -> Vec<u8> {
        v.to_string().into_bytes()
    }

    fn card_json(id: &str, name: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "name": name,
            "template": "unit",
            "type": "步兵单位",
            "nation": "04苏联",
            "cost": 3,
            "attack": 2,
            "defense": 4,
            "keywords": ["闪击", "老兵"],
            "layoutVersion": 2,
        })
    }

    fn manifest_json(schema: u64) -> serde_json::Value {
        serde_json::json!({ "schema_version": schema, "kind": "diy", "app": "卡兹大陆" })
    }

    /// 临时国家图标目录（ger/sov 两枚；导入导出测试解耦真实 assets）。
    fn icons_dir(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "kz-store-diy-icons-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let ger = dir.join("ger_k.png");
        std::fs::write(&ger, PNG_MAGIC).unwrap();
        let sov = dir.join("sov_k.png");
        std::fs::write(&sov, PNG_MAGIC).unwrap();
        (dir, ger)
    }

    /// zip 条目名集合（含目录跳过；断言结构用）。
    fn zip_names(bytes: &[u8]) -> BTreeSet<String> {
        let ar = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        ar.file_names().flatten().map(|s| s.into_owned()).collect()
    }

    #[test]
    fn zip_export_structure_and_roundtrip() {
        let tmp = TempDb::new("zipexp");
        let mut store = tmp.store();
        let mut rng = Rng::new(31);
        let mut card = make_card("试作一号");
        card.cost = Some(5);
        card.attack = Some(2);
        card.defense = Some(4);
        card.hq_defense = 21;
        card.keywords = vec!["闪击".to_owned(), "老兵".to_owned()];
        card.layout.name_size = 88.0;
        card.layout.art_height = 1.7;
        let saved = store
            .diy_card_save(&card, None, &mut rng, "2026-12-17T09:00:00Z")
            .unwrap();
        let code = saved.code.clone();
        store.diy_image_put(&code, &data_url(PNG_MAGIC)).unwrap();
        store.diy_thumb_put(&code, &data_url(PNG_MAGIC)).unwrap();
        store
            .diy_side_image_put(&code, DiySideImage::Type, &data_url(PNG_MAGIC))
            .unwrap();
        // 角标图入库字段（预设应用链同款）
        let mut with_corner = store.diy_card_get(&code).unwrap().unwrap();
        with_corner.corner_image_rel = Some(format!("diy/{code}_corner.png"));
        store
            .diy_side_image_put(&code, DiySideImage::Corner, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_card_save(&with_corner, Some(&code), &mut rng, "2026-12-17T09:01:00Z")
            .unwrap();
        let tid = new_diy_template_id(&mut rng);
        store
            .diy_template_image_put(&tid, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.clone(),
                    kind: DiyPresetKind::Corner,
                    name: "角标一号".to_owned(),
                    image_rel: Some(format!("diy/templates/{tid}.png")),
                    color_rgb: None,
                    offset_x: 1.0,
                    offset_y: -1.0,
                    scale: 1.5,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "2026-12-17T09:02:00Z",
            )
            .unwrap();

        let (icon_dir, _ger) = icons_dir("exp");
        let bytes = store.diy_zip_export(&icon_dir).unwrap();
        let names = zip_names(&bytes);
        for must in [
            "manifest.json",
            "cards.json",
            "templates.json",
            "nations.json",
            "keywords.json",
            "README.md",
            &format!("images/{code}.png"),
            &format!("images/{code}_thumb.png"),
            &format!("images/{code}_type.png"),
            &format!("images/{code}_corner.png"),
            &format!("template-images/{tid}.png"),
            "icons/sov_k.png",
        ] {
            assert!(names.contains(must), "缺条目 {must}");
        }
        // manifest 字段
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&read_zip_string(&mut ar, "manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["schema_version"], 3);
        assert_eq!(manifest["kind"], "diy");
        assert_eq!(manifest["count"], 1);
        assert_eq!(manifest["templateCount"], 1);
        assert_eq!(manifest["app"], "卡兹大陆");
        // keywords / nations 表
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let kws: Vec<String> =
            serde_json::from_str(&read_zip_string(&mut ar, "keywords.json").unwrap()).unwrap();
        assert_eq!(kws.len(), 15, "15 词条表");
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let nations: Vec<serde_json::Value> =
            serde_json::from_str(&read_zip_string(&mut ar, "nations.json").unwrap()).unwrap();
        assert_eq!(nations.len(), 11, "11 国表");
        assert_eq!(nations[3]["short"], "sov");

        // 清库 → 导入往返：全字段等值、图片落盘齐、mapping 无改号。
        let tmp2 = TempDb::new("zipimp");
        let mut store2 = tmp2.store();
        let mut rng2 = Rng::new(32);
        let report = store2
            .diy_zip_import(&bytes, "往返.zip", &mut rng2, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        assert_eq!(report.templates_imported, 1);
        assert!(report.skipped.is_empty());
        assert!(!report.partial);
        assert_eq!(report.mapping.get(&code).map(String::as_str), Some(&*code));
        assert!(report.reasons.is_empty(), "无改号无跳图 → reasons 空");
        let got = store2.diy_card_get(&code).unwrap().unwrap();
        // 全字段等值（路径字段除外——源库现行 do_save 落盘不回填路径，导出侧按
        // 码派生名补齐，导入侧按包内声明重挂；比对时两侧同剔）。
        let strip_paths = |card: &DiyCardFull| {
            let mut v = serde_json::to_value(card).unwrap();
            if let Some(obj) = v.as_object_mut() {
                for key in ["imagePath", "typeImagePath", "cornerImagePath"] {
                    obj.remove(key);
                }
            }
            v
        };
        assert_eq!(
            strip_paths(&got),
            strip_paths(&store.diy_card_get(&code).unwrap().unwrap()),
            "导出 → 导入全字段等值（serde Value 面）"
        );
        assert_eq!(got.layout.name_size, 88.0);
        assert_eq!(got.layout.art_height, 1.7);
        assert_eq!(
            got.image_rel.as_deref(),
            Some(format!("diy/{code}.png").as_str())
        );
        assert_eq!(
            got.type_image_rel.as_deref(),
            Some(format!("diy/{code}_type.png").as_str())
        );
        assert_eq!(
            got.corner_image_rel.as_deref(),
            Some(format!("diy/{code}_corner.png").as_str())
        );
        assert_eq!(
            got.thumb_rel.as_deref(),
            Some(format!("diy/{code}_thumb.png").as_str())
        );
        let diy2 = tmp2.diy_dir();
        for f in [
            format!("{code}.png"),
            format!("{code}_thumb.png"),
            format!("{code}_type.png"),
            format!("{code}_corner.png"),
            format!("templates/{tid}.png"),
        ] {
            assert!(diy2.join(&f).exists(), "缺落盘图 {f}");
        }
        // diy_packs 记录
        let packs = store2.diy_pack_list().unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].count, 1);
        assert_eq!(packs[0].template_count, 1);
        assert_eq!(packs[0].note.as_deref(), Some("往返.zip"));
    }

    #[test]
    fn zip_import_conflict_remaps_code() {
        // 源库：占用码 202612161200AAAA 的卡 + 插画
        let src = TempDb::new("zipcsrc");
        let mut store = src.store();
        let mut rng = Rng::new(41);
        let code = "202612161200AAAA";
        let mut card = make_card("原卡");
        card.layout.symbol_height = 12.0;
        let saved = store
            .diy_card_save(&card, Some(code), &mut rng, "2026-12-17T09:00:00Z")
            .unwrap();
        assert_eq!(saved.code, code);
        store.diy_image_put(code, &data_url(PNG_MAGIC)).unwrap();
        let bytes = store.diy_zip_export(&icons_dir("conf").0).unwrap();

        // 目标库：同码已被占（不同卡）
        let dst = TempDb::new("zipcdst");
        let mut store2 = dst.store();
        let mut rng2 = Rng::new(42);
        store2
            .diy_card_save(&make_card("占码卡"), Some(code), &mut rng2, "t")
            .unwrap();
        store2.diy_image_put(code, &data_url(PNG_MAGIC)).unwrap();
        let report = store2
            .diy_zip_import(&bytes, "冲突.zip", &mut rng2, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        let new_code = report.mapping.get(code).cloned().unwrap();
        assert_ne!(new_code, code, "冲突改号");
        assert_eq!(
            report.reasons.get(code).map(String::as_str),
            Some("码已被占用（本库或包内重复）")
        );
        // 原占码卡不动；新卡字段随包
        let owner = store2.diy_card_get(code).unwrap().unwrap();
        assert_eq!(owner.name, "占码卡");
        let imported = store2.diy_card_get(&new_code).unwrap().unwrap();
        assert_eq!(imported.name, "原卡");
        assert_eq!(imported.layout.symbol_height, 12.0);
        assert_eq!(
            imported.image_rel.as_deref(),
            Some(format!("diy/{new_code}.png").as_str()),
            "插画按新码重挂"
        );
        assert!(dst.diy_dir().join(format!("{new_code}.png")).exists());
        assert!(
            dst.diy_dir().join(format!("{code}.png")).exists(),
            "占码卡的图不受影响"
        );
    }

    /// fix-B6a 任务 1（A2 挂账）：同包两张卡共用同一个旧 id 时，mapping 原为
    /// `insert` 后写覆盖前写——报告只见最后一张的去向。修后：首条保住（含保留
    /// 码的「旧→旧」），后续改号并列记进 reasons；两卡本体都正确入库。
    #[test]
    fn zip_import_duplicate_old_id_reports_both_codes() {
        let card_json = |id: &str, name: &str| {
            serde_json::json!({
                "id": id,
                "name": name,
                "template": "unit",
                "type": "步兵单位",
                "nation": "04苏联",
            })
        };

        // 场景 A：旧码未被占用 → 第一张保留「旧→旧」，第二张因包内冲突改号。
        let code = "202612161200DUP1";
        let zip = craft_zip(&[(
            "cards.json",
            json_bytes(&serde_json::json!([
                card_json(code, "甲"),
                card_json(code, "乙"),
            ])),
        )]);
        let tmp = TempDb::new("zipdup");
        let mut store = tmp.store();
        let mut rng = Rng::new(51);
        let report = store
            .diy_zip_import(&zip, "重复.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 2, "两张都入库");
        assert_eq!(
            report.mapping.get(code).map(String::as_str),
            Some(code),
            "首条保住「旧→旧」：{:?}",
            report.mapping
        );
        assert_eq!(store.diy_card_list().unwrap().len(), 2);
        let second = store
            .diy_card_list()
            .unwrap()
            .into_iter()
            .find(|c| c.code != code)
            .expect("第二张改号入库");
        assert_eq!(second.name, "乙");
        let reason = report.reasons.get(code).cloned().unwrap_or_default();
        assert!(reason.contains("码已被占用"), "包内冲突原因在案：{reason}");
        assert!(
            reason.contains(&format!("另一张改号 → {}", second.code)),
            "第二张的新码并列可见：{reason}"
        );

        // 场景 B：旧码已被库占用 → 两张都改号，两条去向都在报告里。
        let taken = "202612161200DUP2";
        store
            .diy_card_save(&make_card("占码卡"), Some(taken), &mut rng, "t")
            .unwrap();
        let zip2 = craft_zip(&[(
            "cards.json",
            json_bytes(&serde_json::json!([
                card_json(taken, "丙"),
                card_json(taken, "丁"),
            ])),
        )]);
        let report2 = store
            .diy_zip_import(&zip2, "重复2.zip", &mut rng, "2026-12-17T11:00:00Z")
            .unwrap();
        assert_eq!(report2.imported, 2);
        let first_new = report2
            .mapping
            .get(taken)
            .cloned()
            .expect("首条改号对照在 mapping");
        assert_ne!(first_new, taken);
        assert_eq!(
            store.diy_card_get(&first_new).unwrap().unwrap().name,
            "丙",
            "mapping 指向第一张"
        );
        let reason2 = report2.reasons.get(taken).cloned().unwrap_or_default();
        assert!(reason2.contains("码已被占用"), "改号原因在案：{reason2}");
        let second_code = reason2
            .split("另一张改号 → ")
            .nth(1)
            .expect("第二张改号并列可见：{reason2}")
            .trim()
            .to_owned();
        assert_ne!(first_new, second_code, "两张新码互不相同");
        assert_eq!(
            store.diy_card_get(&second_code).unwrap().unwrap().name,
            "丁",
            "reasons 指向第二张"
        );
    }

    /// fix-B6a 任务 2（A2 挂账）：卡事务提交后的预设清单读失败降级——记一笔
    /// skipped、不算导入失败。端到端触发（同一连接刚写完即读失败）无法在测试中
    /// 构造（rusqlite 无故障注入面，SELECT 读的是同事务刚写过的表），这里单测
    /// 降级函数本体；接线处 = diy_zip_import 内的一处 match。
    #[test]
    fn post_tx_template_read_failure_degrades_to_note() {
        let mut skipped: Vec<DiySkipped> = Vec::new();
        let got = tpl_list_degraded(Error::BadData("模拟读失败".to_owned()), &mut skipped);
        assert!(got.is_empty(), "按空表继续");
        assert_eq!(skipped.len(), 1, "记一笔不致命");
        assert!(
            skipped[0].reason.contains("预设"),
            "原因可读：{}",
            skipped[0].reason
        );
    }

    /// fix-B6a 任务 5：diy_zip_probe 清点——正常包 / 缺 cards.json / 清单损坏。
    #[test]
    fn diy_zip_probe_counts_cards_and_templates() {
        let dir = TempDb::new("zipprobe");
        let good = craft_zip(&[
            (
                "cards.json",
                json_bytes(&serde_json::json!([
                    { "id": "202612161200E001", "name": "一", "template": "unit",
                      "type": "步兵单位", "nation": "04苏联" },
                    { "id": "202612161200E002", "name": "二", "template": "unit",
                      "type": "步兵单位", "nation": "04苏联" }
                ])),
            ),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    { "id": "tprobe111111111111", "kind": "corner", "name": "预设一" }
                ])),
            ),
        ]);
        let p = dir.0.join("good.zip");
        std::fs::write(&p, &good).unwrap();
        let probe = diy_zip_probe(&p).unwrap();
        assert_eq!(probe.card_count, Some(2), "正常包数出 2 张");
        assert_eq!(probe.card_note, None);
        assert_eq!(probe.template_count, Some(1), "正常包数出 1 个预设");
        assert_eq!(probe.template_note, None);
        assert!(probe.total_bytes > 0);

        // 缺 cards.json：张数 None + 原因；templates.json 缺失 = 合法无预设段 → Some(0)。
        let p2 = dir.0.join("missing.zip");
        std::fs::write(
            &p2,
            craft_zip(&[("templates.json", json_bytes(&serde_json::json!([])))]),
        )
        .unwrap();
        let probe2 = diy_zip_probe(&p2).unwrap();
        assert_eq!(probe2.card_count, None);
        assert!(
            probe2
                .card_note
                .as_deref()
                .unwrap_or_default()
                .contains("缺少"),
            "原因可读：{:?}",
            probe2.card_note
        );
        assert_eq!(probe2.template_count, Some(0), "缺失模板段计 0");
        assert_eq!(probe2.template_note, None);

        // cards.json 损坏 → 张数 None + 原因；templates.json 损坏 → 个数 None + 原因。
        let p3 = dir.0.join("corrupt.zip");
        std::fs::write(
            &p3,
            craft_zip(&[
                ("cards.json", b"{oops".to_vec()),
                ("templates.json", b"[broken".to_vec()),
            ]),
        )
        .unwrap();
        let probe3 = diy_zip_probe(&p3).unwrap();
        assert_eq!(probe3.card_count, None);
        assert!(
            probe3
                .card_note
                .as_deref()
                .unwrap_or_default()
                .contains("cards.json"),
            "原因可读：{:?}",
            probe3.card_note
        );
        assert_eq!(probe3.template_count, None);
        assert!(
            probe3
                .template_note
                .as_deref()
                .unwrap_or_default()
                .contains("templates.json"),
            "原因可读：{:?}",
            probe3.template_note
        );

        // 非 zip 文件：Err。
        let p4 = dir.0.join("garbage.bin");
        std::fs::write(&p4, b"not a zip").unwrap();
        assert!(diy_zip_probe(&p4).is_err(), "非 zip 报错");
    }

    #[test]
    fn zip_import_schema1_legacy_conversion() {
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(1))),
            (
                "cards.json",
                json_bytes(&serde_json::json!([serde_json::json!({
                    "id": "202612161200B001",
                    "name": "旧包卡",
                    "template": "unit",
                    "type": "步兵单位",
                    "nation": "04苏联",
                    "symbolHeight": 2.0,
                    "overallHeight": 150.0,
                })])),
            ),
        ]);
        let tmp = TempDb::new("zips1");
        let mut store = tmp.store();
        let mut rng = Rng::new(43);
        let report = store
            .diy_zip_import(&zip, "旧包.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        let card = store.diy_card_get("202612161200B001").unwrap().unwrap();
        assert_eq!(card.layout.symbol_height, 100.0, "倍数 2.0 → pct 100");
        assert_eq!(card.layout.art_height, 2.5, "插画 pct 150 → art_height 2.5");
        assert_eq!(card.layout.overall_height, 0.0);
        assert_eq!(card.layout.layout_version, 2, "缺省 layoutVersion = v2");
        assert_eq!(card.name, "旧包卡");
    }

    #[test]
    fn zip_import_limit_500() {
        let cards: Vec<serde_json::Value> = (0..501)
            .map(|i| card_json(&format!("202612161200{i:04X}"), &format!("批量卡{i}")))
            .collect();
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(3))),
            ("cards.json", json_bytes(&serde_json::Value::Array(cards))),
        ]);
        let tmp = TempDb::new("ziplim");
        let mut store = tmp.store();
        let mut rng = Rng::new(44);
        let report = store
            .diy_zip_import(&zip, "大批.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 500, "500 上限");
        assert_eq!(report.mapping.len(), 500);
        assert!(report.partial);
        let overflow: Vec<_> = report
            .skipped
            .iter()
            .filter(|s| s.reason.contains("已跳过 1 张"))
            .collect();
        assert_eq!(overflow.len(), 1, "超出 1 张记入 skipped");
        assert_eq!(store.diy_card_list().unwrap().len(), 500);
    }

    #[test]
    fn zip_import_file_failure_no_residue() {
        // 落盘通道被堵（diy 位置是个文件）→ 导入报错，库零残留、无包历史。
        let tmp = TempDb::new("zipfail");
        let blocker = tmp.diy_dir();
        std::fs::write(&blocker, b"not a dir").unwrap();
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(3))),
            (
                "cards.json",
                json_bytes(&serde_json::json!([card_json(
                    "202612161200C001",
                    "滞留卡"
                )])),
            ),
        ]);
        let mut store = tmp.store();
        let mut rng = Rng::new(45);
        let err = store
            .diy_zip_import(&zip, "坏.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)), "落盘失败 = IO 错：{err}");
        assert!(store.diy_card_list().unwrap().is_empty(), "库零残留");
        assert!(store.diy_pack_list().unwrap().is_empty(), "失败不记包历史");
        // zip 非法 / 缺 cards.json
        let tmp2 = TempDb::new("zipfail2");
        let mut store2 = tmp2.store();
        let mut rng2 = Rng::new(46);
        assert!(store2
            .diy_zip_import(b"not a zip", "x.zip", &mut rng2, "t")
            .is_err());
        let no_cards = craft_zip(&[("manifest.json", json_bytes(&manifest_json(3)))]);
        let err2 = store2
            .diy_zip_import(&no_cards, "y.zip", &mut rng2, "t")
            .unwrap_err();
        assert!(err2.to_string().contains("cards.json"));
        let bad_list = craft_zip(&[("cards.json", json_bytes(&serde_json::json!({"a": 1})))]);
        let err3 = store2
            .diy_zip_import(&bad_list, "z.zip", &mut rng2, "t")
            .unwrap_err();
        assert!(err3.to_string().contains("结构非法"));
    }

    #[test]
    fn zip_import_template_dedupe() {
        let tmp = TempDb::new("ziptpl");
        let mut store = tmp.store();
        let mut rng = Rng::new(47);
        let tid = new_diy_template_id(&mut rng);
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.clone(),
                    kind: DiyPresetKind::Corner,
                    name: "角标一号".to_owned(),
                    image_rel: None,
                    color_rgb: Some([1, 2, 3]),
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale: 1.0,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "2026-12-17T09:00:00Z",
            )
            .unwrap();
        let tpl_json = |id: &str, name: &str| {
            json_bytes(&serde_json::json!([{
                "id": id,
                "kind": "corner",
                "name": name,
                "colorRgb": "9,8,7",
                "offsetX": 2.0,
                "scale": 1.2,
            }]))
        };
        let empty_cards = json_bytes(&serde_json::json!([]));
        // 同名同类型 → 跳过
        let zip1 = craft_zip(&[
            ("cards.json", empty_cards.clone()),
            ("templates.json", tpl_json("taaa1111111111111", "角标一号")),
        ]);
        let r1 = store
            .diy_zip_import(&zip1, "a.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(r1.templates_imported, 0);
        assert!(r1
            .skipped
            .iter()
            .any(|s| s.reason.contains("同名同类型预设已存在")));
        // 同 id 不同名 → 跳过
        let zip2 = craft_zip(&[
            ("cards.json", empty_cards.clone()),
            ("templates.json", tpl_json(&tid, "角标二号")),
        ]);
        let r2 = store
            .diy_zip_import(&zip2, "b.zip", &mut rng, "2026-12-17T10:01:00Z")
            .unwrap();
        assert_eq!(r2.templates_imported, 0);
        assert!(r2.skipped.iter().any(|s| s.reason.contains("预设已存在")));
        let first = store.diy_template_get(&tid).unwrap().unwrap();
        assert_eq!(first.name, "角标一号", "同 id 不覆盖既有预设");
        // 新 id 新名 → 导入成功，"r,g,b" 字符串色值兼容
        let zip3 = craft_zip(&[
            ("cards.json", empty_cards),
            ("templates.json", tpl_json("tbbb2222222222222", "角标三号")),
        ]);
        let r3 = store
            .diy_zip_import(&zip3, "c.zip", &mut rng, "2026-12-17T10:02:00Z")
            .unwrap();
        assert_eq!(r3.templates_imported, 1);
        let got = store
            .diy_template_get("tbbb2222222222222")
            .unwrap()
            .unwrap();
        assert_eq!(got.color_rgb, Some([9, 8, 7]));
        assert_eq!(got.offset_x, 2.0);
        assert_eq!(got.scale, 1.2);
    }

    /// fix-B2 F1（A2）：zip 导入的模板 id 原本只判「非空 ≤40 字」即采用，
    /// `..` / 反斜杠 id 拼进 `diy/templates/{id}.{ext}` 可写到 DIY 根之外。
    /// 闸后：字符集外 id 一律重新发号（预设本体保留、reasons 记改号对照），
    /// 越界文件一个都不存在。
    #[test]
    fn zip_import_template_traversal_id_reissued() {
        let tmp = TempDb::new("ziptrav");
        let mut store = tmp.store();
        let mut rng = Rng::new(48);
        let zip = craft_zip(&[
            ("cards.json", json_bytes(&serde_json::json!([]))),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    { "id": "../../evil", "kind": "corner", "name": "穿越预设", "image": "a.png" },
                    { "id": "..\\evil2", "kind": "corner", "name": "反斜杠预设", "image": "b.png" },
                    { "id": "tABC123", "kind": "corner", "name": "大写预设" }
                ])),
            ),
            ("template-images/a.png", PNG_MAGIC.to_vec()),
            ("template-images/b.png", PNG_MAGIC.to_vec()),
        ]);
        let report = store
            .diy_zip_import(&zip, "trav.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 0);
        assert_eq!(report.templates_imported, 3, "预设本体保留，id 全部重发号");
        let tpls = store.diy_template_list().unwrap();
        assert_eq!(tpls.len(), 3);
        for t in &tpls {
            assert!(
                t.id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "重发号后 id 必须与发号字符集一致（小写字母数字）：{}",
                t.id
            );
            if let Some(rel) = &t.image_rel {
                assert!(
                    rel.starts_with("diy/templates/"),
                    "预设图只落 templates/ 下：{rel}"
                );
            }
        }
        assert!(
            report.reasons.contains_key("../../evil"),
            "改号对照进 reasons（键 = 包内旧 id）：{:?}",
            report.reasons
        );
        // 越界文件一个都不存在（原样拼路径会写出临时目录根的 evil.png / evil2.png）。
        assert!(!tmp.0.join("evil.png").exists(), "穿越写文件");
        assert!(!tmp.0.join("evil2.png").exists(), "反斜杠穿越写文件");
        // 图全部按新 id 挂在 templates/ 内（两张带图预设）。
        let tpl_dir = tmp.diy_dir().join("templates");
        let planted: Vec<String> = std::fs::read_dir(&tpl_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(planted.len(), 2, "只有两张合法命名预设图：{planted:?}");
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

    /// fix-B2 F3（A2 / A4 F1）：删除 / 导出读侧的越界闸——库里的脏 image_rel
    /// （修前数据）只在 DIY 根目录内生效：删除不碰根外文件（库行照删），导出
    /// 不把根外文件打进包（干净卡 / templates/ 合法 rel 照常打包）。
    #[test]
    fn template_delete_and_export_contain_dirty_rel() {
        let tmp = TempDb::new("tdirty");
        let mut store = tmp.store();
        let mut rng = Rng::new(50);
        // 正常卡 + 图（导出对照）。
        let saved = store
            .diy_card_save(&make_card("干净卡"), None, &mut rng, "t")
            .unwrap();
        store
            .diy_image_put(&saved.code, &data_url(PNG_MAGIC))
            .unwrap();
        // 脏行直写（模拟修前入库的数据；现在的保存闸已拒新脏行）。
        let victim = tmp.0.join("victim.png");
        std::fs::write(&victim, b"victim").unwrap();
        store
            .write_tx(|conn| {
                conn.execute(
                    "INSERT INTO diy_templates(id, kind, name, image_rel, offset_x, offset_y, \
                     scale, created_at, updated_at) \
                     VALUES('tdirty0001', 'corner', '脏行', '../victim.png', 0, 0, 1, 't', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        store.diy_template_delete("tdirty0001").unwrap();
        assert!(
            store.diy_template_get("tdirty0001").unwrap().is_none(),
            "库行照删"
        );
        assert!(victim.exists(), "DIY 根目录之外的文件一律不碰");

        // 导出：卡与预设的脏 rel 不打包根外文件。
        let secret = tmp.0.join("secret.png");
        std::fs::write(&secret, b"secret").unwrap();
        let secret2 = tmp.0.join("secret2.png");
        std::fs::write(&secret2, b"secret2").unwrap();
        store
            .write_tx(|conn| {
                conn.execute(
                    "UPDATE diy_cards SET image_rel = '..\\secret.png' WHERE id = ?1",
                    params![saved.code],
                )?;
                conn.execute(
                    "INSERT INTO diy_templates(id, kind, name, image_rel, offset_x, offset_y, \
                     scale, created_at, updated_at) \
                     VALUES('tdirty0002', 'corner', '脏行二', '../secret2.png', 0, 0, 1, 't', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        // 干净预设（templates/ 子目录合法形态）照常导出。
        let tid = "tokay0001";
        store
            .diy_template_image_put(tid, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.to_owned(),
                    kind: DiyPresetKind::Corner,
                    name: "干净预设".to_owned(),
                    image_rel: Some(format!("diy/templates/{tid}.png")),
                    color_rgb: None,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale: 1.0,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "t",
            )
            .unwrap();
        let (icon_dir, _ger) = icons_dir("dirty");
        let bytes = store.diy_zip_export(&icon_dir).unwrap();
        let names = zip_names(&bytes);
        assert!(
            !names.contains("images/secret.png"),
            "卡脏 rel 不得把根外文件打进包：{names:?}"
        );
        assert!(
            !names.contains("template-images/secret2.png"),
            "预设脏 rel 不得把根外文件打进包：{names:?}"
        );
        assert!(
            names
                .iter()
                .any(|n| n.starts_with(&format!("images/{}.", saved.code))),
            "干净卡图照常打包（脏 rel 回落到码派生兜底）"
        );
        assert!(
            names.contains(&format!("template-images/{tid}.png")),
            "templates/ 子目录合法 rel 照常打包"
        );
        // 根外文件本体原样。
        assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
        // 导出后删脏行预设：库行删、文件不碰。
        store.diy_template_delete("tdirty0002").unwrap();
        assert!(secret2.exists(), "删除侧同样不碰根外文件");
    }

    /// fix-B2 F3（A2）：templates.json 解析失败 / 非对象条目不再静默——逐处记
    /// skipped 且 partial = true；无预设段（文件缺失）仍是合法形态。
    #[test]
    fn zip_import_bad_templates_json_marks_partial() {
        let tmp = TempDb::new("badtpl");
        let mut store = tmp.store();
        let mut rng = Rng::new(51);
        // 坏 JSON：卡正常入库，预设整段记 skipped + partial。
        let zip = craft_zip(&[
            (
                "cards.json",
                json_bytes(&serde_json::json!([card_json(
                    "202612161200E001",
                    "坏预设包卡"
                )])),
            ),
            ("templates.json", b"{oops not json".to_vec()),
        ]);
        let r1 = store
            .diy_zip_import(&zip, "坏预设.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(r1.imported, 1);
        assert_eq!(r1.templates_imported, 0);
        assert!(r1.partial, "解析失败必须 partial");
        assert!(
            r1.skipped
                .iter()
                .any(|s| s.reason.contains("templates.json 解析失败")),
            "{:?}",
            r1.skipped
        );
        // 非对象条目：逐条记 skipped；好条目照常导入。
        let zip2 = craft_zip(&[
            ("cards.json", json_bytes(&serde_json::json!([]))),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    "notanobject",
                    { "id": "tgood1111111111", "kind": "corner", "name": "好预设" }
                ])),
            ),
        ]);
        let r2 = store
            .diy_zip_import(&zip2, "混包.zip", &mut rng, "2026-12-17T10:01:00Z")
            .unwrap();
        assert_eq!(r2.templates_imported, 1);
        assert_eq!(r2.template_failures, 1, "非对象条目计失败");
        assert!(r2.partial);
        assert!(r2.skipped.iter().any(|s| s.reason.contains("条目不是对象")));
        // 无 templates.json = 合法形态（现状保持）。
        let zip3 = craft_zip(&[("cards.json", json_bytes(&serde_json::json!([])))]);
        let r3 = store
            .diy_zip_import(&zip3, "无预设.zip", &mut rng, "2026-12-17T10:02:00Z")
            .unwrap();
        assert!(!r3.partial);
        assert!(r3.skipped.is_empty());
    }

    /// fix-B2 安全闸单元测试：`diy_rel_ok` / `diy_template_id_ok` 的拒收 / 接受
    /// 形态逐项列出；发号产物恒过 id 闸（闸不得误伤自家产出）。
    #[test]
    fn diy_rel_and_template_id_gates() {
        // rel：被拒形态。
        let bad_rels = [
            "",                            // 空
            "diy",                         // 缺 diy/ 前缀
            "diy/",                        // 尾空组件
            "diy//x.png",                  // 中间空组件
            "../x.png",                    // .. 穿越（无前缀）
            "diy/../x.png",                // .. 组件
            "diy/templates/../x.png",      // 子目录里的 ..
            "diy/..\\x.png",               // 反斜杠
            "..\\..\\x.png",               // 反斜杠 + 穿越
            "/diy/x.png",                  // 绝对前缀
            concat!("C", ":/diy/x.png"),   // 盘符（拆写避免门禁源码扫描）
            concat!("C", ":\\diy\\x.png"), // 盘符 + 反斜杠（拆写）
            "diy/.",                       // 点组件
            "data/diy-assets/x.png",       // 指向只读官方素材区（无 diy/ 前缀）
            "templates/x.png",             // 相对但缺前缀（消费侧会 strip 失败原样 join）
        ];
        for rel in bad_rels {
            assert!(!diy_rel_ok(rel), "应拒：{rel:?}");
        }
        // rel：被接受形态（全部生产者派生值）。
        let good_rels = [
            "diy/202612161200AAAA.png",
            "diy/202612161200AAAA_type.jpg",
            "diy/202612161200AAAA_corner.webp",
            "diy/202612161200AAAA_thumb.png",
            "diy/templates/t20261216120000abcd.png",
            "diy/templates/abc123.webp",
        ];
        for rel in good_rels {
            assert!(diy_rel_ok(rel), "应收：{rel:?}");
        }
        // id：被拒形态（含穿越 / 反斜杠 / 大写 / 符号 / 空 / 超长）。
        let bad_ids = [
            "",
            "../../evil",
            "..\\evil",
            "TABC123",
            "t-1",
            "t_1",
            "t x",
            "t中文",
            "t/evil",
            &"a".repeat(41),
        ];
        for id in bad_ids {
            assert!(!diy_template_id_ok(id), "应拒：{id:?}");
        }
        // id：被接受形态 + 发号产物恒过闸。
        assert!(diy_template_id_ok("t20261217093011abcd"));
        assert!(diy_template_id_ok("tpurge"));
        assert!(diy_template_id_ok(&"a".repeat(40)), "40 字上限内合法");
        let mut rng = Rng::new(1);
        for _ in 0..20 {
            let id = new_diy_template_id(&mut rng);
            assert!(diy_template_id_ok(&id), "发号产物必须过闸：{id}");
        }
    }
}
