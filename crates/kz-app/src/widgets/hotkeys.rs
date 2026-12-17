//! 快捷键框架（T15 步骤 5）：动作 → 键位查表分发。T92：键位表接设置（决策 #43），
//! 支持 Ctrl/Shift/Alt 组合的存取、显示与录制（kz-core 键位表是唯一事实源）。

use std::collections::BTreeMap;

use egui::{Context, Event, Key};

/// 全程序动作。默认表之外的动作用法：加枚举值 + 表项即可，分发不变。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Ctrl+S：焦点进顶栏搜索框（T91 接内容；原 Ctrl+K，需求方 2026-12-09 改键）。
    FocusSearch,
    /// Ctrl+,：跳设置页。
    OpenSettings,
    /// N：新建卡组（T28 前提示「后续里程碑接入」）。
    NewDeck,
    /// B / Ctrl+B：送入白板（占位，T53 起）。
    SendToBoard,
    /// W：白板内新建便签（占位，T53 起）。
    NewNote,
    /// Esc：关闭浮层 / 详情面板。
    CloseOverlay,
    /// Delete：删除选中的卡组（T29；二次确认随 confirmDeleteDeck 设置）。
    DeleteDeck,
}

/// 设置页表格行序（G10：搜索 / 设置 / 新建卡组 / 送入白板 / 新建便签 / 关闭浮层 /
/// 删除卡组——第 7 行是 kz-core 键位表实有动作，决策 #115② 过目通过）。
pub const ALL_ACTIONS: [Action; 7] = [
    Action::FocusSearch,
    Action::OpenSettings,
    Action::NewDeck,
    Action::SendToBoard,
    Action::NewNote,
    Action::CloseOverlay,
    Action::DeleteDeck,
];

/// 一条键位 = 主键 + 修饰键（Ctrl/Shift/Alt；T92 起支持双修饰如 Ctrl+Shift+B）。
/// 纯单键在文本输入聚焦时不触发；带 Ctrl/Alt 的组合视为刻意输入照常触发。
#[derive(Clone, Copy)]
pub struct Hotkey {
    pub action: Action,
    pub key: Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Action {
    /// 设置存储 id（kz-core `SHORTCUT_ACTIONS` 白名单口径，T26）。
    pub fn id(self) -> &'static str {
        match self {
            Action::FocusSearch => "focus_search",
            Action::OpenSettings => "open_settings",
            Action::NewDeck => "new_deck",
            Action::SendToBoard => "send_to_board",
            Action::NewNote => "new_note",
            Action::CloseOverlay => "close_overlay",
            Action::DeleteDeck => "delete_deck",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Some(match id {
            "focus_search" => Action::FocusSearch,
            "open_settings" => Action::OpenSettings,
            "new_deck" => Action::NewDeck,
            "send_to_board" => Action::SendToBoard,
            "new_note" => Action::NewNote,
            "close_overlay" => Action::CloseOverlay,
            "delete_deck" => Action::DeleteDeck,
            _ => return None,
        })
    }

    /// 设置页表格与提示用的中文名（决策 #43「中文操作名称」；冲突提示「已用于：X」同源）。
    pub fn zh_name(self) -> &'static str {
        match self {
            Action::FocusSearch => "搜索",
            Action::OpenSettings => "设置",
            Action::NewDeck => "新建卡组",
            Action::SendToBoard => "送入白板",
            Action::NewNote => "新建便签",
            Action::CloseOverlay => "关闭浮层",
            Action::DeleteDeck => "删除卡组",
        }
    }
}

