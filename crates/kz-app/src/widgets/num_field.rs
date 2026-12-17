//! 数值控件（T68）：滑杆 + 输入框 + ± 步进——产品 3.8「数值控件是滑杆加输入框，
//! 带 ± 步进」。两位小数（解析/回显统一按 `decimals` 舍入，浮点参数 2 位）、
//! 越界夹取、parse 失败保持旧值不出 panic（任务卡硬性）。
//! T82c：精确输入开关（设置键 PRECISE_INPUT，缺省开）——关时只留滑杆本体。
//!
//! 样机交互源（坑 #30）：
//! - 簇形态 = `common/base.js` `slider()` 第四轮「精确数值输入」：`kz-num` 簇
//!   `[−][数值框][+]`，± 步 0.1、`input[type=number]` 与滑杆本体同步；
//! - A.css 实值：`input[type=range]` 轨 1px ink + 10×10 ink 方拇指（aspect_ratio 1）；
//!   `kz-num` 按钮/数值框 1px hair 描边、悬停反白；`kz-field span` 标签 dim、
//!   margin-bottom 4px；`input` 高 28px；`.kz-trow input` 30×24 居中小框。
//!
//! 滑杆走 egui::Slider + 局部覆写（board/tools.rs 橡皮擦半径同款先例：inactive
//! 填充调回 hair 灰——scheme_a 把 inactive 覆成白后白轨落白底不可见）；± 与数值框
//! 自绘（egui 无此簇）。输入缓冲持久化 = `ui.data_mut` temp（id 由调用方
//! salt 决定）：焦点内保留键入文本，焦点外同步当前值（滑杆 / ± 改值后回写显示）。

use core::fmt::Debug;
use core::hash::Hash;

use egui::{Align, Align2, Context, Id, Margin, Sense, Stroke, Vec2};

use crate::style;

// ── 精确输入开关（T82c / 产品 90，设置键 PRECISE_INPUT）──
// 存 egui ctx data（App 每帧写、本件读）：作用域随 Context，与 `anim::reduce_motion`
// 同一套跨页零传递数据流。缺省 true = 输入框与 ± 步进照常显示（现状不变）。
const PRECISE_INPUT_ID: &str = "kz_precise_input";

/// 写入精确输入开关（App 从设置键 PRECISE_INPUT 读得后每帧喂入）。
pub fn set_precise_input(ctx: &Context, on: bool) {
    let id = Id::unique(PRECISE_INPUT_ID);
    ctx.data_mut(|d| d.insert_temp(id, on));
}

/// 本帧是否显示精确数值输入簇（数值框 + ± 步进；缺省 true = 现状不变）。
/// 关时 [`NumField`] 只留滑杆本体（改值走滑杆拖动）。
pub fn precise_input(ctx: &Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(Id::unique(PRECISE_INPUT_ID))
            .unwrap_or(true)
    })
}

/// 数值框高（A.css `.kz-field input` 28px）。
const INPUT_H: f32 = 28.0;
/// ± 按钮边长（kz-num 簇内小方钮；簇总宽须落在 grid2 半列 ≈150px 内——
/// egui 对溢出 max_rect 的内容会直接扩 ui，列宽会被撑爆，勿加大）。
const BTN: f32 = 20.0;
/// 数值框宽（装下两位小数与三位整数）。
const NUM_W: f32 = 46.0;
/// 簇内与滑杆的元素距。
const GAP: f32 = 4.0;

/// 按 `decimals` 舍入（两位小数口径）。
fn round_to(v: f64, decimals: usize) -> f64 {
    let m = 10f64.powi(decimals as i32);
    (v * m).round() / m
}

fn format_value(v: f64, decimals: usize) -> String {
    format!("{v:.decimals$}")
}

/// 滑杆 + 输入框 + ± 步进簇（浮点值）。`id_salt` 全页唯一（缓冲与编辑态的持久键）。
pub struct NumField<'a> {
    value: &'a mut f64,
    id_salt: &'static str,
    label: String,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
}

impl<'a> NumField<'a> {
    /// 新建：值、唯一 salt、可读名（无障碍 / kittest 定位）。
    pub fn new(value: &'a mut f64, id_salt: &'static str, label: impl Into<String>) -> Self {
        Self {
            value,
            id_salt,
            label: label.into(),
            min: 0.0,
            max: 100.0,
            step: 0.1,
            decimals: 2,
        }
    }

