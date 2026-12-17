//! 页面路由（T15 抽出）：页面清单、切换计数、淡入动画 id、未实现页空态。
//! main.rs 只做启动与顶层布局；新增页面改这里，不动外壳。

pub mod analysis;
pub mod board;
pub mod board_join;
pub mod cards;
pub mod deck_cover;
pub mod deck_edit;
pub mod deck_join;
pub mod deck_new;
pub mod deck_trash;
pub mod decks;
pub mod diy;
mod help;
pub mod home;
pub mod pack_io;
pub mod settings;

use crate::style;

/// 页面（X1 导航顺序 = 决策 #35 的复刻范围；卡组域等后续里程碑逐个实现）。
/// **Home 不在 [`Page::ALL`] 导航表里**——首页只出不进（决策 #56），顶栏 6 导航仍指功能页。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Cards,
    Decks,
    /// 卡组编辑器（T35）：不在顶栏导航里，归属「卡组库」。
    DeckEdit,
    Board,
    Analysis,
    Diy,
    Settings,
}

impl Page {
    /// 顶栏导航顺序（X1：卡牌库 / 卡组库 / 测评白板 / 数据分析 / DIY 编辑器 / 设置；无 Home）。
    pub const ALL: [Page; 6] = [
        Self::Cards,
        Self::Decks,
        Self::Board,
        Self::Analysis,
        Self::Diy,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "首页",
            Self::Cards => "卡牌库",
            Self::Decks => "卡组库",
            Self::DeckEdit => "卡组库",
            Self::Board => "测评白板",
            Self::Analysis => "数据分析",
            Self::Diy => "DIY 编辑器",
            Self::Settings => "设置",
        }
    }

    /// 持久化键（state.json / dev-shot tag 共用；刻意与显示名解耦，改名不破存档）。
    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Cards => "cards",
            Self::Decks => "decks",
            Self::DeckEdit => "deck-edit",
            Self::Board => "board",
            Self::Analysis => "analysis",
            Self::Diy => "diy",
            Self::Settings => "settings",
        }
    }

    /// 由持久化键还原；未知键（旧版存档 / 手改坏值）返回 None，调用方回默认页。
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "home" => Self::Home,
            "cards" => Self::Cards,
            "decks" => Self::Decks,
            "board" => Self::Board,
            "analysis" => Self::Analysis,
            "diy" => Self::Diy,
            "settings" => Self::Settings,
            _ => return None,
        })
    }

    /// 已实现页（其余进「建设中」空态，不崩——T15 步骤 3）。
    pub fn implemented(self) -> bool {
        matches!(
            self,
            Self::Home
                | Self::Cards
                | Self::Decks
                | Self::DeckEdit
                | Self::Board
                | Self::Analysis
                | Self::Diy
                | Self::Settings
        )
    }

    /// 顶栏高亮 / 退出落点用的归属页（编辑器属于卡组库，决策 #80/#84）。
    pub fn nav_page(self) -> Self {
        match self {
            Self::DeckEdit => Self::Decks,
            p => p,
        }
    }
}

/// 当前页 + 切换时刻。M-01 的淡入用手动时间插值（坑 #19：换盐 id 会让 egui 动画
/// 管理器走 None 分支直达目标值，淡入整段跳过——toast.rs 出现段同款对策）。
pub struct Route {
    pub current: Page,
    /// 本次切换发生的时刻（`ctx.time()`）；默认 0 = 远早于现在，首页直接满透明度。
    switched_at: f64,
}

impl Default for Route {
    fn default() -> Self {
        Self {
            current: Page::Cards,
            switched_at: 0.0,
        }
    }
}

impl Route {
    /// 以指定页起步（T22：启动落点 = 上次退出页，决策 #56；`switched_at = 0` 满透明度）。
    pub fn starting_at(page: Page) -> Self {
        Self {
            current: page,
            switched_at: 0.0,
        }
    }

    /// 切页并记录时刻（M-01 淡入从这一刻起算）；切到当前页是空操作。
    pub fn switch_to(&mut self, page: Page, now: f64) {
        if page != self.current {
            self.current = page;
            self.switched_at = now;
        }
    }

    /// 当前页内容的 M-01 淡入进度（0..1，供 `ui.set_opacity`）；未到位时请求重绘，
    /// 到位自动停（静止零重绘语义保持）。
    pub fn fade_alpha(&self, ctx: &egui::Context) -> f32 {
        let elapsed = (ctx.time() - self.switched_at) as f32;
        let t = (elapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if t < 1.0 {
            ctx.request_repaint();
        }
        (style::MOTION_SMALL.open_ease)(t)
    }

    /// 本次切换时刻（T82：设置页进页 reload 一次的判定锚——值变 = 切过页）。
    pub fn switched_at(&self) -> f64 {
        self.switched_at
    }

    /// 未实现页的「建设中」空态（P8：空态样式待需求方过目，先按方案 A 中性排版）。
    pub fn show_placeholder(&self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(140.0);
                ui.label(egui::RichText::new(self.current.label()).font(style::brand()));
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("建设中——后续里程碑接入")
                        .font(style::label())
                        .color(style::MUTED),
                );
            });
        });
    }
}