/// egui 主键 → 存储键名（kz-core 键位表字符串口径；本表与 [`key_from_name`]
/// 互为镜像，改一边必须同步另一边——单测 `label_roundtrip` 锁死）。
fn key_to_name(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Escape => "Esc",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Space => "Space",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::Delete => "Delete",
        Key::Insert => "Insert",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Backspace => "Backspace",
        Key::Comma => "Comma",
        Key::Period => "Period",
        Key::Slash => "Slash",
        Key::Backslash => "Backslash",
        Key::Semicolon => "Semicolon",
        Key::Quote => "Quote",
        Key::Backtick => "Backtick",
        Key::Minus => "Minus",
        Key::Equals => "Equals",
        Key::OpenBracket => "OpenBracket",
        Key::CloseBracket => "CloseBracket",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        _ => return None,
    })
}

/// 存储键名 → egui 主键（唯一转换点：默认表、用户表、录制回显都走这里）。
fn key_from_name(name: &str) -> Option<Key> {
    Some(match name {
        "Esc" => Key::Escape,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Space" => Key::Space,
        "Up" => Key::ArrowUp,
        "Down" => Key::ArrowDown,
        "Left" => Key::ArrowLeft,
        "Right" => Key::ArrowRight,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "Comma" => Key::Comma,
        "Period" => Key::Period,
        "Slash" => Key::Slash,
        "Backslash" => Key::Backslash,
        "Semicolon" => Key::Semicolon,
        "Quote" => Key::Quote,
        "Backtick" => Key::Backtick,
        "Minus" => Key::Minus,
        "Equals" => Key::Equals,
        "OpenBracket" => Key::OpenBracket,
        "CloseBracket" => Key::CloseBracket,
        "A" => Key::A,
        "B" => Key::B,
        "C" => Key::C,
        "D" => Key::D,
        "E" => Key::E,
        "F" => Key::F,
        "G" => Key::G,
        "H" => Key::H,
        "I" => Key::I,
        "J" => Key::J,
        "K" => Key::K,
        "L" => Key::L,
        "M" => Key::M,
        "N" => Key::N,
        "O" => Key::O,
        "P" => Key::P,
        "Q" => Key::Q,
        "R" => Key::R,
        "S" => Key::S,
        "T" => Key::T,
        "U" => Key::U,
        "V" => Key::V,
        "W" => Key::W,
        "X" => Key::X,
        "Y" => Key::Y,
        "Z" => Key::Z,
        "0" => Key::Num0,
        "1" => Key::Num1,
        "2" => Key::Num2,
        "3" => Key::Num3,
        "4" => Key::Num4,
        "5" => Key::Num5,
        "6" => Key::Num6,
        "7" => Key::Num7,
        "8" => Key::Num8,
        "9" => Key::Num9,
        "F1" => Key::F1,
        "F2" => Key::F2,
        "F3" => Key::F3,
        "F4" => Key::F4,
        "F5" => Key::F5,
        "F6" => Key::F6,
        "F7" => Key::F7,
        "F8" => Key::F8,
        "F9" => Key::F9,
        "F10" => Key::F10,
        "F11" => Key::F11,
        "F12" => Key::F12,
        _ => return None,
    })
}

/// 纯修饰键（egui 只发物理 Key 事件，按下 Ctrl 本身也是一条 Event::Key）——
/// 录制态要忽略它们，等真正的组合主键。
pub fn is_modifier_key(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
            | Key::CapsLock
            | Key::NumLock
            | Key::ScrollLock
    )
}

/// 修饰键 → 键位字符串前缀（显示与存储同一顺序：Ctrl → Shift → Alt，决策 #45）。
fn mods_prefix(ctrl: bool, shift: bool, alt: bool) -> String {
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+");
    }
    if shift {
        s.push_str("Shift+");
    }
    if alt {
        s.push_str("Alt+");
    }
    s
}

/// 组合成一条键位字符串（存储格式）：`Ctrl+Shift+B`、单键直名如 `Esc`。
pub fn format_label(ctrl: bool, shift: bool, alt: bool, key: Key) -> Option<String> {
    Some(format!(
        "{}{}",
        mods_prefix(ctrl, shift, alt),
        key_to_name(key)?
    ))
}

