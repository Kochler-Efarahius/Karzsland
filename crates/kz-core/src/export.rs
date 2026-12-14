//! 卡牌列表导出（T47 / 产品 28）：TSV，列集 = 旧版 11 列；文件带 UTF-8 BOM、行尾 CRLF。
//! 公式注入防护：单元格首字符为 `= + - @` 或制表符/换行时前缀 `'`（Excel 不当公式执行）。
//!
//! 输入 = [`CardEntry`]（卡牌库条目域）：产品 28「行数 = 命中数」对混合模式也成立；
//! DIY 缺省列（英文 / 卡池）留空、DIY 导入码 = 16 位码——口径随 M9 DIY 库落地复核。

use crate::diy::CardEntry;
use crate::filter::{nation_label, rarity_label};

/// 旧版导出列表 11 列（M5 收口挂账口径）。
pub const LIST_HEADERS: [&str; 11] = [
    "费用",
    "名称",
    "英文",
    "类型",
    "国家",
    "稀有度",
    "套装",
    "攻击",
    "防御",
    "导入码",
    "卡池",
];

/// 空值单元格（攻击 / 防御 / 费用可空）。
const EMPTY: &str = "";

/// 卡牌列表 → TSV 文本（含 BOM，行尾 CRLF，末行不带换行——调用方直接写文件）。
/// `cards` 顺序 = 当前列表顺序（导出所见即所得）。
pub fn cards_list_tsv(cards: &[CardEntry<'_>]) -> String {
    let mut rows = Vec::with_capacity(cards.len() + 1);
    rows.push(LIST_HEADERS.join("\t"));
    for e in cards {
        let (english, import_code, pool) = match e {
            CardEntry::Official(c) => (
                c.english.as_str(),
                c.import_code.clone().unwrap_or_default(),
                c.pool.as_str(),
            ),
            // DIY 无英文名与卡池概念；导入码 = 16 位码（M9 复核口径）。
            CardEntry::Diy(d) => ("", d.code.clone(), ""),
        };
        let cells = [
            e.cost()
                .map(|v| v.to_string())
                .unwrap_or_else(|| EMPTY.into()),
            e.name().to_owned(),
            english.to_owned(),
            e.card_type().to_owned(),
            nation_label(e.nation()).to_owned(),
            rarity_label(e.rarity()).to_owned(),
            e.series().to_owned(),
            e.attack()
                .map(|v| v.to_string())
                .unwrap_or_else(|| EMPTY.into()),
            e.defense()
                .map(|v| v.to_string())
                .unwrap_or_else(|| EMPTY.into()),
            import_code,
            pool.to_owned(),
        ];
        let line: Vec<String> = cells.iter().map(|s| guard(s)).collect();
        rows.push(line.join("\t"));
    }
    let mut out = String::from("\u{FEFF}");
    out.push_str(&rows.join("\r\n"));
    out
}

/// 公式注入防护：首字符是公式起始符（`= + - @`）或含制表/换行时，前缀 `'` 并压平空白。
fn guard(s: &str) -> String {
    let flat = s.replace(['\t', '\r', '\n'], " ");
    if flat.starts_with(['=', '+', '-', '@']) {
        format!("'{flat}")
    } else {
        flat
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Card, Category, Nation, Rarity};

    fn card(name: &str, english: &str, import: Option<&str>) -> Card {
        Card {
            id: format!("id-{name}"),
            name: name.into(),
            official_name: name.into(),
            english: english.into(),
            nation: Nation::SovietUnion,
            cost: Some(3),
            action_cost: None,
            attack: Some(2),
            defense: None,
            rarity: Rarity::Iron,
            card_type: "单位".into(),
            series: "SERIES-1".into(),
            category: Category::Official,
            variant: String::new(),
            pool: "现役".into(),
            playable: true,
            keywords: vec![],
            triggers: vec![],
            effects: vec![],
            targets: vec![],
            text_flat: String::new(),
            from_relations: vec![],
            to_relations: vec![],
            image_rel: String::new(),
            import_code: import.map(Into::into),
        }
    }

    #[test]
    fn tsv_headers_bom_and_crlf() {
        let t = cards_list_tsv(&[]);
        assert!(t.starts_with('\u{FEFF}'), "BOM");
        assert_eq!(t.trim_start_matches('\u{FEFF}'), LIST_HEADERS.join("\t"));
        let full = cards_list_tsv(&[crate::diy::CardEntry::Official(&card(
            "柏林之路",
            "Road to Berlin",
            Some("8i"),
        ))]);
        assert!(full.contains("\r\n"), "CRLF 行尾");
        assert!(full.contains("柏林之路\tRoad to Berlin"));
        assert!(full.contains("8i"));
    }

    #[test]
    fn formula_injection_guarded() {
        let mut c = card("=SUM(A1)", "evil", None);
        c.name = "=SUM(A1)".into();
        let t = cards_list_tsv(&[crate::diy::CardEntry::Official(&c)]);
        assert!(t.contains("'=SUM(A1)"), "公式首字符需前缀单引号");
    }

    /// DIY 条目不缺行（产品 28「行数 = 命中数」），缺省列 = 空串、导入码 = 16 位码。
    #[test]
    fn diy_entry_keeps_row_count() {
        let d = crate::diy::DiyCard {
            code: "202612151234abcd".into(),
            name: "手搓卡".into(),
            nation: Nation::SovietUnion,
            cost: Some(2),
            action_cost: None,
            attack: Some(1),
            defense: None,
            rarity: Rarity::Iron,
            card_type: "单位".into(),
            series: String::new(),
            text: String::new(),
            keywords: vec![],
            thumb_rel: String::new(),
            layout: serde_json::Value::Null,
        };
        let t = cards_list_tsv(&[crate::diy::CardEntry::Diy(&d)]);
        let line = t.lines().nth(1).expect("DIY 行存在");
        assert_eq!(line.split('\t').count(), LIST_HEADERS.len(), "列数不变");
        assert!(line.contains("202612151234abcd"), "导入码 = 16 位码");
        assert!(line.contains("手搓卡"));
    }
}
