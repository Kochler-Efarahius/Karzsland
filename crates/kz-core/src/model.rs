//! 官方数据 serde 模型（tech-design §2.1）：jsonl → 内存 →（未来）API/UI 共用同一份，防字段漂移。
//!
//! jsonl 里模型未收录的字段（tagSource、mdPath、diyStatus 等）由 serde 默认忽略——
//! 官方数据加字段不破解析。

use serde::{Deserialize, Serialize};

/// 国家（值 = data/ 目录原样 11 值，外部契约不改编）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Nation {
    #[serde(rename = "01德国")]
    Germany,
    #[serde(rename = "02英国")]
    UnitedKingdom,
    #[serde(rename = "03日本")]
    Japan,
    #[serde(rename = "04苏联")]
    SovietUnion,
    #[serde(rename = "05美国")]
    UnitedStates,
    #[serde(rename = "06法国")]
    France,
    #[serde(rename = "07意大利")]
    Italy,
    #[serde(rename = "08波兰")]
    Poland,
    #[serde(rename = "09芬兰")]
    Finland,
    #[serde(rename = "10澳新")]
    Anzac,
    #[serde(rename = "11中立")]
    Neutral,
}

/// 稀有度（同名上限铁4铜3银2金1，T09 规则引擎用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Rarity {
    #[serde(rename = "铁卡")]
    Iron,
    #[serde(rename = "铜卡")]
    Bronze,
    #[serde(rename = "银卡")]
    Silver,
    #[serde(rename = "金卡")]
    Gold,
}

/// 卡牌类别。可构筑 = 仅 [`Category::Official`]（需求方 2026-12-09 拍板：老兵、衍生物均不可构筑）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Category {
    #[serde(rename = "官方")]
    Official,
    #[serde(rename = "老兵")]
    Veteran,
    #[serde(rename = "衍生物")]
    Derivative,
}

/// 单张卡（字段集 = tech-design §2.1 表；id 永不改 = 卡图文件名去扩展名）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub name: String,
    pub official_name: String,
    pub english: String,
    pub nation: Nation,
    /// 衍生物可为 null。
    pub cost: Option<u8>,
    pub action_cost: Option<u8>,
    pub attack: Option<u8>,
    pub defense: Option<u8>,
    pub rarity: Rarity,
    #[serde(rename = "type")]
    pub card_type: String,
    pub series: String,
    pub category: Category,
    pub variant: String,
    /// 活跃 / 预备 / 衍生（数据原样字符串，口径未定死故不建枚举）。
    pub pool: String,
    /// 数据层标记（衍生物 = false）；可构筑判定另见 [`Card::buildable`]。
    pub playable: bool,
    pub keywords: Vec<String>,
    pub triggers: Vec<String>,
    pub effects: Vec<String>,
    pub targets: Vec<String>,
    /// 2 字符卡组码。2026-12-09 数据实查：1745 卡全带码且全局唯一，老兵/衍生物也带码。
    pub import_code: Option<String>,
    /// 正文平文本（搜索目标）。
    pub text_flat: String,
    /// 入边（本卡由谁派生）与出边（本卡派生出谁）；jsonl 管道串「显示名|id|类型」解析后取 (id, 类型)。
    #[serde(deserialize_with = "relations")]
    pub from_relations: Vec<(String, String)>,
    #[serde(deserialize_with = "relations")]
    pub to_relations: Vec<(String, String)>,
    /// 卡图相对路径（kz-media 用）。
    pub image_rel: String,
}

impl Card {
    /// 可构筑（有资格进卡组）：仅官方卡；老兵/衍生物不可构筑（决策 #32）。
    /// 「预备」pool 也算可构筑（决策 #33）——现役状态不影响资格。
    pub fn buildable(&self) -> bool {
        self.category == Category::Official
    }
}

impl Nation {
    /// 国家图标的资源词干（`assets/nations/{词干}_k.png` 的命名契约；中立 = "neu"
    /// 菱形圈，2026-12-15 接入，内芯透明）。
    /// UI 组件（kz-app `nation_grid`）与卡组图/接口导出共用这一份映射。
    pub fn icon_stem(self) -> Option<&'static str> {
        Some(match self {
            Self::Germany => "ger",
            Self::UnitedKingdom => "eng",
            Self::Japan => "jap",
            Self::SovietUnion => "sov",
            Self::UnitedStates => "usa",
            Self::France => "fra",
            Self::Italy => "ita",
            Self::Poland => "pol",
            Self::Finland => "fin",
            Self::Anzac => "anz",
            Self::Neutral => "neu",
        })
    }
}

/// 「显示名|id|类型」管道串 → (id, 类型)。显示名丢弃（名字可改，id 才是契约）。
fn relations<'de, D>(deserializer: D) -> Result<Vec<(String, String)>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Vec::<String>::deserialize(deserializer)?;
    raw.into_iter()
        .map(|s| match s.split('|').collect::<Vec<_>>()[..] {
            [_display, id, ty] => Ok((id.to_owned(), ty.to_owned())),
            _ => Err(serde::de::Error::custom(format!(
                "畸形关系串（应为 显示名|id|类型）: {s}"
            ))),
        })
        .collect()
}

/// relations.jsonl 单条边（基线 403 条；类型 ∈ 老兵/衍生物/衍生）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub relation_type: String,
    pub source_name: String,
    pub target_name: String,
}

/// 总部（v1 仅占位符，决策 #30）：只用 `is_default` 条目构成 国家→默认总部名。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hq {
    pub nation: Nation,
    pub name: String,
    #[serde(rename = "is_default")]
    pub is_default: bool,
}
