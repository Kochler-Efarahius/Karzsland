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
    /// 快捷栏显示与否——P7 待定项（plan.md 待定区），默认 false 到 M10 开工前拍板。
    pub const QUICKBAR: &str = "quickbar";
    /// DIY 卡进卡组的上限——语义 M9 拍板（T30 留参数位），先给 0 = 未启用。
    pub const DIY_CAP: &str = "diy_cap";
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
    keys::QUICKBAR,
    keys::DIY_CAP,
    keys::SERVE_ENABLED,
    keys::FONT_PATH,
    keys::WINDOW_SIZE,
    keys::SHORTCUTS,
    keys::IMPORT_RESULT_POPUP,
];

/// 键 → 缺省 value_json 字面量（库/读取方缺失该行时用）。
pub fn default_value_json(key: &str) -> Option<&'static str> {
    Some(match key {
        keys::EXPORT_DEFAULT => "true",
        keys::CONFIRM_DELETE_DECK => "true",
        keys::CONFIRM_DELETE_CARD => "true",
        keys::CONFIRM_DELETE_BOARD => "true",
        keys::TOPBAR_STATS => "true",
        keys::QUICKBAR => "false",
        keys::DIY_CAP => "0",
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

/// 默认键位表（T15 步骤 5 原表；send_to_board 双键位 B / Ctrl+B）。
pub fn default_shortcuts() -> BTreeMap<String, Vec<String>> {
    serde_json::from_str(default_value_json(keys::SHORTCUTS).expect("内置字面量必合法"))
        .expect("内置键位表字面量必须是合法形状")
}

/// 校验键位表（任务卡：动作都认识、同一键位不重复）。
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
        keys::EXPORT_DEFAULT
        | keys::CONFIRM_DELETE_DECK
        | keys::CONFIRM_DELETE_CARD
        | keys::CONFIRM_DELETE_BOARD
        | keys::TOPBAR_STATS
        | keys::QUICKBAR
        | keys::SERVE_ENABLED
        | keys::IMPORT_RESULT_POPUP => serde_json::from_str::<bool>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是 bool")),
        keys::DIY_CAP => serde_json::from_str::<u8>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是 0–255 整数")),
        keys::FONT_PATH => serde_json::from_str::<Option<String>>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是字符串或 null")),
        keys::WINDOW_SIZE => serde_json::from_str::<Option<[u32; 2]>>(value_json)
            .map(|_| ())
            .map_err(|_| format!("{key} 必须是 [宽, 高] 或 null")),
        _ => Err(format!("未知设置键「{key}」")),
    }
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
    }

    #[test]
    fn value_validation() {
        assert!(validate_value(keys::EXPORT_DEFAULT, "true").is_ok());
        assert!(validate_value(keys::EXPORT_DEFAULT, "1").is_err());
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
    fn all_keys_have_defaults() {
        for k in ALL_KEYS {
            assert!(default_value_json(k).is_some(), "键 {k} 缺默认值");
        }
    }
}
