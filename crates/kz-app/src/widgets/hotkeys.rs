//! 快捷键框架（T15 步骤 5）：动作 → 键位查表分发。
//! 键位表是运行时数据——T92 换成设置里的键位表时，分发代码不用重写（决策 #43）。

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

/// 一条键位 = 主键 + 是否需要 Ctrl。单键（无 Ctrl）在文本输入聚焦时不触发。
#[derive(Clone, Copy)]
pub struct Hotkey {
    pub action: Action,
    pub key: Key,
    pub ctrl: bool,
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
}

/// 键位字符串 → (egui 主键, 是否 Ctrl)。kz-core 键位表是字符串数据（平台无关），
/// 本函数是唯一转换点；T92 读用户表时同一转换。
fn key_from_label(label: &str) -> Option<(Key, bool)> {
    let (ctrl, main) = match label.strip_prefix("Ctrl+") {
        Some(rest) => (true, rest),
        None => (false, label),
    };
    let key = match main {
        "S" => Key::S,
        "Comma" => Key::Comma,
        "N" => Key::N,
        "B" => Key::B,
        "W" => Key::W,
        "Esc" => Key::Escape,
        "Delete" => Key::Delete,
        _ => return None,
    };
    Some((key, ctrl))
}

/// 默认键位表（T15 口径）——**唯一事实源在 kz-core `default_shortcuts`**（T26 起），
/// 本函数只做字符串 → egui::Key 转换；T92 起设置里的键位表走同一转换路径。
pub fn default_table() -> Vec<Hotkey> {
    let mut table = Vec::new();
    for (action_id, labels) in kz_core::default_shortcuts() {
        let Some(action) = Action::from_id(&action_id) else {
            continue;
        };
        for label in labels {
            if let Some((key, ctrl)) = key_from_label(&label) {
                table.push(Hotkey { action, key, ctrl });
            }
        }
    }
    table
}

/// 扫描本帧按键事件，命中查表返回动作（同帧多命中取第一条）。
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
                    if hk.key == *key && hk.ctrl == modifiers.ctrl && (hk.ctrl || !text_focused) {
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
                .any(|h| h.action == a && h.key == key && h.ctrl == ctrl)
        };
        assert!(has(Action::FocusSearch, Key::S, true));
        assert!(has(Action::OpenSettings, Key::Comma, true));
        assert!(has(Action::NewDeck, Key::N, false));
        assert!(has(Action::SendToBoard, Key::B, false));
        assert!(has(Action::SendToBoard, Key::B, true));
        assert!(has(Action::NewNote, Key::W, false));
        assert!(has(Action::CloseOverlay, Key::Escape, false));
        assert!(has(Action::DeleteDeck, Key::Delete, false));
        // id 双向可回
        for a in [
            Action::FocusSearch,
            Action::OpenSettings,
            Action::NewDeck,
            Action::SendToBoard,
            Action::NewNote,
            Action::CloseOverlay,
            Action::DeleteDeck,
        ] {
            assert_eq!(Action::from_id(a.id()), Some(a));
        }
    }
}
