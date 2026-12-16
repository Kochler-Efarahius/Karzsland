//! T69 自绘图表（T66 结论 = painter 直画，零新增依赖；egui_plot 已否决）。
//!
//! 样式实值全部出自样机交互源（坑 #30 禁 PNG 目测）：
//! - 几何 = `redesign/src/common/base.js` `MZ.line` / `MZ.bars`（SVG viewBox
//!   220×96、显示高 128 → ×4/3 换算到显示空间常量）。折线 = 4 条横网格 + 左值
//!   （`max×(3−i)/3`，max = 数据×1.12）、x 刻度 {0, ¼, ½, ¾, n−1}→回合号、
//!   t* 竖虚线 + 「t* n」标签、右下「回合 t」；柱状 = 槽宽 = 图宽/n、柱宽 =
//!   槽×0.64（左偏 0.18槽）、max = 数据×1.15、柱顶数值、底部类别 + 一条底线。
//! - 配色 = `redesign/src/A/A.css`：网格 `rgba(0,0,0,.12)`、刻度文字
//!   `rgba(0,0,0,.55)`（= style::DIM）、折线/柱/数值 #000 1.5px、t* 虚线
//!   `var(--mid)` #999 dash 3,3、刻度字 8px（×4/3 ≈ 10px = style::label_xs）。
//!   网格/中灰两值是图表专用实值（style.rs 无对应 token），按 T66 验收文档
//!   原值落本文件本地常量，不动 style.rs（留审清单见 T69 验收文档）。
//! - M-16 过渡 = 输入插值重画（[`lerp_inputs`] + cubic_out 进度），不做逐点
//!   描线；进度由 egui `animate_value_with_time` 驱动（动画中自动重绘，到位
//!   自动停，静止零重绘）。t* 竖线 / 交点圆点 / 读数随插值移动。
//!
//! 产品 78 放大 = 「铺满图表面板 = 改 rect」简化版（T66 要点 5）：同一套绘制
//! 以更大的 rect 直画，几何 padding 固定、图区随 rect 伸展。

use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Shape, Stroke, Ui, Vec2};

use crate::style;

use super::ChartInputs;

// ===== 图表卡片骨架（A.css `.kz-kpi`；T67 占位结构定稿）=====
/// 上边框 1px + `.kz-kpi{padding-top:10px}`。
pub(super) const CARD_PAD_TOP: f32 = 10.0;
/// 题行高（一行 12.5px 字）。
pub(super) const CARD_TITLE_H: f32 = 17.0;
/// 读数行与题行的距（A.css `.kz-read{margin-top:2px}`）+ 行高。
pub(super) const CARD_READ_GAP: f32 = 2.0;
pub(super) const CARD_READ_H: f32 = 17.0;
/// 图区与读数行的距（A.css `.kz-kpi .kz-svg{margin-top:8px}`）。
pub(super) const CARD_BODY_GAP: f32 = 8.0;
/// 图区高（A.css `.kz-svg{height:128px}`）。
pub(super) const CHART_H: f32 = 128.0;
/// 卡总高（上边框 1 + 头区 + 读数 + 图区）。
pub(super) const CARD_H: f32 =
    1.0 + CARD_PAD_TOP + CARD_TITLE_H + CARD_READ_GAP + CARD_READ_H + CARD_BODY_GAP + CHART_H;
/// 右上「＋」钮热区。
pub(super) const ZOOM_BTN_W: f32 = 18.0;

// ===== 折线几何（MZ.line：l22 r6 t8 b16 ×4/3）=====
const LN_L: f32 = 29.0;
const LN_R: f32 = 8.0;
const LN_T: f32 = 11.0;
const LN_B: f32 = 21.0;
// ===== 柱状几何（MZ.bars：l6 r6 t14 b18 ×4/3）=====
const BR_L: f32 = 8.0;
const BR_R: f32 = 8.0;
const BR_T: f32 = 19.0;
const BR_B: f32 = 24.0;
/// 折线 / 柱本体线宽（A.css `.kz-ln` 1.5；柱为填充）。
const LINE_W: f32 = 1.5;
/// 网格 / 底线 / t* 虚线线宽（A.css 均 1px）。
const HAIR_W: f32 = 1.0;
/// t* 交点圆点半径（旧库 charts.js 交点 r 3.4 ≈ 显示空间 3）。
const DOT_R: f32 = 3.0;

