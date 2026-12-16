//! DIY 卡模型 + 统一「卡片视图」+ 发号 + 图片纯函数（T18 步骤 1 / T73 完整模型）。
//!
//! T18 只有只读视图 [`DiyCard`]（卡牌库索引消费，T18 已接、不改）与 [`CardEntry`]；
//! T73 在同文件补齐**完整模型** [`DiyCardFull`]（旧库 diy_cards 全字段口径：
//! 数值 / 版式 / 闪卡 / 总部 / 触发效果目标 / 自定义图）、发号纯函数 [`next_code`]、
//! 图片解码纯函数 [`decode_image`]、旧版快照换算 [`convert_legacy_snapshot`]。
//!
//! 平台无关纪律同 crate 级（决策 #27）：零 std::fs、零时钟、零随机源——时钟由
//! 调用方以 12 位 `%Y%m%d%H%M` 前缀注入，随机源以 [`Rng`] / 闭包注入。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::model::{Card, Category, Nation, Rarity};
use crate::random::Rng;

/// DIY 卡只读模型（卡牌库索引行，T18 口径照旧库 cards.py `_load_diy`）：
/// 名称、国家、费用、行动费、攻防、稀有度、类型、系列、正文、关键词、16 位码、
/// 缩略图路径、版式字段。完整模型 [`DiyCardFull`] → [`From`] 转换供给本视图。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiyCard {
    /// 16 位导入码（日期时间 + 4 位随机，[`next_code`] 发号，全库唯一；本模型里兼稳定键）。
    pub code: String,
    pub name: String,
    pub nation: Nation,
    /// 衍生物类同官方：null 允许。
    pub cost: Option<u8>,
    pub action_cost: Option<u8>,
    pub attack: Option<u8>,
    pub defense: Option<u8>,
    pub rarity: Rarity,
    /// 单位 / 指令 / 反制……（官方口径字符串，不另建枚举）。
    #[serde(rename = "type")]
    pub card_type: String,
    pub series: String,
    /// 正文平文本（搜索目标）。
    pub text: String,
    pub keywords: Vec<String>,
    /// 缩略图相对路径（DIY 库目录内；M9 落位）。
    pub thumb_rel: String,
    /// 版式字段原样收存（本层不解释，M9 编辑器解释；`Value` 兼容任意版式演进）。
    pub layout: serde_json::Value,
}

/// 统一「卡片视图」：官方卡或 DIY 卡（零拷贝借引用，T18 步骤 1）。
/// 卡牌库 / 全局搜索 / 首页检索的条目域逻辑都走它，不各写一套。
#[derive(Debug, Clone, Copy)]
pub enum CardEntry<'a> {
    Official(&'a Card),
    Diy(&'a DiyCard),
}

impl<'a> CardEntry<'a> {
    /// 稳定键（官方 = 卡 id，永不改；DIY = 16 位码）。
    pub fn id(&self) -> &str {
        match self {
            Self::Official(c) => &c.id,
            Self::Diy(d) => &d.code,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Official(c) => &c.name,
            Self::Diy(d) => &d.name,
        }
    }

    pub fn nation(&self) -> Nation {
        match self {
            Self::Official(c) => c.nation,
            Self::Diy(d) => d.nation,
        }
    }

    pub fn cost(&self) -> Option<u8> {
        match self {
            Self::Official(c) => c.cost,
            Self::Diy(d) => d.cost,
        }
    }

    pub fn attack(&self) -> Option<u8> {
        match self {
            Self::Official(c) => c.attack,
            Self::Diy(d) => d.attack,
        }
    }

    pub fn defense(&self) -> Option<u8> {
        match self {
            Self::Official(c) => c.defense,
            Self::Diy(d) => d.defense,
        }
    }

    pub fn rarity(&self) -> Rarity {
        match self {
            Self::Official(c) => c.rarity,
            Self::Diy(d) => d.rarity,
        }
    }

    pub fn series(&self) -> &str {
        match self {
            Self::Official(c) => &c.series,
            Self::Diy(d) => &d.series,
        }
    }

    pub fn card_type(&self) -> &str {
        match self {
            Self::Official(c) => &c.card_type,
            Self::Diy(d) => &d.card_type,
        }
    }

    /// 卡图（媒体键, 相对路径）：官方 = (id, image_rel)；DIY = (码, thumb_rel，M9 落位)。
    pub fn image(&self) -> (&str, &str) {
        match self {
            Self::Official(c) => (&c.id, &c.image_rel),
            Self::Diy(d) => (&d.code, &d.thumb_rel),
        }
    }

    /// 池标记（紧凑列表名称下方的灰字）：官方老兵 / 衍生物带「（老兵）/（衍生物）」，
    /// 官方本体与 DIY 卡无标记。
    pub fn pool_marker(&self) -> Option<&'static str> {
        match self {
            Self::Official(c) => match c.category {
                Category::Veteran => Some("（老兵）"),
                Category::Derivative => Some("（衍生物）"),
                Category::Official => None,
            },
            Self::Diy(_) => None,
        }
    }

    /// 现役状态键（官方 = pool 原样「活跃 / 预备 / 衍生」；DIY 无 → 空串不命中）。
    pub fn status_key(&self) -> &str {
        match self {
            Self::Official(c) => &c.pool,
            Self::Diy(_) => "",
        }
    }

    /// 卡池键（三池口径；DIY 不属任何池 → 空串不命中）。
    pub fn pool_key(&self) -> &'static str {
        match self {
            Self::Official(c) => match c.category {
                Category::Official => "可构筑",
                Category::Veteran => "老兵",
                Category::Derivative => "衍生物",
            },
            Self::Diy(_) => "",
        }
    }
}

// ============================================================================
// T73 完整模型
// ============================================================================

/// DIY 稀有度（旧库 `VALID_RARITIES` 自有口径，与官方四档不同词汇；serde 值 =
/// 旧库原样中文）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiyRarity {
    #[serde(rename = "普通")]
    Normal,
    #[serde(rename = "限定")]
    Limited,
    #[serde(rename = "特殊")]
    Special,
    #[serde(rename = "精英")]
    Elite,
}

