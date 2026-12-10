//! 页面路由（T15 抽出）：页面清单、切换计数、淡入动画 id、未实现页空态。
//! main.rs 只做启动与顶层布局；新增页面改这里，不动外壳。

pub mod cards;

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