// ===== 图表配色（A.css 实值；style.rs 无对应 token，留审见验收文档）=====
/// `.kz-gl` 网格 rgba(0,0,0,.12)。
const GRID_C: Color32 = Color32::from_black_alpha(31);
/// `var(--mid)` #999999——t* 虚线 / 标签 / 基线（检索对比）。
const MID_C: Color32 = Color32::from_gray(0x99);

/// 十二张图定义（产品 3.8 顺序；F 编号 = 变量说明.md 口径）。
pub(super) struct ChartDef {
    /// 标题（旧库 chartDefs 同款「记号 · 名称」）。
    pub title: &'static str,
    /// 右上 F 编号角标。
    pub badge: &'static str,
    /// 图型。
    pub kind: Kind,
}

/// 图型（回合轴折线 / 回合轴柱 / 分类柱）。
pub(super) enum Kind {
    /// S_t（折线，t* 交点）。
    LineS,
    /// f_t（回合轴柱，t* 竖线）。
    BarRounds,
    /// h_t（折线，t* 交点）。
    LineH,
    /// R_t（折线，t* 交点）。
    LineR,
    /// 分位 / 尾部 CTE（五柱：t_q / t50 / t70 / t90 / CTE，单位回合）。
    BarQuant,
    /// 瓶颈 β_i（逐目标柱，%）。
    BarBeta,
    /// 调度策略 G_π（三柱，可负，单位回合）。
    BarStrat,
    /// 换牌 / 压缩边际（n+1 柱，可负，单位回合）。
    BarMargin,
    /// 起手分布 A_k（前 8 形，%）。
    BarHand,
    /// 检索对比（基线虚线 + 检索实线，t* 交点）。
    LineRetrieval,
    /// 多路线并集（并集折线，t* 交点）。
    LineUnion,
    /// 物理 / 归一化效率（四柱：η_D / η_Z* / 1/(1+C_b) / 1/(1+C_b^phys)）。
    BarEff,
}

pub(super) const CHART_DEFS: [ChartDef; 12] = [
    ChartDef {
        title: "S_t · 累计达标概率",
        badge: "F12 / F8",
        kind: Kind::LineS,
    },
    ChartDef {
        title: "f_t · 恰好达标概率",
        badge: "F12",
        kind: Kind::BarRounds,
    },
    ChartDef {
        title: "h_t · 条件达标率",
        badge: "F23",
        kind: Kind::LineH,
    },
    ChartDef {
        title: "R_t · 条件剩余回合",
        badge: "F24",
        kind: Kind::LineR,
    },
    ChartDef {
        title: "分位 / 尾部 CTE",
        badge: "F19 / F25",
        kind: Kind::BarQuant,
    },
    ChartDef {
        title: "瓶颈 β_i",
        badge: "F29",
        kind: Kind::BarBeta,
    },
    ChartDef {
        title: "调度策略 G_π",
        badge: "F27",
        kind: Kind::BarStrat,
    },
    ChartDef {
        title: "换牌 / 压缩边际",
        badge: "F28",
        kind: Kind::BarMargin,
    },
    ChartDef {
        title: "起手分布 A_k",
        badge: "F1–F3",
        kind: Kind::BarHand,
    },
    ChartDef {
        title: "检索对比",
        badge: "F35",
        kind: Kind::LineRetrieval,
    },
    ChartDef {
        title: "多路线并集",
        badge: "F36",
        kind: Kind::LineUnion,
    },
    ChartDef {
        title: "物理 / 归一化效率",
        badge: "F14 / F17 / F18",
        kind: Kind::BarEff,
    },
];

// ===== M-16 输入插值 =====

/// 两数组按 0–1 进度线性插值；长度不一致（结构性变化）直接取新值。
fn lerp_slice(a: &[f64], b: &[f64], t: f32) -> Vec<f64> {
    if a.len() != b.len() {
        return b.to_vec();
    }
    let t = f64::from(t);
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x + (y - x) * t)
        .collect()
}

/// 两组可选项：都有且等长 → 插值；否则取新值。
fn lerp_opt(
    a: &Option<(Vec<f64>, Vec<f64>)>,
    b: &Option<(Vec<f64>, Vec<f64>)>,
    t: f32,
) -> Option<(Vec<f64>, Vec<f64>)> {
    match (a, b) {
        (Some((a0, a1)), Some((b0, b1))) if a0.len() == b0.len() && a1.len() == b1.len() => {
            Some((lerp_slice(a0, b0, t), lerp_slice(a1, b1, t)))
        }
        _ => b.clone(),
    }
}

