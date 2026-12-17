//! 设置键表 + 默认值 + 校验（T26 步骤 1）。纯数据零 IO（#27）。
//!
//! 存储 = `settings(key, value_json)` 每键一行、整键覆盖（§2.2）。本层定的是
//! 键的合法形状与缺省值；读取方（kz-store / M10 设置页）拿 value_json 自行反序列化。
//! 快捷键键位表为唯一事实源——kz-app `hotkeys::default_table` 由 [`default_shortcuts`]
//! 转换生成，T92 换键设置读写同一张表（决策 #43）。

use std::collections::BTreeMap;

/// 键名常量。设置页 M10 / 接口 T32 都引用同一组常量，不散字符串。
pub mod keys {
    pub const EXPORT_DEFAULT: &str = "export_default";
    pub const CONFIRM_DELETE_DECK: &str = "confirm_delete_deck";
    pub const CONFIRM_DELETE_CARD: &str = "confirm_delete_card";
    /// 删除白板前是否弹确认（T56 / 决策 #105：键先立默认开，设置 UI 随 M10——
    /// 同 #101⑤「UI 随 M10、键先立」惯例）。
    pub const CONFIRM_DELETE_BOARD: &str = "confirm_delete_board";
    pub const TOPBAR_STATS: &str = "topbar_stats";
    /// 快捷栏显示与否——P7 拍板 = 随旧版现行退役（决策 #114①），键留置不接 UI。
    pub const QUICKBAR: &str = "quickbar";
    /// DIY 卡进卡组的上限——语义 M9 拍板（T30 留参数位），先给 0 = 未启用。
    pub const DIY_CAP: &str = "diy_cap";
    /// 顶栏默认收起（M10/T82；默认 false）。
    pub const TOPBAR_COLLAPSED: &str = "topbar_collapsed";
    /// 精确数值输入：开 = DIY 数值滑杆带「数值框 + ± 步进」簇（旧版 base.js
    /// `kz.precise` 同义），关 = 只剩滑杆本体。默认开（旧版现行）。
    pub const PRECISE_INPUT: &str = "precise_input";
    /// 减少动效（产品 106 / 决策 #45）：开后位移与放大类动效直接到位，只留透明度。
    /// 默认关。消费闸 = kz-app `widgets::anim`（ctx data 旗标）。
    pub const REDUCE_MOTION: &str = "reduce_motion";
    /// 卡牌排列·列表形式（需求方 2026-12-10）：spread = 舒展（默认）/ compact = 紧凑。
    /// 消费端（卡牌库列表视图）挂账 T84+。
    pub const CARDS_LIST_FORM: &str = "cards_list_form";
    /// DIY 卡组上限三键（#114③，拆自样机「主题/强盟上限」错文 → 旧版真实语义）：
    /// 主国上限（默认 28）/ 盟国上限（默认 12）/ 盟国允许金卡（默认关）。
    pub const DIY_MAIN_CAP: &str = "diy_main_cap";
    pub const DIY_ALLY_CAP: &str = "diy_ally_cap";
    pub const DIY_ALLY_GOLD: &str = "diy_ally_gold";
    /// 无头接口开关（#21 默认关；GUI 设置页 M10 接线）。
    pub const SERVE_ENABLED: &str = "serve_enabled";
    /// 自定义字体路径；null = 内嵌子集。
    pub const FONT_PATH: &str = "font_path";
    /// 窗口尺寸；null = 程序默认（#55④ 钳制）。[宽, 高] 两元素数组。
    pub const WINDOW_SIZE: &str = "window_size";
    /// 键位表：动作 id → 键位字符串列表（见 [`crate::settings::default_shortcuts`]）。
    pub const SHORTCUTS: &str = "shortcuts";
    /// zip 导入后弹结果浮层与否（T51 / #101⑤「UI 随 M10、键先立」，默认开）。
    pub const IMPORT_RESULT_POPUP: &str = "import_result_popup";
}