    /// 取值范围（越界夹取在此区间）。
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// ± 与滑杆的最小步长。
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    /// 小数位（整数参数传 0，显示「13」；浮点传 2，显示「0.90」）。
    #[must_use]
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    /// 绘制（标签行 + 控件行）。
    pub fn show(self, ui: &mut egui::Ui) {
        let Self {
            value,
            id_salt,
            label,
            min,
            max,
            step,
            decimals,
        } = self;
        // 标签（kz-field span：dim、下距 4px）。
        ui.label(
            egui::RichText::new(&label)
                .font(style::label())
                .color(style::DIM),
        );
        ui.add_space(4.0);
        // 精确输入开关（T82c）：关 = 只留滑杆本体，数值框与 ± 步进簇整体不画。
        let precise = precise_input(ui.ctx());
        ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let cluster_w = BTN + GAP + NUM_W + GAP + BTN;
            let slider_w = if precise {
                (ui.available_width() - cluster_w - GAP).max(30.0)
            } else {
                ui.available_width()
            };
            // 滑杆：占行左段，垂直居中（板工具先例：局部覆写宽与 inactive 轨色）。
            let (rect, _) = ui.allocate_exact_size(Vec2::new(slider_w, INPUT_H), Sense::hover());
            let mut rail = rect;
            rail.min.y = rect.center().y - 8.0;
            rail.max.y = rect.center().y + 8.0;
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = slider_w;
                ui.style_mut().visuals.widgets.inactive.bg_fill = style::HAIR;
                let resp = ui.put(
                    rail,
                    egui::Slider::new(value, min..=max)
                        .show_value(false)
                        .step_by(step)
                        .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 1.0 }),
                );
                resp.widget_info(|| {
                    egui::WidgetInfo::slider(true, *value, format!("滑杆 {label}"))
                });
                if resp.changed() {
                    *value = round_to(*value, decimals).clamp(min, max);
                }
            });
            if precise {
                // − 步进（kz-num 按钮：1px hair、悬停反白）。
                ui.add_space(GAP);
                let dec = step_button(ui, "−", &format!("数值 {label} 减"));
                ui.add_space(GAP);
                // 数值框（kz-num input：1px hair、可键入，随行内游标落位）。
                let id = ui.make_persistent_id(("kz_num_input", id_salt));
                let resp =
                    value_input_flow(ui, id, value, min, max, decimals, NUM_W, INPUT_H, false);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::TextInput,
                        true,
                        format!("数值 {label} 输入"),
                    )
                });
                ui.add_space(GAP);
                let inc = step_button(ui, "+", &format!("数值 {label} 加"));
                if dec || inc {
                    *value =
                        round_to(*value + if inc { step } else { -step }, decimals).clamp(min, max);
                }
            }
        });
    }
}

/// kz-num 步进小钮（− / +）：1px hair 描边、ink 字，悬停反白。
fn step_button(ui: &mut egui::Ui, glyph: &str, name: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BTN), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name.to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered();
    if hover {
        p.rect_filled(rect, 0.0, style::INK);
    }
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, if hover { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        style::label(),
        if hover { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}

/// 构造数值框 TextEdit（kz-num 口径：1px hair 框、BG 底、零圆角）。
fn value_edit(
    buf: &mut String,
    id: egui::Id,
    width: f32,
    height: f32,
    centered: bool,
) -> egui::TextEdit<'_> {
    let mut edit = egui::TextEdit::singleline(buf)
        .id(id)
        .desired_width(width)
        .min_size(Vec2::new(width, height))
        .font(style::label())
        .frame(
            egui::Frame::new()
                .fill(style::BG)
                .stroke(Stroke::new(1.0, style::HAIR))
                .corner_radius(0.0)
                .inner_margin(Margin::symmetric(4, 0)),
        );
    if centered {
        edit = edit.align(Align2::CENTER_CENTER);
    }
    edit
}

/// 缓冲同步收尾：changed → parse（失败保持旧值）+ 舍入夹取；焦点外回显当前值。
#[allow(clippy::too_many_arguments)]
fn sync_after(
    ui: &mut egui::Ui,
    id: egui::Id,
    out: &egui::Response,
    buf: String,
    value: &mut f64,
    min: f64,
    max: f64,
    decimals: usize,
) {
    if out.changed() {
        if let Ok(v) = buf.trim().parse::<f64>() {
            *value = round_to(v, decimals).clamp(min, max);
        }
    }
    let keep = if out.has_focus() {
        buf
    } else {
        format_value(*value, decimals)
    };
    ui.data_mut(|d| d.insert_temp(id, keep));
}

/// 流内数值输入（游标处落位）。
#[allow(clippy::too_many_arguments)]
pub fn value_input_flow(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut f64,
    min: f64,
    max: f64,
    decimals: usize,
    width: f32,
    height: f32,
    centered: bool,
) -> egui::Response {
    let mut buf = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| format_value(*value, decimals));
    let edit = value_edit(&mut buf, id, width, height, centered);
    let out = ui.add(edit);
    sync_after(ui, id, &out, buf, value, min, max, decimals);
    out
}

/// 定矩形数值输入（目标牌行等绝对布局用；[`ui.put`] 落位）。
#[allow(clippy::too_many_arguments)]
pub fn value_input_at(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    value: &mut f64,
    min: f64,
    max: f64,
    decimals: usize,
    width: f32,
    height: f32,
    centered: bool,
) -> egui::Response {
    let mut buf = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| format_value(*value, decimals));
    let edit = value_edit(&mut buf, id, width, height, centered);
    let out = ui.put(rect, edit);
    sync_after(ui, id, &out, buf, value, min, max, decimals);
    out
}