/// M-16 显示帧输入：prev → cur 按进度 `t`（0–1，cubic_out）插值。
/// 标签类（类别名 / F 编号）不动画，直接取当前值。
pub(super) fn lerp_inputs(prev: Option<&ChartInputs>, cur: &ChartInputs, t: f32) -> ChartInputs {
    let Some(a) = prev else { return cur.clone() };
    let (a0, b0) = (&a.retrieval, &cur.retrieval);
    ChartInputs {
        s: lerp_slice(&a.s, &cur.s, t),
        f: lerp_slice(&a.f, &cur.f, t),
        h: lerp_slice(&a.h, &cur.h, t),
        r: lerp_slice(&a.r, &cur.r, t),
        z_d: cur.z_d,
        e_d: a.e_d + (cur.e_d - a.e_d) * f64::from(t),
        tstar: cur.tstar,
        q: a.q + (cur.q - a.q) * f64::from(t),
        quant: [
            a.quant[0] + (cur.quant[0] - a.quant[0]) * f64::from(t),
            a.quant[1] + (cur.quant[1] - a.quant[1]) * f64::from(t),
            a.quant[2] + (cur.quant[2] - a.quant[2]) * f64::from(t),
            a.quant[3] + (cur.quant[3] - a.quant[3]) * f64::from(t),
            a.quant[4] + (cur.quant[4] - a.quant[4]) * f64::from(t),
        ],
        beta: lerp_slice(&a.beta, &cur.beta, t),
        beta_labels: cur.beta_labels.clone(),
        strat: [
            a.strat[0] + (cur.strat[0] - a.strat[0]) * f64::from(t),
            a.strat[1] + (cur.strat[1] - a.strat[1]) * f64::from(t),
            a.strat[2] + (cur.strat[2] - a.strat[2]) * f64::from(t),
        ],
        margin: lerp_slice(&a.margin, &cur.margin, t),
        margin_labels: cur.margin_labels.clone(),
        hand: lerp_slice(&a.hand, &cur.hand, t),
        hand_labels: cur.hand_labels.clone(),
        retrieval: lerp_opt(a0, b0, t),
        union: match (&a.union, &cur.union) {
            (Some(x), Some(y)) if x.len() == y.len() => Some(lerp_slice(x, y, t)),
            _ => cur.union.clone(),
        },
        eff: [
            a.eff[0] + (cur.eff[0] - a.eff[0]) * f64::from(t),
            a.eff[1] + (cur.eff[1] - a.eff[1]) * f64::from(t),
            a.eff[2] + (cur.eff[2] - a.eff[2]) * f64::from(t),
            a.eff[3] + (cur.eff[3] - a.eff[3]) * f64::from(t),
        ],
        ts: cur.ts,
        ok: cur.ok,
    }
}

// ===== 数值格式 =====

/// 两位小数去尾零（旧库 NUM 口径）。
pub(super) fn fmt_num(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// 带符号两位小数（ΔE[D] / G_π 读数）。
pub(super) fn fmt_signed(v: f64) -> String {
    if v >= 0.0 {
        format!("+{}", fmt_num(v))
    } else {
        fmt_num(v)
    }
}

/// 概率百分数一位小数（读数行 / 柱顶）。
pub(super) fn fmt_pct(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

/// 量值自动位宽：近整数出整数，否则一位小数（柱顶数值）。
fn fmt_qv(v: f64, unit: &str) -> String {
    let s = if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    };
    format!("{s}{unit}")
}

/// 网格左值（样机 `Math.round`；max < 4 的概率 / 小值域出一位小数防全零）。
fn fmt_grid(max: f64, v: f64) -> String {
    if max >= 4.0 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

/// 折线在非整数回合处的值（M-16 中 t* 显示值可为小数）。
pub(super) fn interp_at(values: &[f64], t: f32) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let n = values.len();
    let idx = (t - 1.0).clamp(0.0, (n - 1) as f32);
    let i0 = idx.floor() as usize;
    let i1 = (i0 + 1).min(n - 1);
    let frac = f64::from(idx - i0 as f32);
    values[i0] + (values[i1] - values[i0]) * frac
}

/// 折线在整数回合 t（1 起）处的值（越界钳到最后一点——「到 t* 为止」语义）。
pub(super) fn at_round(values: &[f64], t: u32) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values[(t as usize).saturating_sub(1).min(values.len() - 1)]
    }
}

