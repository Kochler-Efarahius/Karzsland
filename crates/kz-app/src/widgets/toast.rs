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

/// 单条提示的宿主。单槽规则（需求方拍板 2026-12-18）：**维持单槽，后来的立刻
/// 覆盖前一个（并重置 3.4s 计时），不排队**——调用方要保证重要信息并进同一条
/// 文案（A6 F4 口径），不要指望连发两条都能被看到。
#[derive(Default)]
pub struct ToastHost {
    current: Option<Toast>,
}

struct Toast {
    kind: Kind,
    text: String,
    requested_frame: u64,
    born: Option<f64>,
}

impl ToastHost {
    pub fn new() -> Self {
        Self { current: None }
    }

    /// 弹出提示（3.4 秒后自动消失，M-03）：立刻替换正在显示的那条并重置计时。
    pub fn show(&mut self, ctx: &Context, kind: Kind, text: impl Into<String>) {
        self.current = Some(Toast {
            kind,
            text: text.into(),
            requested_frame: ctx.cumulative_frame_nr(),
            born: None,
        });
        ctx.request_repaint();
    }

    /// 最近一次提示文本（不管存活期；测试断言「show 被触发」用）。
    pub fn last_text(&self) -> Option<&str> {
        self.current.as_ref().map(|toast| toast.text.as_str())
    }

    /// App::ui 每帧调用（画在顶栏之后、页面之上）。
    pub fn draw(&mut self, ctx: &Context) {
        let Some(toast) = &mut self.current else {
            return;
        };
        // 原生另存为等同步操作返回时，当前帧的时间仍是打开对话框前的时间。
        // show 已请求下一帧，从新帧开始计时，避免用户选路径耗尽提示的显示期。
        if toast.requested_frame == ctx.cumulative_frame_nr() {
            return;
        }
        let born = *toast.born.get_or_insert_with(|| ctx.time());
        let kind = toast.kind;
        let text = &toast.text;
        const HOLD: f64 = 3.4;
        let elapsed = ctx.time() - born;
        let visible = elapsed < HOLD;

        // 出现段：手动时间插值——egui animate 对**新 id 首帧直接返回目标值**（动画管理器
        // None 分支 from=to=target），带时间戳盐的 id 永远是新 id，淡入会整段跳过；
        // 淡入结束后只预约到期唤醒，否则无输入时事件循环会一直睡眠。
        let open = style::MOTION_SMALL.open_dur;
        let appear_t = (elapsed as f32 / open).clamp(0.0, 1.0);
        if appear_t < 1.0 {
            ctx.request_repaint();
        } else if visible {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(HOLD - elapsed));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_toast_schedules_expiry_and_resets_on_replacement() {
        let ctx = Context::default();
        let mut host = ToastHost::new();
        let frame = |host: &mut ToastHost, now, message: Option<&str>| {
            let input = egui::RawInput {
                time: Some(now),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |_| {
                if let Some(text) = message {
                    host.show(&ctx, Kind::Success, text);
                }
                host.draw(&ctx);
            });
            out.textures_delta.clear();
            out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        frame(&mut host, 0.0, Some("A"));
        frame(&mut host, 0.0, None);
        for i in 1..10 {
            frame(&mut host, i as f64 / 10.0, None);
        }
        let delay = frame(&mut host, 1.0, None).as_secs_f64();
        assert!((2.35..=2.4).contains(&delay), "idle delay = {delay}");
        frame(&mut host, 2.0, Some("B"));
        // 模拟另存为阻塞 10 秒。下一个有效帧从 12 秒开始。
        for i in 120..134 {
            frame(&mut host, i as f64 / 10.0, None);
        }
        let delay = frame(&mut host, 13.4, None).as_secs_f64();
        assert!((1.95..=2.0).contains(&delay), "reset delay = {delay}");
        frame(&mut host, 15.399, None);
        assert_eq!(host.last_text(), Some("B"));
        assert!(frame(&mut host, 15.4, None).is_zero());
        frame(&mut host, 15.7, None);
        assert_eq!(host.last_text(), None);
    }

    /// 单槽拍板（2026-12-18）：先 A 后 B（B 在 A 显示期到达），最终显示的是 B
    /// ——立刻覆盖 + 计时重置（born 换成 B 的时刻）。
    #[test]
    fn later_toast_replaces_earlier_immediately() {
        let ctx = Context::default();
        let mut host = ToastHost::default();
        host.show(&ctx, Kind::Success, "先到的 A");
        assert_eq!(host.last_text(), Some("先到的 A"));
        host.show(&ctx, Kind::Warn, "后到的 B");
        assert_eq!(host.last_text(), Some("后到的 B"), "后来的应立刻覆盖前一个");
        assert_eq!(host.current.expect("应有当前条").born, None);
    }
}