/// 全部键名（读取方遍历缺省值用）。
pub const ALL_KEYS: &[&str] = &[
    keys::EXPORT_DEFAULT,
    keys::CONFIRM_DELETE_DECK,
    keys::CONFIRM_DELETE_CARD,
    keys::CONFIRM_DELETE_BOARD,
    keys::TOPBAR_STATS,
    keys::TOPBAR_COLLAPSED,
    keys::PRECISE_INPUT,
    keys::REDUCE_MOTION,
    keys::CARDS_LIST_FORM,
    keys::QUICKBAR,
    keys::DIY_CAP,
    keys::DIY_MAIN_CAP,
    keys::DIY_ALLY_CAP,
    keys::DIY_ALLY_GOLD,
    keys::SERVE_ENABLED,
    keys::FONT_PATH,
    keys::WINDOW_SIZE,
    keys::SHORTCUTS,
    keys::IMPORT_RESULT_POPUP,
];

/// TOPBAR_STATS 的合法成员（顶栏四统计；与旧版 live.js defs 同表）。
pub const TOPBAR_STAT_KEYS: [&str; 4] = ["cards", "diy", "decks", "boards"];

/// 卡组导出默认三档（产品 91 / 旧版 exportDefault：code|image|both）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExportDefault {
    /// 仅代码。
    Code,
    /// 仅图片。
    Image,
    /// 代码 + 图片。
    Both,
}

impl ExportDefault {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Image => "image",
            Self::Both => "both",
        }
    }
}

/// 卡牌排列·列表形式（需求方 2026-12-10，默认舒展）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardsListForm {
    /// 舒展。
    Spread,
    /// 紧凑。
    Compact,
}

impl CardsListForm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Spread => "spread",
            Self::Compact => "compact",
        }
    }
}

/// 键 → 缺省 value_json 字面量（库/读取方缺失该行时用）。
pub fn default_value_json(key: &str) -> Option<&'static str> {
    Some(match key {
        keys::EXPORT_DEFAULT => "\"code\"",
        keys::CONFIRM_DELETE_DECK => "true",
        keys::CONFIRM_DELETE_CARD => "true",
        keys::CONFIRM_DELETE_BOARD => "true",
        keys::TOPBAR_STATS => "[\"cards\",\"diy\"]",
        keys::TOPBAR_COLLAPSED => "false",
        keys::PRECISE_INPUT => "true",
        keys::REDUCE_MOTION => "false",
        keys::CARDS_LIST_FORM => "\"spread\"",
        keys::QUICKBAR => "false",
        keys::DIY_CAP => "0",
        keys::DIY_MAIN_CAP => "28",
        keys::DIY_ALLY_CAP => "12",
        keys::DIY_ALLY_GOLD => "false",
        keys::SERVE_ENABLED => "false",
        keys::FONT_PATH => "null",
        keys::WINDOW_SIZE => "null",
        keys::SHORTCUTS => {
            r#"{"focus_search":["Ctrl+S"],"open_settings":["Ctrl+Comma"],"new_deck":["N"],"send_to_board":["B","Ctrl+B"],"new_note":["W"],"close_overlay":["Esc"],"delete_deck":["Delete"]}"#
        }
        keys::IMPORT_RESULT_POPUP => "true",
        _ => return None,
    })
}

/// 快捷键动作 id 白名单（= kz-app `hotkeys::Action` 的 id 集，T15 默认表口径）。
pub const SHORTCUT_ACTIONS: &[&str] = &[
    "focus_search",
    "open_settings",
    "new_deck",
    "send_to_board",
    "new_note",
    "close_overlay",
    "delete_deck",
];

/// 快捷键保留键（决策 #45）：Tab、Enter、方向键、空格——录入器直接拒绝，
/// 写侧 [`validate_shortcuts`] 兜底同表。字符串口径 = kz-app 键名表（裸键，
/// 不含修饰键前缀；「Ctrl+Tab」类组合不在保留之列）。
pub const RESERVED_SHORTCUT_KEYS: &[&str] =
    &["Tab", "Enter", "Space", "Up", "Down", "Left", "Right"];

/// 默认键位表（T15 步骤 5 原表；send_to_board 双键位 B / Ctrl+B）。
pub fn default_shortcuts() -> BTreeMap<String, Vec<String>> {
    serde_json::from_str(default_value_json(keys::SHORTCUTS).expect("内置字面量必合法"))
        .expect("内置键位表字面量必须是合法形状")
}