// ===== 组件：折线图 =====

/// 单条折线（检索对比 = 基线虚线 + 检索实线两条）。
struct LineSpec<'a> {
    values: &'a [f64],
    /// 基线样式：中灰虚线（dash 5,4）。
    dashed: bool,
}

/// 折线图（MZ.line 直译 + t* 交点圆点 / 读数，产品 77）。
fn line_chart(ui: &Ui, rect: Rect, specs: &[LineSpec], t_disp: Option<f32>, read: Option<&str>) {
    let p = ui.painter_at(rect);
    let n = specs.iter().map(|s| s.values.len()).max().unwrap_or(0);
    if n < 2 {
        placeholder(&p, rect, "暂无数据");
        return;
    }
    let plot = Rect::from_min_max(
        pos2(rect.left() + LN_L, rect.top() + LN_T),
        pos2(rect.right() - LN_R, rect.bottom() - LN_B),
    );
    let data_max = specs
        .iter()
        .flat_map(|s| s.values.iter())
        .cloned()
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let max = data_max * 1.12;
    let x = |i: f32| plot.left() + plot.width() * i / (n - 1) as f32;
    let y = |v: f64| plot.bottom() - plot.height() * ((v / max) as f32);

    // 4 条横网格 + 左值（`max×(3−i)/3`，四等分）。
    for i in 0..4u32 {
        let yy = plot.top() + plot.height() * i as f32 / 3.0;
        p.line_segment(
            [pos2(plot.left(), yy), pos2(plot.right(), yy)],
            Stroke::new(HAIR_W, GRID_C),
        );
        p.text(
            pos2(plot.left() - 4.0, yy + 4.0),
            Align2::RIGHT_CENTER,
            fmt_grid(max, max * f64::from(3 - i) / 3.0),
            style::label_xs(),
            style::DIM,
        );
    }
    // x 刻度 {0, ¼, ½, ¾} → 回合号（样机 24 点 = 1/7/13/19 的泛化）；末位不
    // 单摆刻度——右下角并入轴题「回合 {n}」（A10 横轴「回合24」口径，免重叠）。
    let mut last = -1.0_f32;
    for f in [0.0_f32, 0.25, 0.5, 0.75] {
        let i = ((n - 1) as f32 * f).round();
        if (i - last).abs() < 0.5 {
            continue;
        }
        last = i;
        p.text(
            pos2(x(i), rect.bottom() - 5.0),
            Align2::CENTER_CENTER,
            (i as i32 + 1).to_string(),
            style::label_xs(),
            style::DIM,
        );
    }
    p.text(
        pos2(plot.right(), rect.bottom() - 5.0),
        Align2::RIGHT_CENTER,
        format!("回合 {n}"),
        style::label_xs(),
        style::DIM,
    );

    // t* 竖虚线 + 「t* n」标签（样机 `.kz-tl` / `.kz-tt`；改 t* 随动 = t_disp 插值）。
    let mut dot = None;
    if let Some(t) = t_disp {
        if (1.0..=n as f32).contains(&t) {
            let tx = x(t - 1.0);
            for sh in Shape::dashed_line(
                &[pos2(tx, plot.top()), pos2(tx, plot.bottom())],
                Stroke::new(HAIR_W, MID_C),
                3.0,
                3.0,
            ) {
                p.add(sh);
            }
            p.text(
                pos2(tx + 4.0, plot.top() + 9.0),
                Align2::LEFT_CENTER,
                format!("t* {}", t.round() as i32),
                style::label_xs(),
                MID_C,
            );
            // 交点圆点骑第一条系列 + 读数标签（交点旁；读数随插值过渡）。
            // 交点贴近图顶时标签翻到点下方（否则与「t* n」标签打架）。
            if let Some(s0) = specs.first() {
                let v = interp_at(s0.values, t);
                let dy = y(v);
                p.circle(pos2(tx, dy), DOT_R, INK_C, Stroke::new(1.5, style::BG));
                if let Some(label) = read {
                    let below = dy < plot.top() + 20.0;
                    p.text(
                        pos2(tx + 6.0, if below { dy + 13.0 } else { dy - 8.0 }),
                        Align2::LEFT_CENTER,
                        label,
                        style::label_xs(),
                        MID_C,
                    );
                }
                dot = Some(dy);
            }
        }
    }

    // 折线（1.5px 黑；基线 = 中灰虚线 dash 5,4）。
    for s in specs {
        let pts: Vec<Pos2> = s
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| pos2(x(i as f32), y(*v)))
            .collect();
        if s.dashed {
            for sh in Shape::dashed_line(&pts, Stroke::new(LINE_W, MID_C), 5.0, 4.0) {
                p.add(sh);
            }
        } else {
            p.add(Shape::line(pts, Stroke::new(LINE_W, INK_C)));
        }
    }
    let _ = dot;
}