/// 流内 u32 输入（整数 = 0 位小数特例；目标牌 y / c、路线配额）。
#[allow(clippy::too_many_arguments)]
pub fn u32_input(
    ui: &mut egui::Ui,
    salt: impl Hash + Debug,
    value: &mut u32,
    min: u32,
    max: u32,
    width: f32,
    height: f32,
    centered: bool,
    a11y: impl ToString,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let mut f = f64::from(*value);
    let out = value_input_flow(
        ui,
        id,
        &mut f,
        f64::from(min),
        f64::from(max),
        0,
        width,
        height,
        centered,
    );
    out.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, a11y.to_string())
    });
    *value = f.round().clamp(f64::from(min), f64::from(max)) as u32;
    out
}

/// 定矩形 u32 输入（目标牌行内绝对布局）。
#[allow(clippy::too_many_arguments)]
pub fn u32_input_at(
    ui: &mut egui::Ui,
    salt: impl Hash + Debug,
    rect: egui::Rect,
    value: &mut u32,
    min: u32,
    max: u32,
    width: f32,
    height: f32,
    centered: bool,
    a11y: impl ToString,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let mut f = f64::from(*value);
    let out = value_input_at(
        ui,
        id,
        rect,
        &mut f,
        f64::from(min),
        f64::from(max),
        0,
        width,
        height,
        centered,
    );
    out.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::TextInput, true, a11y.to_string())
    });
    *value = f.round().clamp(f64::from(min), f64::from(max)) as u32;
    out
}

/// 整数滑杆字段（模型输入 / 起手调度等整数参数；0 位小数显示）。
pub fn u32_field(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    label: impl Into<String>,
    value: &mut u32,
    min: u32,
    max: u32,
) {
    let mut f = f64::from(*value);
    NumField::new(&mut f, id_salt, label)
        .range(f64::from(min), f64::from(max))
        .step(1.0)
        .decimals(0)
        .show(ui);
    *value = f.round().clamp(f64::from(min), f64::from(max)) as u32;
}

/// 供测试与调用方对齐格式口径（两位小数）。
#[must_use]
pub fn fmt2(v: f64) -> String {
    format_value(round_to(v, 2), 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;
    use egui_kittest::{kittest::Queryable, Harness};

    /// 旗标读写闭环：缺省 true（现状不变），set 后同一 Context 即时可读。
    #[test]
    fn precise_input_flag_defaults_true_and_roundtrips() {
        let ctx = Context::default();
        assert!(precise_input(&ctx), "缺省 = 精确输入开（现状不变）");
        set_precise_input(&ctx, false);
        assert!(!precise_input(&ctx));
        set_precise_input(&ctx, true);
        assert!(precise_input(&ctx));
    }

    /// 开关显示逻辑（产品 90）：开（缺省口径 = 现状）→ 滑杆 + 数值框 + ± 三件全在；
    /// 关 → 数值输入框与 ± 步进簇消失，只剩滑杆本体（无障碍节点探针，坑 #21 口径）。
    #[test]
    fn precise_input_off_hides_value_cluster() {
        // 裸 Harness 无字体（egui_kittest 起 Context 不装默认字体）——装内嵌子集。
        let fonts = crate::app::dev_fonts();
        let font_setup = move |ctx: &egui::Context| crate::style::install(ctx, fonts.clone());
        // 开 = 缺省（不喂旗标即为现状路径）。
        let mut v_on = 3.5_f64;
        let mut on = Harness::builder()
            .with_size(vec2(300.0, 64.0))
            .with_context_setup(font_setup)
            .build_ui(|ui| {
                NumField::new(&mut v_on, "nf_on", "参数").show(ui);
            });
        on.run();
        assert!(on.query_by_label_contains("数值 参数 输入").is_some());
        assert!(on.query_by_label_contains("数值 参数 加").is_some());
        assert!(on.query_by_label_contains("滑杆 参数").is_some());
        // 关：簇整体隐藏，滑杆本体保留（改值仍可拖滑杆）。
        let mut v_off = 3.5_f64;
        let mut off = Harness::builder()
            .with_size(vec2(300.0, 64.0))
            .with_context_setup(|ctx| {
                crate::style::install(ctx, crate::app::dev_fonts());
            })
            .build_ui(|ui| {
                set_precise_input(ui.ctx(), false);
                NumField::new(&mut v_off, "nf_off", "参数").show(ui);
            });
        off.run();
        assert!(off.query_by_label_contains("数值 参数 输入").is_none());
        assert!(off.query_by_label_contains("数值 参数 减").is_none());
        assert!(off.query_by_label_contains("数值 参数 加").is_none());
        assert!(
            off.query_by_label_contains("滑杆 参数").is_some(),
            "滑杆保留"
        );
        // 关态未交互 → 值不变（滑杆拖动改值路径由 analysis_page 既有交互覆盖）。
        // 先释放 Harness（闭包仍借 v_off）再断言。
        drop(off);
        assert_eq!(v_off, 3.5, "关态未交互值不变");
    }
}