/// 键位字符串 → (egui 主键, Ctrl, Shift, Alt)。修饰前缀按任意顺序剥离
/// （存储统一 Ctrl→Shift→Alt，容忍手改行）；主键名查 [`key_from_name`]。
fn key_from_label_full(label: &str) -> Option<(Key, bool, bool, bool)> {
    let mut rest = label.trim();
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            shift = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            alt = true;
            rest = r;
        } else {
            break;
        }
    }
    let key = key_from_name(rest)?;
    Some((key, ctrl, shift, alt))
}

/// 键位字符串 → 界面显示（T92 步骤 7 统一口径）：修饰序 Ctrl→Shift→Alt、`+` 连接，
/// 标点键名换字符字面（Comma → `,` 等），单键直显如 `Esc`。未知键名原样透出。
pub fn display_label(label: &str) -> String {
    let (key, ctrl, shift, alt) = match key_from_label_full(label) {
        Some(x) => x,
        // 不在键名表里的手改行：原样显示，不让界面出空白。
        None => return label.to_owned(),
    };
    let glyph = match key {
        Key::Comma => ",",
        Key::Period => ".",
        Key::Slash => "/",
        Key::Backslash => "\\",
        Key::Semicolon => ";",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::Minus => "-",
        Key::Equals => "=",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        other => {
            return format!(
                "{}{}",
                mods_prefix(ctrl, shift, alt),
                key_to_name(other).unwrap_or("?")
            )
        }
    };
    format!("{}{}", mods_prefix(ctrl, shift, alt), glyph)
}

impl Hotkey {
    /// 存储格式键位串（与 kz-core 键位表同形，写回与显示共用）。
    pub fn label(&self) -> String {
        format!(
            "{}{}",
            mods_prefix(self.ctrl, self.shift, self.alt),
            key_to_name(self.key).unwrap_or("?")
        )
    }

    /// 界面显示格式（`Ctrl+K` / `Ctrl+Shift+B` / `Esc`；标点换字符字面）。
    pub fn display(&self) -> String {
        display_label(&self.label())
    }
}

/// kz-core 键位表（动作 id → 键位串列表）→ 分发用 Hotkey 表。
/// 无法转换的键位串丢弃（读侧容错；T29 实测过静默丢条的问题，单测锁默认表全量）。
pub fn table_from_map(map: &BTreeMap<String, Vec<String>>) -> Vec<Hotkey> {
    let mut table = Vec::new();
    for (action_id, labels) in map {
        let Some(action) = Action::from_id(action_id) else {
            continue;
        };
        for label in labels {
            if let Some((key, ctrl, shift, alt)) = key_from_label_full(label) {
                table.push(Hotkey {
                    action,
                    key,
                    ctrl,
                    shift,
                    alt,
                });
            }
        }
    }
    table
}

/// 默认键位表（T15 口径）——**唯一事实源在 kz-core `default_shortcuts`**（T26 起），
/// 本函数只做字符串 → egui::Key 转换。
pub fn default_table() -> Vec<Hotkey> {
    table_from_map(&kz_core::default_shortcuts())
}

/// 设置键 SHORTCUTS 原始 JSON → 分发表。坏行 / 全空容错回落默认（kz-core
/// `shortcuts_or` 读侧同纪律）；启动装配（build）与改键即时生效（app.rs）共用。
pub fn table_from_json(raw: &str) -> Vec<Hotkey> {
    let map = kz_core::settings::shortcuts_or(Some(raw));
    let table = table_from_map(&map);
    if table.is_empty() {
        // 键名全不认识（极端手改行）：回落默认，不让全局快捷键整表哑掉。
        default_table()
    } else {
        table
    }
}