// ===== 组件：柱状图 =====

/// 一对类别柱（名称, 值）。
type Pair = (String, f64);

/// 分类柱状图（MZ.bars 直译：槽宽 = 图宽/n、柱 = 槽×0.64 左偏 0.18、
/// max = 数据×1.15、柱顶数值、底部类别、一条底线）。含负值时零线内移、
/// 负柱向下（G_π / 边际可为负）。
fn bar_chart(ui: &Ui, rect: Rect, pairs: &[Pair], unit: &str) {
    let p = ui.painter_at(rect);
    if pairs.is_empty() {
        placeholder(&p, rect, "暂无数据");
        return;
    }
    let plot = Rect::from_min_max(
        pos2(rect.left() + BR_L, rect.top() + BR_T),
        pos2(rect.right() - BR_R, rect.bottom() - BR_B),
    );
    let has_neg = pairs.iter().any(|(_, v)| *v < 0.0);
    let pos_max = pairs
        .iter()
        .map(|(_, v)| *v)
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let neg_min = if has_neg {
        pairs.iter().map(|(_, v)| *v).fold(0.0_f64, f64::min)
    } else {
        0.0
    };
    let top = pos_max * 1.15;
    let span = top - neg_min;
    let y = |v: f64| plot.bottom() - plot.height() * ((v - neg_min) / span) as f32;
    let zero_y = y(0.0_f64);

    // 底线（有负值 = 零线内移，样机底线位置让位给负柱）。
    p.line_segment(
        [pos2(plot.left(), zero_y), pos2(plot.right(), zero_y)],
        Stroke::new(HAIR_W, GRID_C),
    );
    let n = pairs.len() as f32;
    let bw = plot.width() / n;
    let slot = |i: usize| plot.left() + bw * i as f32;
    for (i, (label, v)) in pairs.iter().enumerate() {
        let bx = slot(i) + bw * 0.18;
        let bwid = bw * 0.64;
        let vy = y(*v);
        let (bar_top, bar_h) = if *v >= 0.0 {
            (vy, zero_y - vy)
        } else {
            (zero_y, vy - zero_y)
        };
        p.rect_filled(
            Rect::from_min_size(pos2(bx, bar_top), vec2(bwid, bar_h.max(1.0))),
            0.0,
            INK_C,
        );
        // 柱顶数值（正柱在上、负柱在下缘）。
        p.text(
            pos2(
                bx + bwid * 0.5,
                if *v >= 0.0 { bar_top - 3.0 } else { vy + 3.0 },
            ),
            if *v >= 0.0 {
                Align2::CENTER_BOTTOM
            } else {
                Align2::CENTER_TOP
            },
            fmt_qv(*v, unit),
            style::label_xs(),
            INK_C,
        );
        // 底部类别（槽宽内省略）。
        cat_label(
            ui,
            &p,
            pos2(slot(i) + bw * 0.5, rect.bottom() - 5.0),
            label,
            bw,
        );
    }
}