/// 校验键位表（任务卡：动作都认识、同一键位不重复；T92 起保留键也拒——决策 #45）。
pub fn validate_shortcuts(map: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for (action, hotkeys) in map {
        if !SHORTCUT_ACTIONS.contains(&action.as_str()) {
            return Err(format!("未知快捷键动作「{action}」"));
        }
        if hotkeys.is_empty() {
            return Err(format!("动作「{action}」键位表为空"));
        }
        for hk in hotkeys {
            if hk.trim().is_empty() {
                return Err(format!("动作「{action}」有空键位"));
            }
            if RESERVED_SHORTCUT_KEYS
                .iter()
                .any(|r| r.eq_ignore_ascii_case(hk.trim()))
            {
                return Err(format!(
                    "键位「{hk}」是保留键（Tab / Enter / 方向键 / 空格）"
                ));
            }
            let dup = seen.iter().find(|s| s.eq_ignore_ascii_case(hk));
            if let Some(prev) = dup {
                return Err(format!("键位「{hk}」重复（{prev} 已占用）"));
            }
            seen.push(hk);
        }
    }
    Ok(())
}

/// 写入前校验单个键的 value_json 形状（整键覆盖入口统一过此关）。
pub fn validate_value(key: &str, value_json: &str) -> Result<(), String> {
    match key {
        keys::SHORTCUTS => {
            let map: BTreeMap<String, Vec<String>> = serde_json::from_str(value_json)
                .map_err(|e| format!("shortcuts 不是「动作 → 键位列表」对象：{e}"))?;
            validate_shortcuts(&map)
        }
        keys::CARDS_LIST_FORM => serde_json::from_str::<String>(value_json)
            .ok()
            .filter(|s| matches!(s.as_str(), "spread" | "compact"))
            .map(|_| ())
            .ok_or_else(|| format!("{key} 必须是 \"spread\" 或 \"compact\"")),
        keys::EXPORT_DEFAULT => serde_json::from_str::<String>(value_json)
            .ok()
            .filter(|s| matches!(s.as_str(), "code" | "image" | "both"))
            .map(|_| ())
            .ok_or_else(|| format!("{key} 必须是 \"code\" / \"image\" / \"both\"")),
        keys::TOPBAR_STATS => {
            let list: Vec<String> =
                serde_json::from_str(value_json).map_err(|_| format!("{key} 必须是字符串数组"))?;
            let mut seen: Vec<&str> = Vec::new();
            for s in &list {
                if !TOPBAR_STAT_KEYS.contains(&s.as_str()) {
                    return Err(format!(
                        "{key} 含未知项「{s}」（合法：{}）",
                        TOPBAR_STAT_KEYS.join(", ")
                    ));
                }
                let dup = seen.iter().find(|seen| **seen == s.as_str());
                if dup.is_some() {
                    return Err(format!("{key} 含重复项「{s}」"));
                }
                seen.push(s.as_str());
            }
            Ok(())
        }
        keys::CONFIRM_DELETE_DECK
        | keys::CONFIRM_DELETE_CARD
        | keys::CONFIRM_DELETE_BOARD
        | keys::TOPBAR_COLLAPSED
        | keys::PRECISE_INPUT
        | keys::REDUCE_MOTION
        | keys::DIY_ALLY_GOLD
        | keys::QUICKBAR
        | keys::SERVE_ENABLED
        | keys::IMPORT_RESULT_POPUP => serde_json::from_str::<bool>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是 bool")),
        keys::DIY_CAP | keys::DIY_MAIN_CAP | keys::DIY_ALLY_CAP => {
            serde_json::from_str::<u8>(value_json)
                .map(|_| ())
                .map_err(|_| format!("{key} 必须是 0–255 整数"))
        }
        keys::FONT_PATH => serde_json::from_str::<Option<String>>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是字符串或 null")),
        keys::WINDOW_SIZE => serde_json::from_str::<Option<[u32; 2]>>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是 [宽, 高] 或 null")),
        _ => Err(format!("未知设置键「{key}」")),
    }
}

// ─────────────────────────── 读取侧容错解析（T82） ───────────────────────────
//
// settings 表是整键覆盖、无迁移（M10 拍板）：旧行可能与新默认形状不符
// （如 TOPBAR_STATS 存着旧单 bool "true"）。读取方一律走这些纯函数——
// 解析失败 / 成员越界回落默认值，不让坏行把界面打死。