impl DiyRarity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Normal => "普通",
            Self::Limited => "限定",
            Self::Special => "特殊",
            Self::Elite => "精英",
        }
    }

    /// T18 视图（官方四档枚举）的档位近似映射：普通→铁卡、限定→铜卡、特殊→银卡、
    /// 精英→金卡。旧版卡牌库把 DIY 稀有度字符串原样透传，Rust 侧 [`DiyCard`] 固定
    /// 官方四档，先按档位近似——**T80 接真数据时复审**（留审项，非最终拍板）。
    pub fn to_official(self) -> Rarity {
        match self {
            Self::Normal => Rarity::Iron,
            Self::Limited => Rarity::Bronze,
            Self::Special => Rarity::Silver,
            Self::Elite => Rarity::Gold,
        }
    }
}

/// 卡模板类型（旧库 `VALID_TEMPLATES`：单位 / 指令 / 总部 / 闪卡；serde 值 =
/// 旧库原样小写英文）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiyTemplateKind {
    #[default]
    #[serde(rename = "unit")]
    Unit,
    #[serde(rename = "order")]
    Order,
    #[serde(rename = "location")]
    Location,
    #[serde(rename = "flash")]
    Flash,
}

impl DiyTemplateKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Order => "order",
            Self::Location => "location",
            Self::Flash => "flash",
        }
    }
}

/// 闪卡颜色（旧库 diy.js `FLASH_COLORS` 六色）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashColor {
    #[default]
    #[serde(rename = "金色")]
    Gold,
    #[serde(rename = "红色")]
    Red,
    #[serde(rename = "绿色")]
    Green,
    #[serde(rename = "蓝色")]
    Blue,
    #[serde(rename = "黑色")]
    Black,
    #[serde(rename = "青色")]
    Cyan,
}

impl FlashColor {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Gold => "金色",
            Self::Red => "红色",
            Self::Green => "绿色",
            Self::Blue => "蓝色",
            Self::Black => "黑色",
            Self::Cyan => "青色",
        }
    }
}

/// 闪卡兵种分支（旧库 `FLASH_BRANCHES`：陆军 / 空军 / 指令）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashBranch {
    #[default]
    #[serde(rename = "陆军")]
    Land,
    #[serde(rename = "空军")]
    Air,
    #[serde(rename = "指令")]
    Command,
}

impl FlashBranch {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Land => "陆军",
            Self::Air => "空军",
            Self::Command => "指令",
        }
    }
}

/// 闪卡字色（旧库 flash_text：white / black 两值，serde 值 = 旧库原样英文）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashText {
    #[default]
    #[serde(rename = "white")]
    White,
    #[serde(rename = "black")]
    Black,
}

impl FlashText {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Black => "black",
        }
    }
}

/// DIY 自定义标记图位置（种类图 / 角标图）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiySideImage {
    Type,
    Corner,
}

impl DiySideImage {
    /// 文件名后缀与旧库 `_save_side_image` 一致（`{code}_type.{ext}` / `{code}_corner.{ext}`）。
    pub fn suffix(&self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Corner => "corner",
        }
    }
}

/// bar_rgb 的 serde 适配：新快照存 `[r,g,b]` 数组；旧库快照 / API 是 `"r,g,b"`
/// 字符串（或空串）——反序列化两种都收，序列化一律数组。
mod rgb_serde {
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u8; 3], s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(v, s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 3], D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = [u8; 3];
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("[r,g,b] 数组或 \"r,g,b\" 字符串")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<Self::Value, A::Error> {
                let mut out = [0u8; 3];
                for (i, slot) in out.iter_mut().enumerate() {
                    let v: u64 = a
                        .next_element()?
                        .ok_or_else(|| serde::de::Error::invalid_length(i, &"3 个通道"))?;
                    *slot = v.min(255) as u8;
                }
                Ok(out)
            }
            fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Self::Value, E> {
                super::parse_rgb(s).ok_or_else(|| serde::de::Error::custom("bar_rgb 需为 r,g,b"))
            }
        }
        d.deserialize_any(V)
    }
}

/// 解析 `"r,g,b"` 字符串 → `[u8;3]`（空串 / 残缺 = None；越界通道钳到 0–255）。
/// 旧库 `_rgb` 同口径；diy_templates.color_rgb 列读侧复用。
pub fn parse_rgb(s: &str) -> Option<[u8; 3]> {
    if s.trim().is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut out = [0u8; 3];
    for (slot, p) in out.iter_mut().zip(parts) {
        let v: f64 = p.trim().parse().ok()?;
        *slot = v.round().clamp(0.0, 255.0) as u8;
    }
    Some(out)
}

fn default_bar_rgb() -> [u8; 3] {
    [0, 0, 0]
}