/// 回合轴柱图（f_t）：每回合一柱 + t* 竖虚线 + 读数（产品 77）；柱数 > 14 不
/// 画柱顶数值、类别刻度每 ⌈n/8⌉ 个一个（旧库 barChart 回合轴口径）。
fn round_bar_chart(ui: &Ui, rect: Rect, values: &[f64], t_disp: Option<f32>, read: Option<&str>) {
    let p = ui.painter_at(rect);
    if values.is_empty() {
        placeholder(&p, rect, "暂无数据");
        return;
    }
    let plot = Rect::from_min_max(
        pos2(rect.left() + BR_L, rect.top() + BR_T),
        pos2(rect.right() - BR_R, rect.bottom() - BR_B),
    );
    let max = values.iter().cloned().fold(0.0_f64, f64::max).max(1e-9) * 1.15;
    let y = |v: f64| plot.bottom() - plot.height() * ((v / max) as f32);
    let n = values.len();
    let bw = plot.width() / n as f32;
    let show_vals = n <= 14;
    let label_every = (n as f32 / 8.0).ceil().max(1.0) as usize;
    for (i, v) in values.iter().enumerate() {
        let bx = plot.left() + bw * i as f32 + bw * 0.18;
        let by = y(*v);
        p.rect_filled(
            Rect::from_min_size(pos2(bx, by), vec2(bw * 0.64, plot.bottom() - by)),
            0.0,
            INK_C,
        );
        if show_vals {
            p.text(
                pos2(bx + bw * 0.32, by - 3.0),
                Align2::CENTER_BOTTOM,
                fmt_qv(*v, ""),
                style::label_xs(),
                INK_C,
            );
        }
        if i % label_every == 0 && i + 1 != n {
            p.text(
                pos2(plot.left() + bw * (i as f32 + 0.5), rect.bottom() - 5.0),
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                style::label_xs(),
                style::DIM,
            );
        }
    }
    // 右下轴题并入末回合号（A10「回合24」口径；末位不另摆刻度免重叠）。
    p.text(
        pos2(plot.right(), rect.bottom() - 5.0),
        Align2::RIGHT_CENTER,
        format!("回合 {n}"),
        style::label_xs(),
        style::DIM,
    );
    p.line_segment(
        [
            pos2(plot.left(), plot.bottom()),
            pos2(plot.right(), plot.bottom()),
        ],
        Stroke::new(HAIR_W, GRID_C),
    );
    // t* 竖虚线 + 读数（槽中心；柱图无连续曲线，交点圆点不画——留审见验收文档）。
    if let Some(t) = t_disp {
        if (1.0..=n as f32).contains(&t) {
            let tx = plot.left() + bw * (t - 0.5);
            for sh in Shape::dashed_line(
                &[pos2(tx, plot.top()), pos2(tx, plot.bottom())],
                Stroke::new(HAIR_W, MID_C),
                3.0,
                3.0,
            ) {
                p.add(sh);
            }
            p.text(
                pos2(tx + 4.0, plot.top() + 9.0),
                Align2::LEFT_CENTER,
                format!("t* {}", t.round() as i32),
                style::label_xs(),
                MID_C,
            );
            if let Some(label) = read {
                let v = interp_at(values, t);
                p.text(
                    pos2(tx + 6.0, y(v) - 8.0),
                    Align2::LEFT_CENTER,
                    label,
                    style::label_xs(),
                    MID_C,
                );
            }
        }
    }
}

/// 底部类别标签（槽宽内单行省略，居中）。
fn cat_label(ui: &Ui, p: &egui::Painter, center: Pos2, text: &str, max_w: f32) {
    let full = p.layout_no_wrap(text.to_owned(), style::label_xs(), style::DIM);
    let g = if full.size().x <= max_w {
        full
    } else {
        crate::widgets::browse::elided(ui, text, style::label_xs(), style::DIM, max_w)
    };
    p.galley(
        pos2(center.x - g.size().x * 0.5, center.y - g.size().y * 0.5),
        g,
        style::DIM,
    );
}

/// 图区占位文案（未启用 / 无数据，灰字居中——生产路径无 unwrap，不 panic）。
fn placeholder(p: &egui::Painter, rect: Rect, text: &str) {
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        style::label(),
        style::DIM,
    );
}

/// A.css 折线/柱/数值 #000（= style::INK，具名保持样式出处可读）。
const INK_C: Color32 = style::INK;

// ===== 十二张接线 =====

