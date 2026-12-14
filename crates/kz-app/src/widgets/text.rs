//! 文本与格式小件：跨页面共用的量宽 / 下划线 / 千分位。
//!
//! 归属理由（A/B 体检）：`underline` 在 `pages::cards` 与 `widgets::top_bar` 各有一份
//! 逐字相同的副本；`fmt_thousands` 住在 `pages::cards`，却被 `widgets::top_bar` 与
//! `pages::home` 反向 import——页面与组件互相伸手。

use egui::{Response, Stroke};

use crate::widgets::pixel;

/// 输入框 / 值文本的 1px 下划线（样机 `.kz-under`；色随所在配色）。
pub fn underline(ui: &egui::Ui, resp: &Response, color: egui::Color32) {
    let r = resp.rect;
    pixel::line(
        ui.painter(),
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0, color),
    );
}

/// 文本量宽（T97 预算制：先测各段宽再定隐藏级）。
pub fn text_w(ui: &egui::Ui, text: &str, font: &egui::FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
        .size()
        .x
}

/// 千分位（1745 → `1,745`）：首页计数行与顶栏命中数共用同一写法。
pub fn fmt_thousands(mut n: usize) -> String {
    let mut parts = Vec::new();
    loop {
        if n < 1000 {
            parts.push(n.to_string());
            break;
        }
        parts.push(format!("{:03}", n % 1000));
        n /= 1000;
    }
    parts.reverse();
    parts.join(",")
}

#[cfg(test)]
mod tests {
    use super::fmt_thousands;

    #[test]
    fn thousands_grouping() {
        assert_eq!(fmt_thousands(0), "0");
        assert_eq!(fmt_thousands(999), "999");
        assert_eq!(fmt_thousands(1000), "1,000");
        assert_eq!(fmt_thousands(1745), "1,745");
        assert_eq!(fmt_thousands(1_234_567), "1,234,567");
    }
}