/// 版式字段全集（旧库 diy.js 初始 state ~50 字段；serde camelCase 兼容旧版前端
/// state 与旧库 API payload）。数值语义 v2（layout_version = 2）：symbol_height
/// 为 pct（-100..100），overall_height 为旧版遗留位（v2 恒 0），art_height 为
/// 插画纵向倍率（0.2..3）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiyLayout {
    pub show_number: bool,
    /// 卡号显示高度，pct（v2 语义；v0/v1 快照里是倍数，读侧按
    /// [`convert_legacy_snapshot`] 换算）。
    pub symbol_height: f64,
    /// v2 恒 0（旧版语义 = 插画纵向 pct，快照换算时并入 art_height）。
    pub overall_height: f64,
    pub art_scale: f64,
    pub art_height: f64,
    pub offset_x: f64,
    pub offset_y: f64,
    pub name_size: f64,
    /// 卡名深色（旧库 name_color：light / dark 二值，bool 承载，true = dark）。
    pub name_color_deep: bool,
    /// 卡名 D-DAY 变体（旧版字体许可受限，素材侧随 T72 决策 #46 处理）。
    pub name_dday: bool,
    pub name_latin_offset: f64,
    pub text_size: f64,
    pub text_custom: bool,
    pub text_offset: f64,
    pub text_latin_offset: f64,
    pub keyword_height: f64,
    pub cost_offset: f64,
    pub action_offset: f64,
    pub stat_offset: f64,
    pub show_country: bool,
    pub country_scale: f64,
    pub country_offset_x: f64,
    pub country_offset_y: f64,
    pub show_category: bool,
    pub category_scale: f64,
    pub category_offset_x: f64,
    pub category_offset_y: f64,
    pub set_icon_scale: f64,
    pub set_icon_offset_x: f64,
    pub set_icon_offset_y: f64,
    pub bar_show: bool,
    #[serde(with = "rgb_serde", default = "default_bar_rgb")]
    pub bar_rgb: [u8; 3],
    pub show_footer: bool,
    pub footer_text: String,
    pub footer_size: f64,
    pub footer_offset_x: f64,
    pub footer_offset_y: f64,
    /// 版式版本：新卡恒 2（v0/v1 = 旧倍数语义，快照读侧换算）。
    pub layout_version: i32,
}

impl Default for DiyLayout {
    /// 旧库 diy.js 初始 state 块逐字段对齐（2026-12-16 读档确认）。
    fn default() -> Self {
        Self {
            show_number: true,
            symbol_height: 0.0,
            overall_height: 0.0,
            art_scale: 1.0,
            art_height: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            name_size: 90.0,
            name_color_deep: false,
            name_dday: false,
            name_latin_offset: 0.0,
            text_size: 65.0,
            text_custom: false,
            text_offset: 0.0,
            text_latin_offset: 4.0,
            keyword_height: 0.0,
            cost_offset: 0.0,
            action_offset: 0.0,
            stat_offset: 0.0,
            show_country: true,
            country_scale: 1.0,
            country_offset_x: 0.0,
            country_offset_y: 0.0,
            show_category: true,
            category_scale: 1.0,
            category_offset_x: 0.0,
            category_offset_y: 0.0,
            set_icon_scale: 1.0,
            set_icon_offset_x: 0.0,
            set_icon_offset_y: 0.0,
            bar_show: false,
            bar_rgb: [0, 0, 0],
            show_footer: false,
            footer_text: String::new(),
            footer_size: 60.0,
            footer_offset_x: 0.0,
            footer_offset_y: 0.0,
            layout_version: 2,
        }
    }
}

impl DiyLayout {
    /// 保存侧静默钳位（旧库 save_card 的 `_as_num` 区间逐字段同口径；超界收界，
    /// 不报错——报错口径只留给 [`validate_card`]）。注意 footer_size 区间是
    /// [8, 40] 而初值 60——旧库同款怪癖，钳后落 40，保行为一致。
    pub fn normalized(mut self) -> Self {
        let c = |v: f64, lo: f64, hi: f64| v.clamp(lo, hi);
        self.offset_x = c(self.offset_x, -300.0, 300.0);
        self.offset_y = c(self.offset_y, -500.0, 300.0);
        self.symbol_height = c(self.symbol_height, -100.0, 100.0);
        self.overall_height = c(self.overall_height, -100.0, 100.0);
        self.art_scale = c(self.art_scale, 0.2, 3.0);
        self.art_height = c(self.art_height, 0.2, 3.0);
        self.name_size = c(self.name_size, 20.0, 200.0);
        self.name_latin_offset = c(self.name_latin_offset, -20.0, 40.0);
        self.text_size = c(self.text_size, 20.0, 120.0);
        self.text_offset = c(self.text_offset, -200.0, 200.0);
        self.text_latin_offset = c(self.text_latin_offset, -20.0, 40.0);
        self.keyword_height = c(self.keyword_height, -50.0, 50.0);
        self.cost_offset = c(self.cost_offset, -200.0, 200.0);
        self.action_offset = c(self.action_offset, -200.0, 200.0);
        self.stat_offset = c(self.stat_offset, -200.0, 200.0);
        self.country_scale = c(self.country_scale, 0.0, 3.0);
        self.country_offset_x = c(self.country_offset_x, -500.0, 500.0);
        self.country_offset_y = c(self.country_offset_y, -500.0, 500.0);
        self.category_scale = c(self.category_scale, 0.0, 3.0);
        self.category_offset_x = c(self.category_offset_x, -500.0, 500.0);
        self.category_offset_y = c(self.category_offset_y, -500.0, 500.0);
        self.set_icon_scale = c(self.set_icon_scale, 0.0, 3.0);
        self.set_icon_offset_x = c(self.set_icon_offset_x, -500.0, 500.0);
        self.set_icon_offset_y = c(self.set_icon_offset_y, -500.0, 500.0);
        self.footer_size = c(self.footer_size, 8.0, 40.0);
        self.footer_offset_x = c(self.footer_offset_x, -500.0, 500.0);
        self.footer_offset_y = c(self.footer_offset_y, -500.0, 500.0);
        self
    }
}