/// TOPBAR_STATS 读侧：缺行 / 非 JSON 数组 / 全未知成员坏行 → 默认 `["cards","diy"]`
/// （旧版现行）；未知成员逐个剔除；**空数组 = 全不显示，原样返回空**
/// （需求方拍板「允许全隐藏」，写侧 [`validate_value`] 同口径）。
pub fn topbar_stats_or(raw: Option<&str>) -> Vec<&'static str> {
    let Some(list) = raw.and_then(|s| serde_json::from_str::<Vec<String>>(s).ok()) else {
        return vec!["cards", "diy"];
    };
    // 去重保序（校验层已拒重写，这里兜底旧坏行）。
    let mut seen: Vec<&'static str> = Vec::new();
    for x in &list {
        if let Some(k) = TOPBAR_STAT_KEYS.iter().find(|k| **k == x.as_str()).copied() {
            if !seen.contains(&k) {
                seen.push(k);
            }
        }
    }
    if seen.is_empty() && !list.is_empty() {
        return vec!["cards", "diy"]; // 原非空但全未知成员 = 坏行，不让坏行把界面打死
    }
    seen
}

/// EXPORT_DEFAULT 读侧：失败 → [`ExportDefault::Code`]（旧版现行默认档）。
pub fn export_default_or(raw: Option<&str>) -> ExportDefault {
    raw.and_then(|s| serde_json::from_str::<String>(s).ok())
        .and_then(|s| match s.as_str() {
            "code" => Some(ExportDefault::Code),
            "image" => Some(ExportDefault::Image),
            "both" => Some(ExportDefault::Both),
            _ => None,
        })
        .unwrap_or(ExportDefault::Code)
}

/// CARDS_LIST_FORM 读侧：失败 → [`CardsListForm::Spread`]（默认舒展）。
pub fn cards_list_form_or(raw: Option<&str>) -> CardsListForm {
    raw.and_then(|s| serde_json::from_str::<String>(s).ok())
        .and_then(|s| match s.as_str() {
            "spread" => Some(CardsListForm::Spread),
            "compact" => Some(CardsListForm::Compact),
            _ => None,
        })
        .unwrap_or(CardsListForm::Spread)
}

/// SHORTCUTS 读侧（T92）：失败 / 未知动作 / 空键位 / 保留键逐条剔除，
/// 剔完全空或缺行 → 默认表。启动装配与设置页 reload 共用（写侧容错无迁移同纪律）。
pub fn shortcuts_or(raw: Option<&str>) -> BTreeMap<String, Vec<String>> {
    let parsed: Option<BTreeMap<String, Vec<String>>> =
        raw.and_then(|s| serde_json::from_str(s).ok());
    match parsed {
        Some(map) => {
            let filtered: BTreeMap<String, Vec<String>> = map
                .into_iter()
                .filter(|(action, _)| SHORTCUT_ACTIONS.contains(&action.as_str()))
                .map(|(action, hotkeys)| {
                    (
                        action,
                        hotkeys
                            .into_iter()
                            .filter(|hk| {
                                !hk.trim().is_empty()
                                    && !RESERVED_SHORTCUT_KEYS
                                        .iter()
                                        .any(|r| r.eq_ignore_ascii_case(hk.trim()))
                            })
                            .collect::<Vec<_>>(),
                    )
                })
                .filter(|(_, hotkeys)| !hotkeys.is_empty())
                .collect();
            if filtered.is_empty() {
                default_shortcuts()
            } else {
                filtered
            }
        }
        None => default_shortcuts(),
    }
}

/// bool 键读侧：失败（坏形状 / 缺行 None）→ 调用方给的默认值。
pub fn bool_or(raw: Option<&str>, default: bool) -> bool {
    raw.and_then(|s| serde_json::from_str::<bool>(s).ok())
        .unwrap_or(default)
}