/// 卡片骨架（A10：上边框 + 标题 + 右上 F 编号 + 右上「＋」+ 副标题读数 + 图区）。
/// 返回「＋」点击（`zoomable = false` 不画钮，放大态由调用方自行摆「−」）。
pub(super) fn chart_card(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    badge: &str,
    read: &str,
    zoomable: bool,
) -> Option<egui::Response> {
    let p = ui.painter_at(rect);
    // 上边框线落在整物理像素行（坑 #47 口径）。
    p.line_segment(
        [
            pos2(rect.left(), rect.top() + 0.5),
            pos2(rect.right(), rect.top() + 0.5),
        ],
        Stroke::new(HAIR_W, style::INK),
    );
    let head_y = rect.top() + 1.0 + CARD_PAD_TOP + CARD_TITLE_H * 0.5;
    let zoom_x = rect.right() - ZOOM_BTN_W * 0.5;
    let badge_w = {
        let g = p.layout_no_wrap(badge.to_owned(), style::label_xs(), style::DIM);
        let w = g.size().x;
        p.galley(
            pos2(
                zoom_x - ZOOM_BTN_W * 0.5 - 6.0 - w,
                head_y - g.size().y * 0.5,
            ),
            g,
            style::DIM,
        );
        w
    };
    // 标题（Medium 字重；宽到 F 徽标 / ＋ 钮之前截断）。
    let title_max = (rect.right() - badge_w - 6.0 - ZOOM_BTN_W - rect.left() - 8.0).max(40.0);
    let tg =
        crate::widgets::browse::elided(ui, title, style::label_strong(), style::INK, title_max);
    p.galley(
        pos2(rect.left(), head_y - tg.size().y * 0.5),
        tg,
        style::INK,
    );
    // 副标题读数（`.kz-read` 700 字重）。
    let read_y = rect.top() + 1.0 + CARD_PAD_TOP + CARD_TITLE_H + CARD_READ_GAP + CARD_READ_H * 0.5;
    p.text(
        pos2(rect.left(), read_y),
        Align2::LEFT_CENTER,
        read,
        style::label_strong(),
        style::INK,
    );

    let plus = zoomable.then(|| {
        let hr = Rect::from_center_size(pos2(zoom_x, head_y), Vec2::new(ZOOM_BTN_W, 16.0));
        let resp = ui.interact(
            hr,
            ui.scope_id().with(("an_zoom", title)),
            egui::Sense::click(),
        );
        p.text(
            pos2(zoom_x, head_y),
            Align2::CENTER_CENTER,
            "＋",
            style::label_strong(),
            if resp.hovered() {
                style::INK
            } else {
                style::DIM
            },
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("放大 {title}"))
        });
        resp
    });
    plus
}

/// 图区矩形（卡内骨架扣除头部）。
pub(super) fn card_body_rect(rect: Rect) -> Rect {
    Rect::from_min_max(
        pos2(
            rect.left(),
            rect.top()
                + 1.0
                + CARD_PAD_TOP
                + CARD_TITLE_H
                + CARD_READ_GAP
                + CARD_READ_H
                + CARD_BODY_GAP,
        ),
        pos2(rect.right(), rect.bottom()),
    )
}

/// 副标题读数（十二张逐张；数值取 M-16 显示帧插值——读数过渡到新值）。
pub(super) fn chart_read(idx: usize, d: &ChartInputs, t_round: u32) -> String {
    let def = &CHART_DEFS[idx];
    match def.kind {
        Kind::LineS => format!("S{} = {}", t_round, fmt_pct(at_round(&d.s, t_round))),
        Kind::BarRounds => {
            let (bi, bv) =
                d.f.iter()
                    .enumerate()
                    .fold(
                        (0usize, 0.0_f64),
                        |(a, av), (i, &v)| if v > av { (i, v) } else { (a, av) },
                    );
            format!("峰值 f{} = {}", bi + 1, fmt_pct(bv))
        }
        Kind::LineH => format!("h{} = {}", t_round, fmt_num(at_round(&d.h, t_round))),
        Kind::LineR => format!("R{} = {} 回合", t_round, fmt_num(at_round(&d.r, t_round))),
        Kind::BarQuant => format!("q = {:.2} · t_q = {}", d.q, d.quant[0].round() as i64),
        Kind::BarBeta => {
            let bmax = d.beta.iter().cloned().fold(0.0_f64, f64::max);
            format!("β_max = {}", fmt_pct(bmax))
        }
        Kind::BarStrat => format!("G_old = {} 回合", fmt_signed(d.strat[1])),
        Kind::BarMargin => {
            let m = d.margin.iter().cloned().fold(f64::MIN, f64::max);
            if d.margin.is_empty() {
                "—".to_owned()
            } else {
                format!("最大 {} 回合", fmt_signed(m))
            }
        }
        Kind::BarHand => {
            let p0 = d.hand.first().cloned().unwrap_or(0.0);
            format!("max A_k = {}", fmt_pct(p0))
        }
        Kind::LineRetrieval => match &d.retrieval {
            Some((_, search)) => format!(
                "t_s = {} · S{} = {}",
                d.ts,
                t_round,
                fmt_pct(at_round(search, t_round))
            ),
            None => "未启用 · 在节 4 开启检索".to_owned(),
        },
        Kind::LineUnion => match &d.union {
            Some(s) => format!("S{} = {}", t_round, fmt_pct(at_round(s, t_round))),
            None => "未启用 · 在节 4 开启多路线".to_owned(),
        },
        Kind::BarEff => format!("η_Z* = {}", fmt_num(d.eff[1])),
    }
}

