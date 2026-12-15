//! 卡组库压缩包内容层（T51；旧版 `backend/packs.py` 对应）：manifest / decks.json
//! 的生成与解析、导入计划。纯函数零 IO——zip 组装、落盘、事务写库在 kz-store
//! （依赖方向 §2：core 不碰文件不碰库）。
//!
//! 格式：`manifest.json`（版本 / 数量 / 导出时跳过清单）+ `decks.json`（条目数组，
//! `code` 是唯一事实源——导入只认码，名称/高亮/上限作 patch）+ `README.md` +
//! 可选 `images/*.png`。只收官方卡组：DIY 判定 = [`crate::deck::classify_deck`]
//! （#91：显式 mode 与内容违规都算，分别记「DIY 卡组」/「含 DIY 卡」，照旧版双因）。

use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::deck::{Deck, MODE_OFFICIAL};
use crate::index::OfficialData;

/// 包内结构版本（导入侧宽松：只读 decks.json，不硬校验 manifest——旧版同口径）。
pub const PACK_SCHEMA_VERSION: u32 = 1;
pub const PACK_APP: &str = "卡兹大陆";
pub const PACK_KIND: &str = "decks";
/// 单包条目上限（旧版 MAX_DECKS：防误拖巨型文件一次性灌库）。
pub const MAX_PACK_DECKS: usize = 200;

pub const PACK_README: &str = "# 卡兹大陆 · 卡组库\n\n\
- 只含官方卡组（DIY 卡组与含 DIY 卡的卡组不会导出）。\n\
- `decks.json` 里每条都有 `code`（%% 卡组代码），导入以它为准。\n\
- 图片为可选，仅在导出时勾选才出现，导入会忽略图片。\n";

/// decks.json 条目（导出形状）。`hq_name` 仅信息性——码里没有 HQ，导入不还原（旧版
/// hqCode 同口径，产品 62「全部还原」以码为准）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackEntry {
    pub name: String,
    /// 恒 `official`（DIY 不进包）。
    pub mode: String,
    /// 中文标签（「苏联」——全站口径）。
    pub main_nation: String,
    pub ally_nation: String,
    pub hq_name: Option<String>,
    pub code: String,
    pub highlighted: bool,
    pub main_cap: Option<u16>,
    pub ally_cap: Option<u16>,
    pub ally_gold_allowed: Option<bool>,
    pub card_count: u16,
    pub updated_at: String,
}

/// manifest.skipped 一条 = 导出跳过 / 导入报告的通用形状。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackSkipped {
    pub name: Option<String>,
    pub reason: String,
}

/// manifest.json。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackManifest {
    pub schema_version: u32,
    pub app: String,
    pub kind: String,
    pub created_at: String,
    pub count: usize,
    pub skipped: Vec<PackSkipped>,
}

pub fn manifest_new(count: usize, skipped: Vec<PackSkipped>, created_at: &str) -> PackManifest {
    PackManifest {
        schema_version: PACK_SCHEMA_VERSION,
        app: PACK_APP.to_owned(),
        kind: PACK_KIND.to_owned(),
        created_at: created_at.to_owned(),
        count,
        skipped,
    }
}

/// 导出排序：高亮优先、更新新在前（旧版 `highlighted DESC, updated_at DESC`）；
/// id 兜底保证确定性。
pub fn pack_order(a: &Deck, b: &Deck) -> Ordering {
    b.highlighted
        .cmp(&a.highlighted)
        .then_with(|| b.updated_at.cmp(&a.updated_at))
        .then_with(|| a.id.cmp(&b.id))
}

