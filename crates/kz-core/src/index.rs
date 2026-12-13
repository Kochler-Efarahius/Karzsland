//! 内存索引（tech-design §2「加载索引」）：构建一次 O(n)，之后检索零 IO。

use std::collections::HashMap;

use crate::error::KzError;
use crate::model::{Card, Hq, Nation, Rarity, Relation};

/// 全量官方数据 + 预建索引（不可变；UI/API 只读共享）。
#[derive(Debug, Default)]
pub struct OfficialData {
    /// 全部卡（jsonl 行序）。
    pub cards: Vec<Card>,
    /// 全部关系边（jsonl 行序）。
    pub relations: Vec<Relation>,
    /// 卡 id → `cards` 下标。
    pub by_id: HashMap<String, usize>,
    /// 卡组码 → 卡 id（2026-12-09 数据实查：1745 卡全带码且全局唯一）。
    pub by_import_code: HashMap<String, String>,
    /// 国家 → 默认总部名（决策 #30：总部 v1 只是占位符，无 HQ 实体）。
    pub hq_defaults: HashMap<Nation, String>,
    /// 全部总部（hqs.json 15 条）——文本卡表 `HQ:` 名解析用（T42）。
    pub hqs: Vec<Hq>,
    /// 各维度预排序下标（排序键 = 费用、名称、id）。
    by_nation: HashMap<Nation, Vec<usize>>,
    by_cost: HashMap<u8, Vec<usize>>,
    by_rarity: HashMap<Rarity, Vec<usize>>,
    by_series: HashMap<String, Vec<usize>>,
}

impl OfficialData {
    /// 校验数据不变量并构建全部索引。
    ///
    /// # Errors
    /// 重复卡 id、重复卡组码、关系边端点缺失、同一国家多个默认总部。
    pub fn build(
        cards: Vec<Card>,
        relations: Vec<Relation>,
        hqs: Vec<Hq>,
    ) -> Result<Self, KzError> {
        let mut by_id = HashMap::with_capacity(cards.len());
        for (i, card) in cards.iter().enumerate() {
            let id = &card.id;
            if by_id.insert(id.clone(), i).is_some() {
                return Err(KzError::Data(format!("重复卡 id: {id}")));
            }
        }
        let mut by_import_code = HashMap::with_capacity(cards.len());
        for card in &cards {
            if let Some(code) = &card.import_code {
                if by_import_code
                    .insert(code.clone(), card.id.clone())
                    .is_some()
                {
                    return Err(KzError::Data(format!("重复卡组码 {code}（{}）", card.id)));
                }
            }
        }
        for edge in &relations {
            if !by_id.contains_key(&edge.source) || !by_id.contains_key(&edge.target) {
                return Err(KzError::Data(format!(
                    "关系边端点缺失: {} -> {}（{}）",
                    edge.source, edge.target, edge.relation_type
                )));
            }
        }
        let mut hq_defaults = HashMap::new();
        for hq in &hqs {
            if hq.is_default {
                let nation = hq.nation;
                if hq_defaults.insert(nation, hq.name.clone()).is_some() {
                    return Err(KzError::Data(format!("国家 {nation:?} 有多个默认总部")));
                }
            }
        }

        // 预排序列表：先定全局顺序（费用、名称、id），各桶按下标落入即天然有序。
        let mut order: Vec<usize> = (0..cards.len()).collect();
        order.sort_by(|&a, &b| {
            cards[a]
                .cost
                .unwrap_or(u8::MAX)
                .cmp(&cards[b].cost.unwrap_or(u8::MAX))
                .then_with(|| cards[a].name.cmp(&cards[b].name))
                .then_with(|| cards[a].id.cmp(&cards[b].id))
        });
        let mut by_nation: HashMap<Nation, Vec<usize>> = HashMap::new();
        let mut by_cost: HashMap<u8, Vec<usize>> = HashMap::new();
        let mut by_rarity: HashMap<Rarity, Vec<usize>> = HashMap::new();
        let mut by_series: HashMap<String, Vec<usize>> = HashMap::new();
        for i in order {
            let card = &cards[i];
            by_nation.entry(card.nation).or_default().push(i);
            if let Some(cost) = card.cost {
                by_cost.entry(cost).or_default().push(i);
            }
            by_rarity.entry(card.rarity).or_default().push(i);
            let series = card.series.clone();
            by_series.entry(series).or_default().push(i);
        }
        Ok(Self {
            cards,
            relations,
            by_id,
            by_import_code,
            hq_defaults,
            hqs,
            by_nation,
            by_cost,
            by_rarity,
            by_series,
        })
    }

    /// 按 id 取卡。
    pub fn card(&self, id: &str) -> Option<&Card> {
        self.by_id.get(id).map(|&i| &self.cards[i])
    }

    /// 指定国家的卡（已排序）。
    pub fn by_nation(&self, nation: Nation) -> &[usize] {
        self.by_nation.get(&nation).map_or(&[], Vec::as_slice)
    }

    /// 指定费用的卡（已排序；无费用卡不出现）。
    pub fn by_cost(&self, cost: u8) -> &[usize] {
        self.by_cost.get(&cost).map_or(&[], Vec::as_slice)
    }

    /// 指定稀有度的卡（已排序）。
    pub fn by_rarity(&self, rarity: Rarity) -> &[usize] {
        self.by_rarity.get(&rarity).map_or(&[], Vec::as_slice)
    }

    /// 指定系列的卡（已排序）。
    pub fn by_series(&self, series: &str) -> &[usize] {
        self.by_series.get(series).map_or(&[], Vec::as_slice)
    }

    /// 可构筑卡数。基线口径 = category 官方（需求方 2026-12-09 拍板：老兵/衍生物不可构筑；
    /// 旧文档数字 1656 = 官方 1612 + 老兵 44，按新口径废弃）。
    pub fn buildable_count(&self) -> usize {
        self.cards.iter().filter(|c| c.buildable()).count()
    }

    /// 国家默认总部名（占位符）。
    pub fn hq_default(&self, nation: Nation) -> Option<&str> {
        self.hq_defaults.get(&nation).map(String::as_str)
    }
}