/// 扫描本帧按键事件，命中查表返回动作（同帧多命中取第一条）。
/// 单键（无 Ctrl/Alt）在文本输入聚焦时不触发；组合键视为刻意输入照常命中。
pub fn poll(ctx: &Context, table: &[Hotkey]) -> Option<Action> {
    let text_focused = ctx.egui_wants_keyboard_input();
    ctx.input(|i| {
        for e in &i.events {
            if let Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = e
            {
                for hk in table {
                    let combo = hk.ctrl || hk.alt;
                    if hk.key == *key
                        && hk.ctrl == modifiers.ctrl
                        && hk.shift == modifiers.shift
                        && hk.alt == modifiers.alt
                        && (combo || !text_focused)
                    {
                        return Some(hk.action);
                    }
                }
            }
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    /// kz-core 默认表 ↔ 本转换层闭环：每条键位（send_to_board 双键、delete_deck）
    /// 全数还原。条数按 kz-core 表实算——转换层缺某条键名时会 `return None` 静默丢条
    /// （T29 实测抓到过：Delete 没映射，按了没反应），这里不许丢。
    #[test]
    fn default_table_from_core() {
        let t = default_table();
        let want: usize = kz_core::default_shortcuts().values().map(Vec::len).sum();
        assert_eq!(t.len(), want, "kz-core 默认表有条目没转换出来");
        let has = |a: Action, key: Key, ctrl: bool| {
            t.iter()
                .any(|h| h.action == a && h.key == key && h.ctrl == ctrl && !h.shift && !h.alt)
        };
        assert!(has(Action::FocusSearch, Key::S, true));
        assert!(has(Action::OpenSettings, Key::Comma, true));
        assert!(has(Action::NewDeck, Key::N, false));
        assert!(has(Action::SendToBoard, Key::B, false));
        assert!(has(Action::SendToBoard, Key::B, true));
        assert!(has(Action::NewNote, Key::W, false));
        assert!(has(Action::CloseOverlay, Key::Escape, false));
        assert!(has(Action::DeleteDeck, Key::Delete, false));
        // id 双向可回 + 中文名齐全（G10 七行）。
        for a in ALL_ACTIONS {
            assert_eq!(Action::from_id(a.id()), Some(a));
            assert!(!a.zh_name().is_empty());
        }
    }

    /// 键名表镜像闭环：每个可转换主键 name → key → name 不变形（改一边漏一边在此炸）。
    #[test]
    fn label_roundtrip() {
        for key in [
            Key::Escape,
            Key::Enter,
            Key::Tab,
            Key::Space,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Delete,
            Key::Insert,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Backspace,
            Key::Comma,
            Key::Period,
            Key::Slash,
            Key::Backslash,
            Key::Semicolon,
            Key::Quote,
            Key::Backtick,
            Key::Minus,
            Key::Equals,
            Key::OpenBracket,
            Key::CloseBracket,
            Key::A,
            Key::B,
            Key::C,
            Key::D,
            Key::E,
            Key::F,
            Key::G,
            Key::H,
            Key::I,
            Key::J,
            Key::K,
            Key::L,
            Key::M,
            Key::N,
            Key::O,
            Key::P,
            Key::Q,
            Key::R,
            Key::S,
            Key::T,
            Key::U,
            Key::V,
            Key::W,
            Key::X,
            Key::Y,
            Key::Z,
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
            Key::F12,
        ] {
            let name = key_to_name(key).unwrap_or_else(|| panic!("{key:?} 没有键名"));
            assert_eq!(key_from_name(name), Some(key), "键名 {name} 回不去 {key:?}");
        }
    }

    /// Ctrl+Shift+B 类双修饰（任务卡 T92 步骤 7）：解析、组装、显示三口径一致。
    #[test]
    fn shift_combo_parse_format_display() {
        // 解析：修饰前缀全剥出，主键照常。
        let (key, ctrl, shift, alt) =
            key_from_label_full("Ctrl+Shift+B").expect("双修饰必须可解析");
        assert_eq!(key, Key::B);
        assert!(ctrl && shift && !alt);
        // 修饰任意顺序也吃（手改行容错）。
        let (k2, c2, s2, a2) = key_from_label_full("Alt+Shift+Ctrl+F5").expect("乱序必须可解析");
        assert_eq!((k2, c2, s2, a2), (Key::F5, true, true, true));
        // 组装：顺序统一 Ctrl→Shift→Alt。
        assert_eq!(
            format_label(true, true, false, Key::B).as_deref(),
            Some("Ctrl+Shift+B")
        );
        assert_eq!(
            format_label(false, false, false, Key::Escape).as_deref(),
            Some("Esc")
        );
        // 显示：单键直显 / 组合 + 连接 / 标点换字符字面。
        assert_eq!(display_label("Ctrl+Shift+B"), "Ctrl+Shift+B");
        assert_eq!(display_label("Esc"), "Esc");
        assert_eq!(display_label("Ctrl+Comma"), "Ctrl+,");
        assert_eq!(display_label("Alt+Slash"), "Alt+/");
        // 未知手改行原样透出（不出空白）。
        assert_eq!(display_label("Foo+Bar"), "Foo+Bar");
        // Hotkey::label() ↔ 解析闭环（写回链路：设置页存串 → 重启读回）。
        let hk = Hotkey {
            action: Action::NewDeck,
            key: Key::B,
            ctrl: true,
            shift: true,
            alt: false,
        };
        assert_eq!(hk.label(), "Ctrl+Shift+B");
        assert_eq!(hk.display(), "Ctrl+Shift+B");
        assert_eq!(
            key_from_label_full(&hk.label()),
            Some((Key::B, true, true, false))
        );
    }

    /// poll 修饰键精确匹配（T92）：Shift/Alt 参与比对，不再只看 Ctrl。
    /// （文本聚焦守卫「单键不触发」由 T91 焦点纪律的 kittest 侧实测覆盖，此处
    /// 无 widget 场景恒 `text_focused=false`，测不到该分支。）
    #[test]
    fn poll_matches_modifiers_exactly() {
        let ctx = Context::default();
        let key_event = |key: Key, mods: Modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        };
        // 单帧辅助：喂按下+松开 → poll → 收帧（TexturesDelta 显式清空——无后端
        // 消费，裸 Context 析构会踩 epaint debug 断言；松开是给 egui keys_down
        // 收账，否则下一帧同键按下被判 repeat，poll 的 `repeat:false` 会滤掉）。
        let frame = |table: &[Hotkey], key: Key, mods: Modifiers| -> Option<Action> {
            let raw = egui::RawInput {
                events: vec![
                    key_event(key, mods),
                    Event::Key {
                        key,
                        physical_key: None,
                        pressed: false,
                        repeat: false,
                        modifiers: mods,
                    },
                ],
                ..egui::RawInput::default()
            };
            ctx.begin_pass(raw);
            let hit = poll(&ctx, table);
            let mut out = ctx.end_pass();
            out.textures_delta.clear();
            hit
        };
        // 默认表（send_to_board = B / Ctrl+B）：Ctrl+Shift+B 精确不命中（Shift 未占用）。
        let table = default_table();
        assert_eq!(
            frame(&table, Key::B, Modifiers::CTRL | Modifiers::SHIFT),
            None
        );
        // 换成含 Ctrl+Shift+B 的表 → 双修饰命中；单 B / Ctrl+B 不命中（修饰不齐）。
        let mut map = kz_core::default_shortcuts();
        map.insert("send_to_board".into(), vec!["Ctrl+Shift+B".into()]);
        let table = table_from_map(&map);
        for (mods, expect) in [
            (
                Modifiers::CTRL | Modifiers::SHIFT,
                Some(Action::SendToBoard),
            ),
            (Modifiers::CTRL, None),
            (Modifiers::default(), None),
        ] {
            assert_eq!(
                frame(&table, Key::B, mods),
                expect,
                "mods={mods:?} 应精确匹配"
            );
        }
        // 收尾清帧（同上，防析构断言）。
        let mut out = ctx.end_pass();
        out.textures_delta.clear();
    }
}