/// 单卡组 → 包条目。`Err(reason)` = 该卡组跳过（导出侧记 manifest.skipped）。
pub fn pack_entry(deck: &Deck, data: &OfficialData) -> Result<PackEntry, String> {
    if deck.mode != MODE_OFFICIAL {
        return Err("DIY 卡组".to_owned());
    }
    // #91 内容判定：官方模式但违规（未知码 / 超限…）也留在库里不导出——旧版
    // has_diy 语义在这里就是「内容非官方资格」。
    if crate::deck::classify_deck(deck, data) != MODE_OFFICIAL {
        return Err("含 DIY 卡".to_owned());
    }
    let cards: Vec<(String, u8)> = deck.cards.iter().map(|(k, &n)| (k.clone(), n)).collect();
    let code = crate::deckcode::build_code(deck.main_nation, deck.ally_nation, &cards, data)
        .map_err(|_| "无法生成卡组代码".to_owned())?;
    Ok(PackEntry {
        name: deck.name.clone(),
        mode: MODE_OFFICIAL.to_owned(),
        main_nation: crate::filter::nation_label(deck.main_nation).to_owned(),
        ally_nation: crate::filter::nation_label(deck.ally_nation).to_owned(),
        hq_name: deck.hq_name.clone(),
        code,
        highlighted: deck.highlighted,
        main_cap: deck.main_cap,
        ally_cap: deck.ally_cap,
        ally_gold_allowed: deck.ally_gold_allowed,
        card_count: deck.total_count(),
        updated_at: deck.updated_at.clone(),
    })
}

/// decks.json 整体校验：合法 JSON 数组、条目数 ≤ [`MAX_PACK_DECKS`]。
/// 逐条的对错在 [`plan_import`] 分流（单条失败不中断，旧版同口径）。
pub fn parse_entries(decks_json: &str) -> Result<Vec<serde_json::Value>, String> {
    let v: serde_json::Value =
        serde_json::from_str(decks_json).map_err(|_| "decks.json 不是合法 JSON".to_owned())?;
    let arr = v.as_array().ok_or("decks.json 必须是数组")?;
    if arr.len() > MAX_PACK_DECKS {
        return Err(format!("一次最多导入 {MAX_PACK_DECKS} 个卡组"));
    }
    Ok(arr.clone())
}

/// 导入计划：逐条分流后的待建组（id / 时间戳由 store 注入）与报告。
/// 规则把关与界面加卡同一出口（[`crate::deck::import_cards_into`]）——违规条目
/// 拒绝进 `errors`，继续下一条（2026-12-15 拍板：zip 通道整份判定，不同于界面
/// 粘贴的「警告仍保存」，官方包不该带违规）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportPlan {
    pub inserts: Vec<Deck>,
    pub skipped: Vec<PackSkipped>,
    pub errors: Vec<PackSkipped>,
}

/// 宽松条目（导入侧：只取 patch 相关字段，码是唯一事实源）。
#[derive(Default, Deserialize)]
#[serde(default)]
struct RawEntry {
    name: Option<String>,
    mode: Option<String>,
    code: Option<String>,
    highlighted: bool,
    main_cap: Option<u16>,
    ally_cap: Option<u16>,
    ally_gold_allowed: Option<bool>,
}

/// 逐条解析 + 规则判定 → 导入计划。`existing_names` = 库内现存名（软删除外，
/// 旧版 `deleted_at IS NULL` 口径）——同名自动改「名称 (2)」。
pub fn plan_import(
    items: &[serde_json::Value],
    existing_names: &[String],
    data: &OfficialData,
) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let mut taken: BTreeSet<String> = existing_names.iter().cloned().collect();
    for item in items {
        let raw: RawEntry = match serde_json::from_value(item.clone()) {
            Ok(r) => r,
            Err(_) => {
                plan.skipped.push(PackSkipped {
                    name: None,
                    reason: "条目不是对象".to_owned(),
                });
                continue;
            }
        };
        let name = raw.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let Some(code) = raw.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            plan.skipped.push(PackSkipped {
                name: name.map(str::to_owned),
                reason: "缺少卡组代码".to_owned(),
            });
            continue;
        };
        if raw.mode.as_deref().is_some_and(|m| m != MODE_OFFICIAL) || code.contains("|DIY|") {
            plan.skipped.push(PackSkipped {
                name: Some(code_name(name)),
                reason: "DIY 卡组".to_owned(),
            });
            continue;
        }
        match plan_one(name, code, &raw, &mut taken, data) {
            Ok(deck) => plan.inserts.push(deck),
            Err(reason) => plan.errors.push(PackSkipped {
                name: Some(code_name(name)),
                reason,
            }),
        }
    }
    plan
}

