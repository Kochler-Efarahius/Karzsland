//! 页面路由（T15 抽出）：页面清单、切换计数、淡入动画 id、未实现页空态。
//! main.rs 只做启动与顶层布局；新增页面改这里，不动外壳。

pub mod cards;

use egui::Id;

use crate::style;

/// 六个页面（X1 导航顺序 = 决策 #35 的复刻范围；卡组域等后续里程碑逐个实现）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Cards,
    Decks,
    Board,
    Analysis,
    Diy,
    Settings,
}

impl Page {
    /// 顶栏导航顺序（X1：卡牌库 / 卡组库 / 测评白板 / 数据分析 / DIY 编辑器 / 设置）。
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
            Self::Cards => "卡牌库",
            Self::Decks => "卡组库",
            Self::Board => "测评白板",
            Self::Analysis => "数据分析",
            Self::Diy => "DIY 编辑器",
            Self::Settings => "设置",
        }
    }

    /// 已实现页（其余进「建设中」空态，不崩——T15 步骤 3；卡组库/设置在 T24/T26 实现后加回）。
    pub fn implemented(self) -> bool {
        matches!(self, Self::Cards)
    }
}

/// 当前页 + 切换计数。M-01 的淡入动画 id 带计数做盐：每次切换新 id，动画从头播。
pub struct Route {
    pub current: Page,
    switches: u32,
}

impl Default for Route {
    fn default() -> Self {
        Self { current: Page::Cards, switches: 0 }
    }
}

impl Route {
    pub fn switch_to(&mut self, page: Page) {
        if page != self.current {
            self.current = page;
            self.switches += 1;
        }
    }

    /// 当前页内容的 M-01 淡入进度动画 id（拿 0→1 进度后 `ui.set_opacity`）。
    pub fn fade_id(&self) -> Id {
        Id::unique("page_fade").with(self.switches)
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