/// 画第 idx 张图的本体（图型分发；`t_disp` = t* 显示值，M-16 中随插值移动）。
pub(super) fn draw_chart(ui: &Ui, rect: Rect, idx: usize, d: &ChartInputs, t_disp: f32) {
    let def = &CHART_DEFS[idx];
    let t_line = (t_disp >= 1.0).then_some(t_disp);
    match def.kind {
        Kind::LineS => line_chart(
            ui,
            rect,
            &[LineSpec {
                values: &d.s,
                dashed: false,
            }],
            t_line,
            Some(&fmt_pct(interp_at(&d.s, t_disp))),
        ),
        Kind::BarRounds => round_bar_chart(
            ui,
            rect,
            &d.f,
            t_line,
            Some(&fmt_pct(interp_at(&d.f, t_disp))),
        ),
        Kind::LineH => line_chart(
            ui,
            rect,
            &[LineSpec {
                values: &d.h,
                dashed: false,
            }],
            t_line,
            Some(&fmt_num(interp_at(&d.h, t_disp))),
        ),
        Kind::LineR => line_chart(
            ui,
            rect,
            &[LineSpec {
                values: &d.r,
                dashed: false,
            }],
            t_line,
            Some(&format!("{} 回合", fmt_num(interp_at(&d.r, t_disp)))),
        ),
        Kind::BarQuant => bar_chart(
            ui,
            rect,
            &[
                ("t_q".to_owned(), d.quant[0]),
                ("t50".to_owned(), d.quant[1]),
                ("t70".to_owned(), d.quant[2]),
                ("t90".to_owned(), d.quant[3]),
                ("CTE".to_owned(), d.quant[4]),
            ],
            "",
        ),
        Kind::BarBeta => bar_chart(
            ui,
            rect,
            &d.beta
                .iter()
                .zip(d.beta_labels.iter())
                .map(|(v, l)| (l.clone(), *v))
                .collect::<Vec<Pair>>(),
            "%",
        ),
        Kind::BarStrat => bar_chart(
            ui,
            rect,
            &[
                ("不调度".to_owned(), d.strat[0]),
                ("旧·全留".to_owned(), d.strat[1]),
                ("新·留 c".to_owned(), d.strat[2]),
            ],
            " 回合",
        ),
        Kind::BarMargin => bar_chart(
            ui,
            rect,
            &d.margin
                .iter()
                .zip(d.margin_labels.iter())
                .map(|(v, l)| (l.clone(), *v))
                .collect::<Vec<Pair>>(),
            " 回合",
        ),
        Kind::BarHand => bar_chart(
            ui,
            rect,
            &d.hand
                .iter()
                .zip(d.hand_labels.iter())
                .map(|(v, l)| (l.clone(), *v))
                .collect::<Vec<Pair>>(),
            "%",
        ),
        Kind::LineRetrieval => match &d.retrieval {
            Some((base, search)) => line_chart(
                ui,
                rect,
                &[
                    LineSpec {
                        values: base,
                        dashed: true,
                    },
                    LineSpec {
                        values: search,
                        dashed: false,
                    },
                ],
                t_line,
                Some(&fmt_pct(interp_at(search, t_disp))),
            ),
            None => line_chart(ui, rect, &[], None, None),
        },
        Kind::LineUnion => match &d.union {
            Some(s) => line_chart(
                ui,
                rect,
                &[LineSpec {
                    values: s,
                    dashed: false,
                }],
                t_line,
                Some(&fmt_pct(interp_at(s, t_disp))),
            ),
            None => line_chart(ui, rect, &[], None, None),
        },
        Kind::BarEff => bar_chart(
            ui,
            rect,
            &[
                ("η_D".to_owned(), d.eff[0]),
                ("η_Z*".to_owned(), d.eff[1]),
                ("1/(1+C_b)".to_owned(), d.eff[2]),
                ("1/(1+C_b^phys)".to_owned(), d.eff[3]),
            ],
            "%",
        ),
    }
}