/// 跳过 / 错误条目的显示名：条目名优先，回落码前缀截断（给「哪个包条目出事」
/// 一个可指认的线索；旧版只报 None——这里更好认，不改结构）。
fn code_name(name: Option<&str>) -> String {
    name.map(str::to_owned)
        .unwrap_or_else(|| "（无名条目）".to_owned())
}

/// 单条：码解析 → 主=盟守卫 → 规则把关 → 唯一名。`Err` = 报告给用户的中文原因。
fn plan_one(
    name: Option<&str>,
    code: &str,
    raw: &RawEntry,
    taken: &mut BTreeSet<String>,
    data: &OfficialData,
) -> Result<Deck, String> {
    let parsed = crate::deckcode::parse_code(code, data);
    if !parsed.errors.is_empty() {
        return Err(format!("卡组码无法解析：{}", parsed.errors[0]));
    }
    let (Some(main), Some(ally)) = (parsed.main_nation, parsed.ally_nation) else {
        return Err("卡组码缺少主国或盟国".to_owned());
    };
    if main == ally {
        return Err("主国与盟国相同".to_owned());
    }
    let mut deck = Deck {
        id: String::new(),
        name: String::new(),
        mode: MODE_OFFICIAL.to_owned(),
        main_nation: main,
        ally_nation: ally,
        hq_name: None, // 码里没有 HQ：跟随主国默认（旧版同口径）
        cards: std::collections::BTreeMap::new(),
        cover_card_id: None,
        highlighted: raw.highlighted,
        main_cap: raw.main_cap,
        ally_cap: raw.ally_cap,
        ally_gold_allowed: raw.ally_gold_allowed,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let cards: Vec<(String, u8)> = parsed.cards;
    let problems = crate::deck::import_cards_into(&mut deck, &cards, data);
    if let Some(first) = problems.first() {
        return Err(format!("内容不合规：{first}"));
    }
    // 唯一名：条目名优先，回落「导入卡组」（旧版 _unique_name 同款 (2)/(3) 序号）。
    deck.name = unique_name(name.unwrap_or("导入卡组"), taken);
    Ok(deck)
}

/// 同名加 (2)/(3)…；`taken` = 库内已有名 + 本次已用名（旧版 `_unique_name`）。
pub fn unique_name(name: &str, taken: &mut BTreeSet<String>) -> String {
    let base = name.trim();
    let base = if base.is_empty() {
        "导入卡组"
    } else {
        base
    };
    if taken.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let cand = format!("{base} ({n})");
        if taken.insert(cand.clone()) {
            return cand;
        }
        n += 1;
    }
}

