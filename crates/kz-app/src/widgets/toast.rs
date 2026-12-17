//! 状态提示（T15 / M-03）：淡入并上移 8px 到位；3.4 秒后**原地**淡出（不再位移）。
//! 三种样式（成功/警告/错误）为 agent 草图（P8 流程：样机没画的部分实机截图报需求方过目）。

use super::pixel;
use egui::{Align2, Context, Id};

use crate::{style, widgets::anim};

#[derive(Clone, Copy, PartialEq)]
#[allow(dead_code)] // Success/Error 随后续动作（保存成功等）启用
pub enum Kind {
    Success,
    Warn,
    Error,
}

impl Kind {
    fn glyph(self) -> &'static str {
        match self {
            Self::Success => "✓",
            Self::Warn => "！",
            Self::Error => "×", // × 非 ✕：思源黑体无 U+2715 字形（T22-④ 子集扫描实证）
        }
    }
}

/// 单条提示的宿主（新提示替换旧条；多条队列等真实需要时再加）。
#[derive(Default)]
pub struct ToastHost {
    current: Option<(Kind, String, f64)>, // 类型、文本、出现时刻（ctx.time()）
}

impl ToastHost {
    pub fn new() -> Self {
        Self { current: None }
    }

    /// 弹出提示（3.4 秒后自动消失，M-03）。
    pub fn show(&mut self, ctx: &Context, kind: Kind, text: impl Into<String>) {
        self.current = Some((kind, text.into(), ctx.time()));
    }

    /// 最近一次提示文本（不管存活期；测试断言「show 被触发」用）。
    pub fn last_text(&self) -> Option<&str> {
        self.current.as_ref().map(|(_, t, _)| t.as_str())
    }

    /// App::ui 每帧调用（画在顶栏之后、页面之上）。
    pub fn draw(&mut self, ctx: &Context) {
        let Some((kind, text, born)) = &self.current else {
            return;
        };
        const HOLD: f64 = 3.4;
        let elapsed = (ctx.time() - *born) as f32;
        let visible = (elapsed as f64) < HOLD;

        // 出现段：手动时间插值——egui animate 对**新 id 首帧直接返回目标值**（动画管理器
        // None 分支 from=to=target），带时间戳盐的 id 永远是新 id，淡入会整段跳过；
        // 手动插值 + 未到位时 request_repaint。到位后不再请求（静止零重绘语义保持）。
        let open = style::MOTION_SMALL.open_dur;
        let appear_t = (elapsed / open).clamp(0.0, 1.0);
        if appear_t < 1.0 {
            ctx.request_repaint();
        }
        let appear = (style::MOTION_SMALL.open_ease)(appear_t);
        // 存活开关：超时置 off → 原地淡出（egui 动画，id 已在首帧插入，反向有动画）。
        let alive = anim::toggle(
            ctx,
            Id::unique("toast_alive").with((born * 1000.0) as u64),
            visible,
            style::MOTION_SMALL,
        );
        let alpha = appear.min(alive);
        if !visible && alive < 0.01 {
            self.current = None; // 淡出完成，回收
            return;
        }

        // 减少动效（产品 106）：上移 8px 位移直接到位，透明度照常淡入 / 淡出。
        let y = if anim::reduce_motion(ctx) {
            0.0
        } else {
            (1.0 - appear) * style::SHIFT_MAX
        };
        let (fill, fg, framed, strong) = match kind {
            Kind::Success => (style::INK, style::ON_INK, false, false),
            Kind::Warn => (style::BG, style::INK, true, false),
            Kind::Error => (style::INK, style::ON_INK, false, true),
        };
        let label = format!("{} {text}", kind.glyph());
        let font = if strong {
            style::label_strong()
        } else {
            style::label()
        };
        // 尺寸自算（Area 无内容时 ui.max_rect 为空 rect，rect_filled 会画不出来——T15 实测）。
        let screen = ctx.content_rect();
        let rect = egui::Rect::from_center_size(
            egui::pos2(screen.center().x, screen.bottom() - 24.0 - 15.0 + y),
            egui::vec2(320.0, 30.0),
        );
        egui::Area::new(Id::unique("toast_layer"))
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0 + y])
            .interactable(false)
            .show(ctx, |ui| {
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 0.0, anim::fade(fill, alpha));
                if framed {
                    pixel::stroke_rect(
                        &painter,
                        rect,
                        egui::Stroke::new(1.0, anim::fade(style::INK, alpha)),
                        egui::StrokeKind::Middle,
                    );
                }
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    anim::fade(fg, alpha),
                );
            });
    }
}