/// DIY 卡完整模型（kz-store diy_cards 行口径；旧库 diy_cards 全字段 + T18 扩展）。
/// serde camelCase 兼容旧库前端 payload 与 diy_versions 快照（`#[serde(flatten)]`
/// 平铺版式字段）。`version` / `created_at` / `updated_at` / 缩略图由 store 层
/// 管理，不在序列化面里。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiyCardFull {
    /// 16 位码；POST 时空串 = 由 store 发号 / 收编客户端码。
    pub code: String,
    pub name: String,
    pub template: DiyTemplateKind,
    /// 官方口径字符串（旧库 `VALID_TYPES`，[`VALID_CARD_TYPES`] 校验），不另建枚举。
    #[serde(rename = "type")]
    pub card_type: String,
    pub nation: Nation,
    pub cost: Option<u8>,
    pub action_cost: Option<u8>,
    pub attack: Option<u8>,
    pub defense: Option<u8>,
    /// 总部血量（0–999）。
    pub hq_defense: u16,
    pub rarity: DiyRarity,
    pub series: String,
    /// 套装角标名（[`SET_ICONS`] 基准 12 套）。
    pub set_icon: String,
    /// 总部英文名。
    pub english_name: String,
    pub text: String,
    pub keywords: Vec<String>,
    /// 触发 / 效果 / 目标（旧版逗号分隔输入保存时切数组，[`split_list_field`]）。
    pub triggers: Vec<String>,
    pub effects: Vec<String>,
    pub targets: Vec<String>,
    pub playable: bool,
    pub flash_color: FlashColor,
    pub flash_branch: FlashBranch,
    pub flash_text: FlashText,
    /// 插画相对路径（`diy/{code}.{ext}`）。
    #[serde(rename = "imagePath")]
    pub image_rel: Option<String>,
    /// 种类图相对路径（`diy/{code}_type.{ext}`）。
    #[serde(rename = "typeImagePath")]
    pub type_image_rel: Option<String>,
    /// 角标图相对路径（`diy/{code}_corner.{ext}`）。
    #[serde(rename = "cornerImagePath")]
    pub corner_image_rel: Option<String>,
    /// 成品缩略相对路径（`diy/{code}_thumb.png`；派生值——store 读侧按文件存在性
    /// 填充，不落列）。
    #[serde(skip)]
    pub thumb_rel: Option<String>,
    #[serde(flatten)]
    pub layout: DiyLayout,
    #[serde(skip)]
    pub created_at: String,
    #[serde(skip)]
    pub updated_at: String,
}