/// 图片文件名：剥 Windows 非法字符 + 40 字截断 + `.png` + `-2` 去重
/// （旧版 `_safe_name`；按字符截断不劈 UTF-8）。
pub fn safe_image_name(name: &str, used: &mut BTreeSet<String>) -> String {
    let mut base: String = name
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    if base.is_empty() {
        base = "deck".to_owned();
    }
    base = base.chars().take(40).collect();
    let mut cand = format!("{base}.png");
    let mut n = 2;
    while used.contains(&cand) {
        cand = format!("{base}-{n}.png");
        n += 1;
    }
    used.insert(cand.clone());
    cand
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{nation_from_col, Deck};
    use crate::loader::{
        load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    };
    use std::io::BufReader;
    use std::path::PathBuf;

    const SAMPLE_CODE: &str = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;";

    fn load_all() -> OfficialData {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let cards = load_official_from_reader(BufReader::new(
            std::fs::File::open(root.join("官方导出_official/cards.jsonl")).expect("cards.jsonl"),
        ))
        .expect("解析 cards");
        let relations = load_relations_from_reader(BufReader::new(
            std::fs::File::open(root.join("官方导出_official/relations.jsonl")).expect("rels"),
        ))
        .expect("解析 relations");
        let hqs = load_hq_placeholders_from_reader(BufReader::new(
            std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).expect("hqs.json"),
        ))
        .expect("解析 hqs");
        OfficialData::build(cards, relations, hqs).expect("构建索引")
    }

    /// 实样「宇 宙 苏」→ 官方合规 Deck（苏联主 / 美国盟，39 张）。
    fn sample_deck(name: &str) -> Deck {
        let data = load_all();
        let p = crate::deckcode::parse_code(SAMPLE_CODE, &data);
        Deck {
            id: "d-test".to_owned(),
            name: name.to_owned(),
            mode: MODE_OFFICIAL.to_owned(),
            main_nation: p.main_nation.expect("主国"),
            ally_nation: p.ally_nation.expect("盟国"),
            hq_name: None,
            cards: p.cards.into_iter().collect(),
            cover_card_id: None,
            highlighted: false,
            main_cap: None,
            ally_cap: None,
            ally_gold_allowed: None,
            created_at: "2026-12-15T00:00:00+00:00".to_owned(),
            updated_at: "2026-12-15T00:00:00+00:00".to_owned(),
        }
    }

    #[test]
    fn pack_entry_ok_and_skip_reasons() {
        let data = load_all();
        let d = sample_deck("宇 宙 苏");
        let e = pack_entry(&d, &data).expect("官方卡组应可导出");
        assert_eq!(e.code, SAMPLE_CODE, "码往返逐字节一致");
        assert_eq!(e.main_nation, "苏联");
        assert_eq!(e.card_count, 39);

        // 显式 DIY → 「DIY 卡组」；官方模式塞未知码（内容违规）→ 「含 DIY 卡」。
        let mut diy = d.clone();
        diy.mode = crate::deck::MODE_DIY.to_owned();
        assert_eq!(pack_entry(&diy, &data).unwrap_err(), "DIY 卡组");

        let mut dirty = d;
        dirty.cards.insert("zz-not-a-card".to_owned(), 1);
        assert_eq!(pack_entry(&dirty, &data).unwrap_err(), "含 DIY 卡");
    }

    #[test]
    fn manifest_serde_roundtrip() {
        let m = manifest_new(
            2,
            vec![PackSkipped {
                name: Some("DIY 一套".to_owned()),
                reason: "DIY 卡组".to_owned(),
            }],
            "2026-12-15T00:00:00+00:00",
        );
        let s = serde_json::to_string(&m).expect("序列化");
        let back: PackManifest = serde_json::from_str(&s).expect("回读");
        assert_eq!(back, m);
        assert_eq!(back.kind, "decks");
    }

    #[test]
    fn parse_entries_guards() {
        assert!(parse_entries("{\"a\":1}").is_err(), "非数组应拒");
        let big = format!("[{}]", "1,".repeat(MAX_PACK_DECKS));
        assert!(parse_entries(&big).is_err(), "超 200 应拒");
        assert!(parse_entries("[]").is_ok());
    }

    #[test]
    fn pack_order_highlight_first_then_newest() {
        let mut a = sample_deck("a");
        let mut b = sample_deck("b");
        b.updated_at = "2026-12-16T00:00:00+00:00".to_owned();
        // b 更新更晚 → b 在前。
        assert_eq!(pack_order(&a, &b), Ordering::Greater);
        a.highlighted = true;
        // a 高亮 → a 提到最前（压过时间）。
        assert_eq!(pack_order(&a, &b), Ordering::Less);
    }

    #[test]
    fn plan_import_flow_and_diversion() {
        let data = load_all();
        let item = |v: serde_json::Value| vec![v];
        let ok = serde_json::json!({
            "name": "宇 宙 苏", "mode": "official", "code": SAMPLE_CODE, "highlighted": true
        });
        // 同名 → (2)；高亮 patch 生效；卡表 39 张。
        let plan = plan_import(&item(ok), &["宇 宙 苏".to_owned()], &data);
        assert!(plan.skipped.is_empty() && plan.errors.is_empty());
        assert_eq!(plan.inserts.len(), 1);
        assert_eq!(plan.inserts[0].name, "宇 宙 苏 (2)");
        assert!(plan.inserts[0].highlighted);
        assert_eq!(plan.inserts[0].total_count(), 39);
        assert_eq!(
            plan.inserts[0].main_nation,
            nation_from_col("苏联").unwrap()
        );

        // 分流：非对象 / 缺码 / DIY 码段 → skipped；坏码 → errors。
        let bad_items = vec![
            serde_json::json!(42),
            serde_json::json!({ "name": "没有码" }),
            serde_json::json!({ "name": "DIY 段", "code": "%%45|7Z8C;|DIY|zz" }),
            serde_json::json!({ "name": "坏码", "code": "%%99|nope" }),
        ];
        let plan = plan_import(&bad_items, &[], &data);
        assert_eq!(plan.skipped.len(), 3, "非对象/缺码/DIY 段 → skipped");
        assert_eq!(plan.errors.len(), 1, "坏码 → errors");
        assert!(plan.inserts.is_empty());
    }

    #[test]
    fn plan_import_rejects_rule_violations() {
        let data = load_all();
        // 同一码 40 次（同名上限 4）→ parse 过、can_add 拒 → errors 不入库。
        let four = "7Z".repeat(10);
        let code = format!("%%45|{four};{four};{four};{four}");
        let plan = plan_import(
            &[serde_json::json!({ "name": "超限", "code": code })],
            &[],
            &data,
        );
        assert!(plan.inserts.is_empty(), "违规条目必须整条拒绝");
        assert_eq!(plan.errors.len(), 1);
        assert!(plan.errors[0].reason.starts_with("内容不合规"));
    }

    #[test]
    fn plan_import_main_equals_ally_rejected() {
        let data = load_all();
        // 主=盟（4 4）：卡表里的苏卡会因国家资格被拒，任一原因都行——关键是不入库。
        let plan = plan_import(
            &[
                serde_json::json!({ "name": "主盟同国", "code": SAMPLE_CODE.replace("%%45", "%%44") }),
            ],
            &[],
            &data,
        );
        assert!(plan.inserts.is_empty());
        assert_eq!(plan.errors.len(), 1);
    }

    #[test]
    fn unique_name_appends_paren_number() {
        let mut taken = BTreeSet::from(["苏美卡组".to_owned()]);
        assert_eq!(unique_name("苏美卡组", &mut taken), "苏美卡组 (2)");
        assert_eq!(unique_name("苏美卡组", &mut taken), "苏美卡组 (3)");
        assert_eq!(unique_name("  ", &mut taken), "导入卡组", "空名回落");
        assert_eq!(unique_name("新名字", &mut taken), "新名字", "不冲突原样");
    }

    #[test]
    fn safe_image_name_strips_and_dedups() {
        let mut used = BTreeSet::new();
        assert_eq!(safe_image_name("宇/宙:苏?", &mut used), "宇宙苏.png");
        assert_eq!(safe_image_name("宇/宙:苏?", &mut used), "宇宙苏-2.png");
        let long = "名".repeat(50);
        assert_eq!(safe_image_name(&long, &mut used).chars().count(), 44); // 40 字 + ".png" 4 字符
        assert_eq!(safe_image_name("   ", &mut used), "deck.png");
    }
}
