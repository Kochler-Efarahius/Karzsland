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
}

/// 一条键位 = 主键 + 是否需要 Ctrl。单键（无 Ctrl）在文本输入聚焦时不触发。
#[derive(Clone, Copy)]
pub struct Hotkey {
    pub action: Action,
    pub key: Key,
    pub ctrl: bool,
}

/// 默认键位表（任务卡 T15 步骤 5；T92 起由设置存取替换整表）。
pub fn default_table() -> Vec<Hotkey> {
    vec![
        Hotkey {
            action: Action::FocusSearch,
            key: Key::S,
            ctrl: true,
        },
        Hotkey {
            action: Action::OpenSettings,
            key: Key::Comma,
            ctrl: true,
        },
        Hotkey {
            action: Action::NewDeck,
            key: Key::N,
            ctrl: false,
        },
        Hotkey {
            action: Action::SendToBoard,
            key: Key::B,
            ctrl: false,
        },
        Hotkey {
            action: Action::SendToBoard,
            key: Key::B,
            ctrl: true,
        },
        Hotkey {
            action: Action::NewNote,
            key: Key::W,
            ctrl: false,
        },
        Hotkey {
            action: Action::CloseOverlay,
            key: Key::Escape,
            ctrl: false,
        },
    ]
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
