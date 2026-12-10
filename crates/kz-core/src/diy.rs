//! DIY 卡只读模型 + 统一「卡片视图」（T18 步骤 1）。
//!
//! M9 之前只有模型、没有数据：DIY 列表为空（任务卡 T18 步骤 2），加载 / 发号 /
//! 版式渲染随 M9（T72 起）接入。平台无关纪律同 crate 级（决策 #27）：零 std::fs、零时钟。

use serde::{Deserialize, Serialize};

use crate::model::{Card, Category, Nation, Rarity};

/// DIY 卡只读模型。字段集 = 任务卡 T18 口径（照旧库 diy_cards 导出结构）：
/// 名称、国家、费用、行动费、攻防、稀有度、类型、系列、正文、关键词、16 位码、缩略图路径、版式字段。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiyCard {
    /// 16 位导入码（日期时间 + 4 位随机，M9/T73 发号，全库唯一；本模型里兼稳定键）。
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