/// u8 键读侧：失败 → 调用方给的默认值。
pub fn u8_or(raw: Option<&str>, default: u8) -> u8 {
    raw.and_then(|s| serde_json::from_str::<u8>(s).ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_table_shape() {
        let d = default_shortcuts();
        assert_eq!(d.len(), SHORTCUT_ACTIONS.len());
        // T15 口径：send_to_board 双键位
        assert_eq!(d["send_to_board"], vec!["B", "Ctrl+B"]);
        assert_eq!(d["focus_search"], vec!["Ctrl+S"]);
        assert!(validate_shortcuts(&d).is_ok(), "默认表必须自洽");
    }

    #[test]
    fn shortcuts_validation() {
        let mut m = default_shortcuts();
        m.insert("bad_action".into(), vec!["X".into()]);
        assert!(validate_shortcuts(&m).is_err(), "未知动作必须报错");

        let mut m = default_shortcuts();
        m.insert("new_deck".into(), vec!["B".into()]); // 与 send_to_board 撞键位
        assert!(validate_shortcuts(&m).is_err(), "键位重复必须报错");

        let mut m = default_shortcuts();
        m.get_mut("new_deck").unwrap().clear();
        assert!(validate_shortcuts(&m).is_err(), "空键位表必须报错");

        // 保留键（T92 / 决策 #45）：裸 Tab/Enter/方向键/空格必拒，组合键不在保留之列。
        for reserved in ["Tab", "Enter", "Space", "Up", "Down", "Left", "Right"] {
            let mut m = default_shortcuts();
            m.insert("new_deck".into(), vec![reserved.to_owned()]);
            assert!(
                validate_shortcuts(&m).is_err(),
                "保留键 {reserved} 必须报错"
            );
        }
        let mut m = default_shortcuts();
        m.insert("new_deck".into(), vec!["Ctrl+Tab".into()]);
        assert!(validate_shortcuts(&m).is_ok(), "修饰组合不在保留键之列");
    }

    #[test]
    fn shortcuts_or_fault_tolerant() {
        // 缺行 / 坏 JSON → 默认表。
        assert_eq!(shortcuts_or(None), default_shortcuts());
        assert_eq!(shortcuts_or(Some("not json")), default_shortcuts());
        // 空表（形状合法但全空）→ 默认表。
        assert_eq!(shortcuts_or(Some("{}")), default_shortcuts());
        // 未知动作 / 保留键 / 空键位逐条剔除，好条目保留。
        let raw = r#"{"focus_search":["Tab"],"bad_action":["X"],"new_deck":["P"],
            "send_to_board":[],"close_overlay":["Esc"]}"#;
        let got = shortcuts_or(Some(raw));
        assert_eq!(got.len(), 2, "坏条目剔除后剩两条，实得 {got:?}");
        assert_eq!(got["new_deck"], vec!["P"]);
        assert_eq!(got["close_overlay"], vec!["Esc"]);
        // 保留键混在多条里只剔该条。
        let raw = r#"{"new_deck":["Tab","P"]}"#;
        assert_eq!(shortcuts_or(Some(raw))["new_deck"], vec!["P"]);
    }

    #[test]
    fn value_validation() {
        assert!(validate_value(keys::EXPORT_DEFAULT, "\"code\"").is_ok());
        assert!(validate_value(keys::EXPORT_DEFAULT, "\"image\"").is_ok());
        assert!(validate_value(keys::EXPORT_DEFAULT, "\"both\"").is_ok());
        assert!(validate_value(keys::EXPORT_DEFAULT, "true").is_err()); // 旧 bool 形状作废
        assert!(validate_value(keys::TOPBAR_STATS, "[\"cards\",\"diy\"]").is_ok());
        assert!(validate_value(keys::TOPBAR_STATS, "[]").is_ok()); // 空数组 = 全不显示，合法
        assert!(validate_value(keys::TOPBAR_STATS, "[\"cards\",\"decks\"]").is_ok());
        assert!(validate_value(keys::TOPBAR_STATS, "true").is_err()); // 旧单 bool 形状作废
        assert!(validate_value(keys::TOPBAR_STATS, "[\"cards\",\"bogus\"]").is_err());
        assert!(validate_value(keys::TOPBAR_STATS, "[\"cards\",\"cards\"]").is_err()); // 重复项
        assert!(validate_value(keys::TOPBAR_COLLAPSED, "false").is_ok());
        assert!(validate_value(keys::PRECISE_INPUT, "true").is_ok());
        assert!(validate_value(keys::REDUCE_MOTION, "false").is_ok());
        assert!(validate_value(keys::CARDS_LIST_FORM, "\"spread\"").is_ok());
        assert!(validate_value(keys::CARDS_LIST_FORM, "\"compact\"").is_ok());
        assert!(validate_value(keys::CARDS_LIST_FORM, "\"wide\"").is_err());
        assert!(validate_value(keys::DIY_MAIN_CAP, "28").is_ok());
        assert!(validate_value(keys::DIY_ALLY_CAP, "12").is_ok());
        assert!(validate_value(keys::DIY_ALLY_CAP, "-1").is_err());
        assert!(validate_value(keys::DIY_ALLY_CAP, "256").is_err());
        assert!(validate_value(keys::DIY_ALLY_GOLD, "false").is_ok());
        assert!(validate_value(keys::DIY_CAP, "3").is_ok());
        assert!(validate_value(keys::DIY_CAP, "99999").is_err());
        assert!(validate_value(keys::FONT_PATH, "null").is_ok());
        assert!(validate_value(keys::FONT_PATH, "C:/字体.ttf").is_err()); // 裸串非法
        assert!(validate_value(keys::WINDOW_SIZE, "[1280,824]").is_ok());
        assert!(validate_value(keys::WINDOW_SIZE, "[1280]").is_err());
        assert!(validate_value(keys::SHORTCUTS, "{}").is_ok()); // 空表=合法形状（动作为空由 UI 把关）
        assert!(validate_value("no_such_key", "1").is_err());
    }

    #[test]
    fn fault_tolerant_reads() {
        // 旧行 / 坏行回落默认值（M10 拍板：读容错，不迁移）。
        assert_eq!(topbar_stats_or(Some("true")), vec!["cards", "diy"]);
        assert_eq!(
            topbar_stats_or(Some("[\"decks\",\"cards\"]")),
            vec!["decks", "cards"]
        );
        // 全未知成员 = 坏行 → 默认（空数组除外，见 topbar_stats_all_hidden_stays_empty）。
        assert_eq!(topbar_stats_or(Some("[\"bogus\"]")), vec!["cards", "diy"]);
        assert_eq!(topbar_stats_or(None), vec!["cards", "diy"]);
        assert_eq!(export_default_or(Some("\"image\"")), ExportDefault::Image);
        assert_eq!(export_default_or(Some("true")), ExportDefault::Code);
        assert_eq!(export_default_or(None), ExportDefault::Code);
        assert_eq!(
            cards_list_form_or(Some("\"compact\"")),
            CardsListForm::Compact
        );
        assert_eq!(cards_list_form_or(None), CardsListForm::Spread);
        assert!(bool_or(Some("true"), false));
        assert!(!bool_or(Some("\"x\""), false));
        assert!(bool_or(None, true));
        assert_eq!(u8_or(Some("12"), 28), 12);
        assert_eq!(u8_or(Some("\"x\""), 28), 28);
        assert_eq!(u8_or(None, 12), 12);
        // 默认值本身可过校验（ALL_KEYS 遍历口径的形状面）。
        for k in ALL_KEYS {
            let d = default_value_json(k).unwrap();
            assert!(validate_value(k, d).is_ok(), "键 {k} 默认值必须自洽：{d}");
        }
    }

    /// A3 F5（需求方拍板「允许全隐藏」）：存档空数组 = 全不显示，读侧原样返回空，
    /// 不再回落默认两项；回落只发生在缺行 / 非 JSON 数组 / 全未知成员坏行。
    #[test]
    fn topbar_stats_all_hidden_stays_empty() {
        assert_eq!(topbar_stats_or(Some("[]")), Vec::<&str>::new());
        assert_eq!(topbar_stats_or(None), vec!["cards", "diy"]);
        assert_eq!(topbar_stats_or(Some("not json")), vec!["cards", "diy"]);
        // 部分未知成员：剔坏留好（既有容错不变）。
        assert_eq!(
            topbar_stats_or(Some("[\"cards\",\"bogus\"]")),
            vec!["cards"]
        );
    }

    #[test]
    fn all_keys_have_defaults() {
        for k in ALL_KEYS {
            assert!(default_value_json(k).is_some(), "键 {k} 缺默认值");
        }
    }
}