/// 默认值拍板（需求方 2026-12-16 授权，T73 任务书）：rarity 默认「普通」（旧库
/// 前端初值是「特殊」，拍板改「普通」）；series / set_icon 默认「基础」；setIcon
/// 基准 12 套（11 套 + 「国土阵线」超集，[`SET_ICONS`]）；其余照旧库前端初始
/// state（diy.js state 块）与旧库 save_card 默认列。
impl Default for DiyCardFull {
    fn default() -> Self {
        Self {
            code: String::new(),
            name: String::new(),
            template: DiyTemplateKind::Unit,
            card_type: "步兵单位".to_owned(),
            nation: Nation::SovietUnion,
            cost: Some(1),
            action_cost: Some(0),
            attack: Some(1),
            defense: Some(1),
            hq_defense: 20,
            rarity: DiyRarity::Normal,
            series: "基础".to_owned(),
            set_icon: "基础".to_owned(),
            english_name: String::new(),
            text: String::new(),
            keywords: Vec::new(),
            triggers: Vec::new(),
            effects: Vec::new(),
            targets: Vec::new(),
            playable: true,
            flash_color: FlashColor::Gold,
            flash_branch: FlashBranch::Land,
            flash_text: FlashText::White,
            image_rel: None,
            type_image_rel: None,
            corner_image_rel: None,
            thumb_rel: None,
            layout: DiyLayout::default(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
}

impl DiyCardFull {
    /// 保存侧静默规整（旧库 save_card 同口径）：字符串截断、关键词 12 条 × 20 字、
    /// 触发/效果/目标切数组、数值区间钳位。硬校验（卡名 / 兵种）在 [`validate_card`]。
    pub fn normalized(mut self) -> Self {
        let trunc = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        self.name = trunc(self.name.trim(), 60);
        self.english_name = trunc(&self.english_name, 60);
        self.set_icon = trunc(&self.set_icon, 20);
        self.text = trunc(&self.text, 2000);
        self.layout.footer_text = trunc(&self.layout.footer_text, 60);
        self.keywords = self
            .keywords
            .iter()
            .map(|k| trunc(k, 20))
            .take(12)
            .collect();
        self.triggers = split_list_field(&self.triggers);
        self.effects = split_list_field(&self.effects);
        self.targets = split_list_field(&self.targets);
        let clamp8 = |v: Option<u8>| v.map(|x| x.min(99));
        self.cost = clamp8(self.cost);
        self.action_cost = clamp8(self.action_cost);
        self.attack = clamp8(self.attack);
        self.defense = clamp8(self.defense);
        self.hq_defense = self.hq_defense.min(999);
        self.layout = self.layout.normalized();
        self
    }
}

/// 兵种合法集（旧库 `VALID_TYPES`；card_type 保持官方口径字符串不建枚举）。
pub const VALID_CARD_TYPES: [&str; 7] = [
    "步兵单位",
    "坦克单位",
    "火炮单位",
    "战斗机单位",
    "轰炸机单位",
    "指令",
    "反制",
];

/// 套装角标基准 12 套（旧库 SETS：11 套 + 「国土阵线」超集；需求方 2026-12-16 拍板）。
pub const SET_ICONS: [&str; 12] = [
    "基础",
    "军团",
    "冬季战争",
    "忠诚",
    "战区",
    "战友",
    "秘密行动",
    "突破",
    "血与铁",
    "海战",
    "世纪大战",
    "国土阵线",
];

/// DIY 关键词基准 15 词（旧库 KEYWORDS；编辑器下拉与搜索侧共用）。
pub const DIY_KEYWORDS: [&str; 15] = [
    "闪击", "烟幕", "守护", "山地", "伏击", "老兵", "动员", "情报", "重甲", "流亡", "收缴", "奋战",
    "冲击", "隐蔽", "精英",
];

/// 保存侧硬校验（旧库 save_card 同口径）：卡名 1–60 字；兵种在 [`VALID_CARD_TYPES`]。
/// 国家 / 模板 / 稀有度是枚举，类型系统天然把关。错误内文 = 中文原因（store 层
/// 原样转 `Error::Rule`）。
pub fn validate_card(card: &DiyCardFull) -> Result<(), String> {
    let name = card.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err("卡名需为 1–60 字".to_owned());
    }
    if !VALID_CARD_TYPES.contains(&card.card_type.as_str()) {
        return Err("兵种非法".to_owned());
    }
    Ok(())
}

/// 逗号分隔输入切数组（旧版逗号分隔输入保存时切数组口径）：按半角/全角逗号拆开、
/// 去首尾空白、丢空项。
pub fn split_list_field(items: &[String]) -> Vec<String> {
    items
        .iter()
        .flat_map(|s| s.split([',', '，']))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Nation 枚举 → 旧库国家码（`01德国`…`11中立`；serde rename 的显式展开——
/// store 写列用）。
pub fn diy_nation_code(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "01德国",
        Nation::UnitedKingdom => "02英国",
        Nation::Japan => "03日本",
        Nation::SovietUnion => "04苏联",
        Nation::UnitedStates => "05美国",
        Nation::France => "06法国",
        Nation::Italy => "07意大利",
        Nation::Poland => "08波兰",
        Nation::Finland => "09芬兰",
        Nation::Anzac => "10澳新",
        Nation::Neutral => "11中立",
    }
}

/// [`DiyCardFull`] → T18 只读视图 [`DiyCard`]（卡牌库索引行；thumb 优先，无缩略
/// 退插画，都没有为空——旧库 `_load_diy` 同口径）。
impl From<&DiyCardFull> for DiyCard {
    fn from(f: &DiyCardFull) -> Self {
        Self {
            code: f.code.clone(),
            name: f.name.clone(),
            nation: f.nation,
            cost: f.cost,
            action_cost: f.action_cost,
            attack: f.attack,
            defense: f.defense,
            rarity: f.rarity.to_official(),
            card_type: f.card_type.clone(),
            series: f.series.clone(),
            text: f.text.clone(),
            keywords: f.keywords.clone(),
            thumb_rel: f
                .thumb_rel
                .clone()
                .or_else(|| f.image_rel.clone())
                .unwrap_or_default(),
            // 版式字段原样收存：typed 版式序列化回 Value（字段全字符串键，序列化
            // 不可能失败；失败兜底 Null 同旧版无版式口径）。
            layout: serde_json::to_value(&f.layout).unwrap_or(serde_json::Value::Null),
        }
    }
}

// ============================================================================
// 发号（旧库 next_code 同口径）
// ============================================================================

/// 16 位导入码后缀字符集（`[0-9A-Z]`，36 进制；旧库 `_suffix` 同字符集）。
const CODE_CHARS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// 随机 4 位后缀（随机源 [`Rng`] 注入；store 运行时喂熵，测试喂固定种子）。
pub fn random_suffix(rng: &mut Rng) -> String {
    (0..4).map(|_| CODE_CHARS[rng.below(36)] as char).collect()
}

fn random_suffix_from(rand: &mut impl FnMut() -> char) -> String {
    (0..4).map(|_| rand()).collect()
}

/// 36 进制后缀 → 数值（字符集外视为 0——只发生在程序错误，兜底不炸）。
fn suffix_to_num(s: &str) -> u32 {
    let mut n = 0u32;
    for c in s.chars() {
        let v = match c {
            '0'..='9' => c as u32 - '0' as u32,
            'A'..='Z' => c as u32 - 'A' as u32 + 10,
            _ => return 0,
        };
        n = n * 36 + v;
    }
    n
}

/// 数值 → 36 进制 4 位后缀（旧库 `_base36` 同构：同字符集、前导零补齐、恒 4 位）。
fn num_to_suffix(mut n: u32) -> String {
    let mut out = [0u8; 4];
    for slot in out.iter_mut().rev() {
        *slot = CODE_CHARS[(n % 36) as usize];
        n /= 36;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 发号纯函数（旧库 next_code 同口径）：
/// - `prefix` = 12 位 `%Y%m%d%H%M`（时钟注入，调用方保证为 12 个 ASCII 数字）；
/// - `rand` = 随机字符源（`[0-9A-Z]`）；`taken` = 已占用码集合
///   （diy_cards.id ∪ diy_codes.code，含软删行——码永不复用）；
/// - 随机重试 24 次；仍冲突按同字符集 36 进制递增兜底；整个后缀空间占满
///   （36^4 理论上限）返回 None。
pub fn next_code(
    prefix: &str,
    rand: &mut impl FnMut() -> char,
    taken: &BTreeSet<String>,
) -> Option<String> {
    let mut suffix = random_suffix_from(rand);
    let mut code = format!("{prefix}{suffix}");
    for _ in 0..24 {
        if !taken.contains(&code) {
            return Some(code);
        }
        suffix = random_suffix_from(rand);
        code = format!("{prefix}{suffix}");
    }
    // 极端情况下按基数递增（36 进制进 36 进制出，杜绝混进制；基数 = 最后一个
    // 候选的后缀，与旧库同口径）。
    let base = suffix_to_num(&suffix);
    for i in 1..36u32.pow(4) {
        let candidate = format!("{prefix}{}", num_to_suffix((base + i) % 36u32.pow(4)));
        if !taken.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// [`next_code`] 的 [`Rng`] 便捷版（store 运行时路径）。
pub fn next_code_with_rng(prefix: &str, rng: &mut Rng, taken: &BTreeSet<String>) -> Option<String> {
    next_code(prefix, &mut || CODE_CHARS[rng.below(36)] as char, taken)
}

// ============================================================================
// 图片纯函数（旧库 _decode_image 同口径）
// ============================================================================

/// 图片字节上限（旧库同口径 8MB）。
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// 图片侧错误（内文 = 旧库同款中文提示；store 层原样转 `Error::Rule`）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiyError {
    #[error("图片必须是 base64")]
    NotBase64,
    #[error("图片 base64 非法")]
    BadBase64,
    #[error("图片超过 8MB")]
    TooLarge,
    #[error("图片格式不支持（png/jpg/webp/gif）")]
    Unsupported,
}

/// 魔数 → 扩展名（png / jpg / webp / gif）。webp 除 RIFF 外多验 4 字节 WEBP、
/// gif 要求 GIF8（覆盖 87a/89a）——比旧库的「RIFF 即 webp / GIF 即 gif」收紧，
/// 挡住伪 RIFF / 伪 GIF 文件（有意分歧，记验收文档）。
pub fn image_ext(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8]) {
        Some("jpg")
    } else if b.starts_with(b"RIFF") && b.len() >= 12 && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else {
        None
    }
}

/// 图片解码纯函数（旧库 `_decode_image` 同口径）：data URL（`data:...;base64,`）
/// 或裸 base64 →（原始字节，扩展名）。顺序 = 先解码 → 尺寸 → 魔数（旧库同序），
/// 报错内文同旧库。
pub fn decode_image(data_url: &str) -> Result<(Vec<u8>, &'static str), DiyError> {
    let raw = if let Some(rest) = data_url.strip_prefix("data:") {
        let (head, payload) = rest.split_once(',').ok_or(DiyError::NotBase64)?;
        if !head.contains(";base64") {
            return Err(DiyError::NotBase64);
        }
        payload
    } else {
        data_url
    };
    let bytes = base64_decode(raw).ok_or(DiyError::BadBase64)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(DiyError::TooLarge);
    }
    let ext = image_ext(&bytes).ok_or(DiyError::Unsupported)?;
    Ok((bytes, ext))
}

/// 标准 base64 解码（零依赖，~30 行：决策 #25 体积目标，不引 base64 crate）。
/// 严格校验 = 旧库 `validate=True` 同口径：非字母表字符（含空白）、中间 `=`、
/// 长度非 4 倍数、`=` 超过 2 个一律 None。
fn base64_decode(s: &str) -> Option<Vec<u8>> {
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

// ============================================================================
// 旧版快照换算（旧库 diy.py revert 尾段 L821-849 同口径）
// ============================================================================

/// 旧版快照换算：对 diy_versions.fields_json 的 JSON Value 原地修正三处版式字段。
/// - layout_version 缺失或 < 2（旧快照）：symbol_height 存的是倍数 → 换算成 pct
///   （|v| > 3 视为已是 pct，v4 迁移防二次换算口径保留）；overall_height 存的是
///   插画纵向 pct → 换算成 art_height，自身清零；
/// - layout_version ≥ 2 但没有 art_height 键、overall_height 非 0（v4/v5 旧列
///   快照）：overall_height → art_height，自身清零。
///
/// 兼容旧库 snake_case 键名与本项目 camelCase 键名；写入一律 camelCase。
/// 取值 / 换算失败按旧库口径落默认值（symbol_height → 0，art_height → 1）。
pub fn convert_legacy_snapshot(f: &mut serde_json::Value) {
    let Some(obj) = f.as_object_mut() else {
        return;
    };
    let num = |o: &serde_json::Map<String, serde_json::Value>, keys: &[&str]| -> Option<f64> {
        keys.iter().find_map(|k| o.get(*k).and_then(|v| v.as_f64()))
    };
    let version = num(obj, &["layoutVersion", "layout_version"])
        .map(|v| v as i64)
        .unwrap_or(0);
    let sym = num(obj, &["symbolHeight", "symbol_height"]);
    let overall = num(obj, &["overallHeight", "overall_height"]);
    let has_art_height = obj.contains_key("artHeight") || obj.contains_key("art_height");
    let round4 = |v: f64| (v * 10_000.0).round() / 10_000.0;
    if version < 2 {
        let pct = match sym {
            Some(v) if v.abs() > 3.0 => round4(v.clamp(-100.0, 100.0)),
            Some(v) if (0.1..=3.0).contains(&v) => round4(((v - 1.0) * 100.0).clamp(-100.0, 100.0)),
            _ => 0.0,
        };
        obj.insert("symbolHeight".to_owned(), serde_json::json!(pct));
        let art = match overall {
            Some(a) if a.abs() > 3.0 => (1.0 + a / 100.0).clamp(0.2, 3.0),
            Some(a) if (0.1..=3.0).contains(&a) => a.clamp(0.2, 3.0),
            _ => 1.0,
        };
        obj.insert("artHeight".to_owned(), serde_json::json!(art));
        obj.insert("overallHeight".to_owned(), serde_json::json!(0.0));
    } else if !has_art_height && overall.map(|a| a != 0.0).unwrap_or(false) {
        let art = overall
            .map(|a| (1.0 + a / 100.0).clamp(0.2, 3.0))
            .unwrap_or(1.0);
        obj.insert("artHeight".to_owned(), serde_json::json!(art));
        obj.insert("overallHeight".to_owned(), serde_json::json!(0.0));
    }
}

// ============================================================================
// 模板预设
// ============================================================================

/// 模板预设类型（旧库 `TEMPLATE_KINDS`：色条 / 种类 / 关键词 / 角标）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiyPresetKind {
    #[serde(rename = "bar")]
    Bar,
    #[default]
    #[serde(rename = "corner")]
    Corner,
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "keyword")]
    Keyword,
}

impl DiyPresetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Corner => "corner",
            Self::Type => "type",
            Self::Keyword => "keyword",
        }
    }
}

/// 模板预设（旧库 diy_templates 行；预设保存后应用到卡 = 把图 / 色条拷到卡名下，
/// 删预设不影响卡）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiyTemplatePreset {
    pub id: String,
    pub kind: DiyPresetKind,
    /// 预设名（1–40 字，store 保存侧校验）。
    pub name: String,
    /// 预设图相对路径（`diy/templates/{id}.{ext}`）。
    pub image_rel: Option<String>,
    /// 色条 RGB（色条预设用；旧库 "r,g,b" 字符串口径，Rust 侧结构化）。
    pub color_rgb: Option<[u8; 3]>,
    pub offset_x: f64,
    pub offset_y: f64,
    pub scale: f64,
    pub text: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

// ============================================================================
// 测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 标准编码器（仅测试用；实现方向 = [`base64_decode`] 严格字母表）。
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

    const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    #[test]
    fn next_code_1000_same_minute_unique() {
        let prefix = "202612161200";
        let mut rng = Rng::new(42);
        let mut taken = BTreeSet::new();
        for _ in 0..1000 {
            let code = next_code_with_rng(prefix, &mut rng, &taken).expect("发号不应失败");
            assert_eq!(code.len(), 16);
            assert!(code.starts_with(prefix));
            assert!(
                code[prefix.len()..]
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()),
                "后缀须为 [0-9A-Z]:{code}"
            );
            assert!(taken.insert(code), "同分钟连发不重");
        }
    }

    #[test]
    fn next_code_clock_rollback_no_dup() {
        // 时钟回拨到同一分钟：前缀相同，靠已占集合避让——前后两批全不重。
        let prefix = "202612121030";
        let mut rng = Rng::new(7);
        let mut taken = BTreeSet::new();
        for _ in 0..200 {
            let code = next_code_with_rng(prefix, &mut rng, &taken).unwrap();
            assert!(taken.insert(code));
        }
        // 「回拨」后重新连发（同一前缀）
        let mut rng2 = Rng::new(99);
        for _ in 0..200 {
            let code = next_code_with_rng(prefix, &mut rng2, &taken).unwrap();
            let fresh = taken.insert(code.clone());
            assert!(fresh, "回拨后同分钟发号不重:{code}");
        }
    }

    #[test]
    fn next_code_conflict_falls_back_to_increment() {
        // 随机源恒 '0' → 24 次重试全部命中已占的 "0000"，兜底 36 进制递增。
        let prefix = "202612161200";
        let taken: BTreeSet<String> = ["0000", "0001", "0002"]
            .iter()
            .map(|s| format!("{prefix}{s}"))
            .collect();
        let code = next_code(prefix, &mut || '0', &taken).unwrap();
        assert_eq!(code, format!("{prefix}0003"), "递增兜底跳过已占后缀");
    }

    #[test]
    fn base64_strict_variants() {
        assert_eq!(base64_decode("QQ==").as_deref(), Some(b"A".as_slice()));
        assert_eq!(base64_decode("QUI=").as_deref(), Some(b"AB".as_slice()));
        assert_eq!(base64_decode("QUJD").as_deref(), Some(b"ABC".as_slice()));
        // 非法：长度非 4 倍数 / 中间等号 / 非字母表字符
        assert!(base64_decode("QQ").is_none());
        assert!(base64_decode("A=B=").is_none());
        assert!(base64_decode("QU\nJD").is_none());
        assert!(base64_decode("QU!D").is_none());
    }

    #[test]
    fn decode_image_four_formats_pass() {
        let cases: Vec<(&[u8], &str)> = vec![
            (PNG_MAGIC, "png"),
            (&[0xFF, 0xD8, 0xFF, 0xE0], "jpg"),
            (b"RIFF\x00\x00\x00\x00WEBP", "webp"),
            (b"GIF89a", "gif"),
        ];
        for (bytes, ext) in cases {
            let data_url = format!("data:image/{ext};base64,{}", b64(bytes));
            let (decoded, got) = decode_image(&data_url).unwrap();
            assert_eq!(got, ext);
            assert_eq!(decoded, bytes);
        }
        // 裸 base64（无 data: 前缀）同口径
        let (decoded, got) = decode_image(&b64(PNG_MAGIC)).unwrap();
        assert_eq!((got, decoded.as_slice()), ("png", PNG_MAGIC));
    }

    #[test]
    fn decode_image_rejects_fakes_and_oversize() {
        // 伪造魔数
        assert_eq!(
            decode_image(&b64(b"MZ fake")).unwrap_err(),
            DiyError::Unsupported
        );
        // 非 base64 的 data URL
        assert_eq!(
            decode_image("data:text/plain,hello").unwrap_err(),
            DiyError::NotBase64
        );
        // 坏 base64
        assert_eq!(
            decode_image("data:image/png;base64,***").unwrap_err(),
            DiyError::BadBase64
        );
        // 超 8MB（合法 png 魔数 + 填充）
        let mut big = PNG_MAGIC.to_vec();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        assert_eq!(decode_image(&b64(&big)).unwrap_err(), DiyError::TooLarge);
        // 空字节串 → 未知魔数
        assert_eq!(decode_image("").unwrap_err(), DiyError::Unsupported);
    }

    #[test]
    fn image_ext_webp_gif_strict() {
        assert_eq!(image_ext(b"RIFFxxxxWAVE"), None, "伪 RIFF 不当 webp");
        assert_eq!(image_ext(b"GIF?x"), None, "伪 GIF 不当 gif");
        assert_eq!(image_ext(b"GIF89a"), Some("gif"));
        assert_eq!(image_ext(PNG_MAGIC), Some("png"));
        assert_eq!(image_ext(&[]), None);
    }

    #[test]
    fn legacy_snapshot_multiplier_to_pct() {
        // v1 快照：symbol_height 是倍数（2.0 → +100%）、overall_height 是插画 pct
        //（150 → art_height 2.5）
        let mut f = json!({ "name": "旧卡", "symbolHeight": 2.0, "overallHeight": 150.0 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["symbolHeight"], json!(100.0));
        assert_eq!(f["artHeight"], json!(2.5));
        assert_eq!(f["overallHeight"], json!(0.0));
        assert!(f.get("layoutVersion").is_none(), "不写 layoutVersion");
    }

    #[test]
    fn legacy_snapshot_already_pct_and_clamps() {
        // |v| > 3 视为已是 pct（v4 迁移防二次换算口径）：500 → 钳 100；0.5 → -50；
        // 0.05（区间外）→ 0；插画 pct -300 → art_height 0.2 下限。
        let mut f = json!({ "symbolHeight": 500.0, "overallHeight": -300.0, "layoutVersion": 1 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["symbolHeight"], json!(100.0));
        assert_eq!(f["artHeight"], json!(0.2));

        let mut f = json!({ "symbolHeight": 0.5, "overallHeight": 2.0 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["symbolHeight"], json!(-50.0));
        assert_eq!(f["artHeight"], json!(2.0), "0.1..3 视为倍率直取");

        let mut f = json!({ "symbolHeight": 0.05 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["symbolHeight"], json!(0.0));
        assert_eq!(f["artHeight"], json!(1.0));
    }

    #[test]
    fn v2_snapshot_missing_art_height_converts() {
        // v2 快照但缺 art_height、overall_height 非 0（旧列快照口径）
        let mut f = json!({ "layoutVersion": 2, "overallHeight": 80.0, "symbolHeight": 10.0 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["artHeight"], json!(1.8));
        assert_eq!(f["overallHeight"], json!(0.0));
        // v2 快照已有 art_height → 不动
        let mut f = json!({ "layoutVersion": 2, "overallHeight": 80.0, "artHeight": 1.0 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["artHeight"], json!(1.0));
        assert_eq!(f["overallHeight"], json!(80.0));
    }

    #[test]
    fn legacy_snapshot_snake_case_keys() {
        // 旧库 diy.py fields_json 是 snake_case 键名
        let mut f = json!({ "layout_version": 1, "symbol_height": 1.5, "overall_height": 0 });
        convert_legacy_snapshot(&mut f);
        assert_eq!(f["symbolHeight"], json!(50.0));
        assert_eq!(f["artHeight"], json!(1.0), "overall 0 → 默认 1");
        assert_eq!(f["overallHeight"], json!(0.0));
    }

    #[test]
    fn normalize_clamps_and_truncates() {
        let card = DiyCardFull {
            name: "x".repeat(80),
            english_name: "e".repeat(100),
            text: "t".repeat(3000),
            keywords: (0..15)
                .map(|i| format!("kw{i}-{}", "y".repeat(25)))
                .collect(),
            triggers: vec!["伏击, 守护".to_owned(), "，烟幕，".to_owned()],
            layout: DiyLayout {
                footer_size: 60.0, // 旧库怪癖:初值 60,钳位区间 [8,40]
                offset_x: 999.0,
                art_height: 9.0,
                ..DiyLayout::default()
            },
            ..DiyCardFull::default()
        };
        let n = card.normalized();
        assert_eq!(n.name.chars().count(), 60);
        assert_eq!(n.english_name.chars().count(), 60);
        assert_eq!(n.text.chars().count(), 2000);
        assert_eq!(n.keywords.len(), 12);
        assert!(n.keywords.iter().all(|k| k.chars().count() <= 20));
        assert_eq!(n.triggers, vec!["伏击", "守护", "烟幕"], "逗号切数组");
        assert_eq!(n.layout.footer_size, 40.0);
        assert_eq!(n.layout.offset_x, 300.0);
        assert_eq!(n.layout.art_height, 3.0);
    }

    #[test]
    fn validate_card_rules() {
        let mut card = DiyCardFull::default();
        assert_eq!(validate_card(&card), Err("卡名需为 1–60 字".to_owned()));
        card.name = "苏联试作".to_owned();
        card.card_type = "导弹".to_owned();
        assert_eq!(validate_card(&card), Err("兵种非法".to_owned()));
        card.card_type = "轰炸机单位".to_owned();
        assert_eq!(validate_card(&card), Ok(()));
    }

    #[test]
    fn diy_card_full_serde_roundtrip_camel_case() {
        let card = DiyCardFull::default();
        let v = serde_json::to_value(&card).unwrap();
        // camelCase 兼容旧库前端 payload / 快照（card_type 沿旧库键名 "type"）
        assert_eq!(v["type"], json!("步兵单位"));
        assert_eq!(v["hqDefense"], json!(20));
        assert_eq!(v["setIcon"], json!("基础"));
        assert_eq!(v["flashColor"], json!("金色"));
        assert_eq!(v["flashText"], json!("white"));
        assert_eq!(v["nameSize"], json!(90.0), "版式字段平铺");
        assert_eq!(v["barRgb"], json!([0, 0, 0]));
        assert!(v.get("createdAt").is_none(), "store 元数据不进快照");
        let back: DiyCardFull = serde_json::from_value(v).unwrap();
        assert_eq!(back, card);
        // 旧库 "r,g,b" 字符串口径反序列化兼容
        let old: DiyCardFull = serde_json::from_value(json!({ "barRgb": "12,34,56" })).unwrap();
        assert_eq!(old.layout.bar_rgb, [12, 34, 56]);
    }

    #[test]
    fn parse_rgb_variants() {
        assert_eq!(parse_rgb("12,34,56"), Some([12, 34, 56]));
        assert_eq!(parse_rgb(" 0 , 128 , 255 "), Some([0, 128, 255]));
        assert_eq!(parse_rgb("300,-1,5"), Some([255, 0, 5]), "越界钳位");
        assert_eq!(parse_rgb(""), None);
        assert_eq!(parse_rgb("1,2"), None);
    }

    #[test]
    fn diy_card_to_view_maps_fields() {
        let card = DiyCardFull {
            code: "202612161200ABCD".to_owned(),
            name: "试作一号".to_owned(),
            ..DiyCardFull::default()
        };
        let view = DiyCard::from(&card);
        assert_eq!(view.code, card.code);
        assert_eq!(view.rarity, Rarity::Iron, "普通 → 铁卡（档位近似）");
        assert_eq!(view.thumb_rel, "", "无图无缩略为空");
        assert_eq!(view.layout["nameSize"], json!(90.0));
        assert_eq!(view.nation, Nation::SovietUnion);
    }

    #[test]
    fn split_list_field_cases() {
        assert_eq!(
            split_list_field(&["a, b".to_owned(), "，c，".to_owned(), "  ".to_owned()]),
            vec!["a", "b", "c"]
        );
        assert!(split_list_field(&[]).is_empty());
    }
}
