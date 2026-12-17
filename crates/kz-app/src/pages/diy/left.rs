//! 左栏表单（T77 三栏，Y1–Y4）：批次 b 四模式全量——
//! - Common{单位|指令}：批次 a 面（01–07 全控件，见 T77 批次 a §3 对照表）；
//! - 总部 Location：照样机 location.png 分节（01 五国模板芯片 + 自定义 / 02 图片 /
//!   03 英文名称 / 04 血量 / 05 名称与正文 / 06 高级 / 07 署名），控件范围 =
//!   旧版 diy.js 总部可见集（group 6 无 data-only 位 + 徽记缩放 L720）；
//! - 闪卡 Flash：6 色圆点（样机色值）+ 陆军/空军/指令段钮 + 兵种/国家（旧版
//!   data-only=common,flash）+ 02 图片 / 03 卡名与设置（字色段钮）/
//!   04 数值 / 05 词条与稀有 / 06 高级（与 common 同集）/ 07 署名；
//! - 模板预设 Preset：任务书 T78 四节结构（01 国标与底色 / 02 种类 / 03 词条 /
//!   04 角标），与旧版 presetKind 单选不同——保存时在右栏命名浮层选类型（偏差留审）。
//!
//! 模式切换 = 旧版 setMode 语义（单 state 切模板，[`super::state::apply_mode`]）；
//! 总部 / 闪卡 / 模板预设三枚批次 b 解锁。控件样式全走 style.rs token（黑白灰
//! #105）；布局分节照样机 11。所有非按钮几何过 [`pixel::snap`]（坑 #47/#48）。

use egui::{vec2, Align2, Color32, Pos2, Rect, RichText, Sense, Stroke};

use kz_core::diy::{
    DiyCardFull, DiyRarity, DiyTemplateKind, FlashBranch, FlashColor, DIY_KEYWORDS, SET_ICONS,
    VALID_CARD_TYPES,
};
use kz_core::Nation;

use super::state::{
    apply_mode, DiyEditorState, LocChipSel, Mode, ModeTarget, PresetSlot, LOC_CHIPS,
};
use crate::style;
use crate::widgets::num_field::{self, NumField};
use crate::widgets::pixel;
use crate::widgets::text::underline;

/// 本帧左栏动作上报（mod.rs / app.rs 消费）。
#[derive(Debug, Default, PartialEq, Eq)]
pub enum LeftAction {
    #[default]
    None,
    /// 「选择插画」→ app.rs rfd 文件对话框（T40 流程复用）。
    PickArt,
    /// 预设输入图上传（Preset 模式；槽位见 [`super::state::PresetSlot`]）。
    PickPresetImg(super::state::PresetSlot),
    /// 导入 DIY 压缩包（T79）→ app.rs rfd 选文件 → 后台整包导入。
    ZipImport,
    /// 导出 DIY 压缩包（T79）→ app.rs rfd 保存 → store 整包导出。
    ZipExport,
}

/// 左栏一帧（内容本体；滚动与面板内边距由 [`super::DiyPage`] 编排）。
/// 边距 = 样机 `.iw-l .iw-scr` padding：20px 24px 24px 32px。
pub fn show(ui: &mut egui::Ui, st: &mut DiyEditorState) -> LeftAction {
    let mut action = LeftAction::None;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 32,
            right: 24,
            top: 20,
            bottom: 24,
        })
        .show(ui, |ui| {
            action = left_content(ui, st);
        });
    action
}

fn left_content(ui: &mut egui::Ui, st: &mut DiyEditorState) -> LeftAction {
    let mut action = LeftAction::None;
    let now = ui.ctx().time();

    // DIY 压缩包（T79，样机 11 左栏顶）：小标题 + 导入 / 导出两枚边框钮。
    // 全模式常驻（压缩包是库级操作，不随编辑模式）。
    ui.label(RichText::new("DIY 压缩包").font(style::label_strong()));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let w = ((ui.available_width() - 8.0) / 2.0).max(30.0);
        if zip_btn(ui, w, "导入", "导入 DIY 压缩包") {
            action = LeftAction::ZipImport;
        }
        if zip_btn(ui, w, "导出", "导出 DIY 压缩包") {
            action = LeftAction::ZipExport;
        }
    });
    ui.add_space(14.0);

    // 页头（Y1：题 = 当前模式；副标 = 模式英文 · 尺寸）。
    ui.label(RichText::new(st.mode.label()).font(style::detail_name_font()));
    ui.label(
        RichText::new(match st.mode {
            Mode::Common(_) => "COMMON · 1000×1404",
            Mode::Location => "LOCATION · 1000×1404",
            Mode::Flash => "FLASH · 1000×1404",
            Mode::Preset => "PRESET · 本地模板库",
        })
        .font(style::label_small())
        .color(style::DIM),
    );
    ui.add_space(12.0);

    // 模式切换行（四枚全可点；单 state 切模板——setMode 语义）。
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let mut want = None;
        // 四枚等宽（宽 = 行宽 − 3×gap，÷4；逐钮 available_width 会越算越窄）。
        let w = ((ui.available_width() - 3.0 * 8.0) / 4.0).max(30.0);
        let targets = [
            ("单位 / 指令", ModeTarget::Common),
            ("总部", ModeTarget::Location),
            ("闪卡", ModeTarget::Flash),
            ("模板预设", ModeTarget::Preset),
        ];
        for (label, target) in targets {
            let on = match target {
                ModeTarget::Common => matches!(st.mode, Mode::Common(_)),
                ModeTarget::Location => st.mode == Mode::Location,
                ModeTarget::Flash => st.mode == Mode::Flash,
                ModeTarget::Preset => st.mode == Mode::Preset,
            };
            if seg_fixed(ui, w, label, on, true, "") && !on {
                want = Some(target);
            }
        }
        if let Some(t) = want {
            let m = apply_mode(&mut st.card.template, t);
            st.mode = m;
            if matches!(m, Mode::Common(_)) {
                normalize_card_type(st);
            }
            st.mark_dirty(now);
            ui.ctx().request_repaint();
        }
    });
    ui.add_space(16.0);

    // 表单动作与压缩包钮同帧命中不可能（不同区域），zip 钮优先上报。
    let form_action = match st.mode {
        Mode::Common(_) => common_form(ui, st, now),
        Mode::Location => location_form(ui, st, now),
        Mode::Flash => flash_form(ui, st, now),
        Mode::Preset => preset_form(ui, st),
    };
    if action != LeftAction::None {
        action
    } else {
        form_action
    }
}

// ===== Common（批次 a 面，单位|指令） =====

fn common_form(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) -> LeftAction {
    let mut action = LeftAction::None;

    // 01 模板与兵种 ------------------------------------------------------
    group(
        ui,
        "01",
        "模板与兵种",
        "单位 / 指令 / 总部 / 闪卡",
        |ui| {
            // 单位 / 指令段钮（common 模式内二选一）。
            let is_unit = matches!(st.mode, Mode::Common(k) if k == DiyTemplateKind::Unit);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let w = (ui.available_width() - 8.0) / 2.0;
                let mut pick = None;
                if seg_fixed(ui, w, "单位", is_unit, true, "") && !is_unit {
                    pick = Some(DiyTemplateKind::Unit);
                }
                if seg_fixed(ui, w, "指令", !is_unit, true, "") && is_unit {
                    pick = Some(DiyTemplateKind::Order);
                }
                if let Some(k) = pick {
                    st.mode = Mode::Common(k);
                    st.card.template = k;
                    normalize_card_type(st);
                    st.mark_dirty(now);
                    ui.ctx().request_repaint();
                }
            });
            ui.add_space(6.0);
            // 兵种 + 国家两列（兵种候选随模板过滤；越界值回退首项）。
            normalize_card_type(st);
            type_nation_row(ui, st, now);
        },
    );
    action = mid_sections(ui, st, now, action, true);
    action
}

// ===== 总部（样机 location.png 分节） =====

fn location_form(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) -> LeftAction {
    let mut action = LeftAction::None;

    // 01 模板：五国芯片 + 自定义 ------------------------------------------
    group(ui, "01", "模板", "套国家 + 英文名占位", |ui| {
        ui.label(
            RichText::new("国家模板")
                .font(style::label())
                .color(style::DIM),
        );
        ui.add_space(2.0);
        let mut pick: Option<LocChipSel> = None;
        // 两行：五国芯片一行 3 枚、一行 2 枚 + 自定义（等宽按 3 列算）。
        for row in 0..2usize {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                for c in 0..3usize {
                    let i = row * 3 + c;
                    let Some((label, sel)) = chip_at(i) else {
                        break;
                    };
                    let on = st.loc_chip == sel;
                    let w = ((ui.available_width() - 2.0 * 6.0) / 3.0).max(30.0);
                    if seg_fixed(ui, w, label, on, true, "") && !on {
                        pick = Some(sel);
                    }
                }
            });
        }
        if let Some(sel) = pick {
            st.loc_chip = sel;
            if sel > 0 {
                let (_, nation, eng) = LOC_CHIPS[sel - 1];
                st.card.nation = nation;
                st.card.english_name = eng.to_owned();
            }
            st.mark_dirty(now);
            ui.ctx().request_repaint();
        }
    });

    // 02 图片（同 common 三滑杆） -----------------------------------------
    let mut picked = false;
    group(ui, "02", "图片", "拖动 / 滚轮", |ui| {
        picked = art_section(ui, st, now);
    });
    if picked {
        action = LeftAction::PickArt;
    }

    // 03 英文名称 ---------------------------------------------------------
    group(ui, "03", "英文名称", "字体随国家推导", |ui| {
        if name_field(ui, "diy_eng_name", "英文名", &mut st.card.english_name, 60) {
            st.mark_dirty(now);
        }
        ui.label(
            RichText::new("字体随国家（Ger/Eng/Jap/Sov/Usa）· 字号 = 卡名字号 + 120（40–300）")
                .font(style::label_small())
                .color(style::MUTED2),
        );
    });

    // 04 数值：总部血量 ----------------------------------------------------
    group(
        ui,
        "04",
        "数值",
        "血量按国家遮罩裁切，数字居中",
        |ui| {
            let mut hp = f64::from(st.card.hq_defense);
            if num_row(ui, "diy_hq_hp", "总部血量", &mut hp, 0.0, 999.0, 1.0) {
                st.card.hq_defense = hp.round().clamp(0.0, 999.0) as u16;
                st.mark_dirty(now);
            }
        },
    );

    // 05 名称与正文 --------------------------------------------------------
    group(ui, "05", "名称与正文", "", |ui| {
        if name_field(ui, "diy_name", "名称", &mut st.card.name, 60) {
            st.mark_dirty(now);
        }
        if num_row(
            ui,
            "diy_name_size",
            "字号",
            &mut st.card.layout.name_size,
            20.0,
            200.0,
            1.0,
        ) {
            st.mark_dirty(now);
        }
        if num_row(
            ui,
            "diy_name_ls",
            "字距",
            &mut st.card.layout.name_latin_offset,
            -20.0,
            40.0,
            1.0,
        ) {
            st.mark_dirty(now);
        }
        if text_field(ui, "diy_text", "卡牌正文", &mut st.card.text, 2000) {
            st.mark_dirty(now);
        }
    });

    // 06 高级折叠（旧版 location 可见集；遮罩受「启用遮罩」闸） -------------
    group(ui, "06", "高级", "总部版式", |ui| {
        egui::CollapsingHeader::new(
            RichText::new("展开：位置 / 缩放 / 遮罩 / 正文").font(style::label()),
        )
        .id_salt("diy_adv_loc")
        .default_open(false)
        .show(ui, |ui| {
            if check_row(ui, st.card.layout.show_number, "显示卡号") {
                st.card.layout.show_number = !st.card.layout.show_number;
                st.mark_dirty(now);
            }
            if check_row(ui, st.card.layout.text_custom, "正文 # 标记加粗") {
                st.card.layout.text_custom = !st.card.layout.text_custom;
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_text_size",
                "正文大小",
                &mut st.card.layout.text_size,
                20.0,
                120.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_text_off",
                "正文偏移",
                &mut st.card.layout.text_offset,
                -200.0,
                200.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_sym_h",
                "符号高度",
                &mut st.card.layout.symbol_height,
                -100.0,
                100.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_overall",
                "整体高度",
                &mut st.card.layout.overall_height,
                -100.0,
                100.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            // 白徽记偏移（旧版 L468-472 用 categoryOffset——总部特殊行为）。
            if num_row(
                ui,
                "diy_cat_h",
                "种类 H",
                &mut st.card.layout.category_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_cat_v",
                "种类 V",
                &mut st.card.layout.category_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            // 遮罩偏移（L463-467）+ 缩放。
            if num_row(
                ui,
                "diy_emb_h",
                "徽记 H",
                &mut st.card.layout.country_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_emb_v",
                "徽记 V",
                &mut st.card.layout.country_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_country_scale",
                "徽记缩放",
                &mut st.card.layout.country_scale,
                0.0,
                3.0,
                0.05,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_icon_h",
                "角标 H",
                &mut st.card.layout.set_icon_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_icon_v",
                "角标 V",
                &mut st.card.layout.set_icon_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            // 「启用遮罩」= show_country（旧版 L463-467：遮罩受 showCountry 闸；
            // 白徽记不受闸、恒画——T76 复刻口径，样机「显示国徽」开关无渲染
            // 闸门，不落死控件，偏差留审）。
            if check_row(ui, st.card.layout.show_country, "启用遮罩") {
                st.card.layout.show_country = !st.card.layout.show_country;
                st.mark_dirty(now);
            }
        });
    });

    // 07 署名 --------------------------------------------------------------
    group(ui, "07", "作者署名", "", |ui| {
        footer_section(ui, st, now);
    });

    action
}

/// 网格序号 → (标签, 选中值)：0..4 = LOC_CHIPS，5 = 自定义（两行三列，末位）。
fn chip_at(i: usize) -> Option<(&'static str, LocChipSel)> {
    if i == 5 {
        return Some(("自定义", 0));
    }
    LOC_CHIPS.get(i).map(|c| (c.0, i + 1))
}

// ===== 闪卡（6 色圆点 + 分支段钮） =====

fn flash_form(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) -> LeftAction {
    let mut action = LeftAction::None;

    // 01 模板：色点 + 分支段钮 + 兵种 / 国家 ------------------------------
    group(ui, "01", "模板", "闪卡颜色 / 分支 / 兵种", |ui| {
        // 6 色圆点（金/红/绿/蓝/黑/青，选中描边；样机色值）。
        ui.label(
            RichText::new("闪卡颜色")
                .font(style::label())
                .color(style::DIM),
        );
        ui.add_space(2.0);
        let mut pick_color = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
            for c in [
                FlashColor::Gold,
                FlashColor::Red,
                FlashColor::Green,
                FlashColor::Blue,
                FlashColor::Black,
                FlashColor::Cyan,
            ] {
                let on = st.card.flash_color == c;
                if color_dot(ui, flash_dot_color(c), on, c.as_str()) {
                    pick_color = Some(c);
                }
            }
        });
        if let Some(c) = pick_color {
            st.card.flash_color = c;
            st.mark_dirty(now);
        }
        ui.add_space(8.0);
        // 陆军 / 空军 / 指令段钮（flash_branch 字段；渲染框架分支由兵种推导
        // ——diy.js frameAsset L112-124，字段仅存档，kz-media 同口径）。
        ui.label(RichText::new("分支").font(style::label()).color(style::DIM));
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            let mut pick = None;
            let w = (ui.available_width() - 2.0 * 8.0) / 3.0;
            for b in [FlashBranch::Land, FlashBranch::Air, FlashBranch::Command] {
                let on = st.card.flash_branch == b;
                if seg_fixed(ui, w, b.as_str(), on, true, "") && !on {
                    pick = Some(b);
                }
            }
            if let Some(b) = pick {
                st.card.flash_branch = b;
                st.mark_dirty(now);
            }
        });
        ui.add_space(6.0);
        type_nation_row(ui, st, now);
    });
    action = mid_sections(ui, st, now, action, true);
    action
}

/// 闪卡色点 → UI 色值（样机 flash.png 色块）。
fn flash_dot_color(c: FlashColor) -> Color32 {
    match c {
        FlashColor::Gold => Color32::from_rgb(0xd8, 0xb2, 0x5a),
        FlashColor::Red => Color32::from_rgb(0xb4, 0x45, 0x3f),
        FlashColor::Green => Color32::from_rgb(0x4d, 0x7a, 0x4a),
        FlashColor::Blue => Color32::from_rgb(0x3f, 0x5f, 0x8f),
        FlashColor::Black => Color32::from_rgb(0x2f, 0x33, 0x30),
        FlashColor::Cyan => Color32::from_rgb(0x3f, 0x7f, 0x7f),
    }
}

/// 色点（直径 20；选中 = 1.5px ink 描边 + 1px 间隔环）。
fn color_dot(ui: &mut egui::Ui, color: Color32, on: bool, a11y: &str) -> bool {
    let d = 22.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(d, d), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("闪卡颜色 {a11y}"),
        )
    });
    let p = ui.painter();
    let c = rect.center();
    let r = d / 2.0 - if on { 3.5 } else { 0.0 };
    p.circle_filled(c, r, color);
    if on {
        p.circle_stroke(c, d / 2.0 - 0.5, Stroke::new(1.0, style::INK));
        p.circle_stroke(c, d / 2.0 - 3.0, Stroke::new(1.0, style::INK));
    }
    resp.clicked()
}

// ===== Common / Flash 共用 02–07（旧版两模式 data-only 集一致） =====

fn mid_sections(
    ui: &mut egui::Ui,
    st: &mut DiyEditorState,
    now: f64,
    mut action: LeftAction,
    flash: bool,
) -> LeftAction {
    // 02 图片 ------------------------------------------------------------
    let mut picked = false;
    group(ui, "02", "图片", "拖动 / 滚轮", |ui| {
        picked = art_section(ui, st, now);
    });
    if picked {
        action = LeftAction::PickArt;
    }

    // 03 卡名与设置 ------------------------------------------------------
    group(ui, "03", "卡名与设置", "", |ui| {
        if name_field(ui, "diy_name", "卡名", &mut st.card.name, 60) {
            st.mark_dirty(now);
        }
        if num_row(
            ui,
            "diy_name_size",
            "字号",
            &mut st.card.layout.name_size,
            20.0,
            200.0,
            1.0,
        ) {
            st.mark_dirty(now);
        }
        if num_row(
            ui,
            "diy_name_ls",
            "字距",
            &mut st.card.layout.name_latin_offset,
            -20.0,
            40.0,
            1.0,
        ) {
            st.mark_dirty(now);
        }
        if flash {
            // 闪卡字色 白字 / 黑字段钮（flashText white / black）。
            ui.label(RichText::new("字色").font(style::label()).color(style::DIM));
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                let mut pick = None;
                let w = (ui.available_width() - 8.0) / 2.0;
                for t in [
                    kz_core::diy::FlashText::White,
                    kz_core::diy::FlashText::Black,
                ] {
                    let on = st.card.flash_text == t;
                    let label = match t {
                        kz_core::diy::FlashText::White => "白字",
                        kz_core::diy::FlashText::Black => "黑字",
                    };
                    if seg_fixed(ui, w, label, on, true, "") && !on {
                        pick = Some(t);
                    }
                }
                if let Some(t) = pick {
                    st.card.flash_text = t;
                    st.mark_dirty(now);
                }
            });
            if checkbox(ui, "英文·D-DAY", st.card.layout.name_dday) {
                st.card.layout.name_dday = !st.card.layout.name_dday;
                st.mark_dirty(now);
            }
        } else {
            // 卡名色 深 / 浅 双色块（nameColor 二值；深 = name_color_deep）。
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("卡名色")
                        .font(style::label())
                        .color(style::DIM),
                );
                // 右对齐双色块（with_layout(Center) 在 ∞ 高内容里坐标成 NaN——坑
                // #29 族；改占位手绘）。
                let w = ui.available_width().max(72.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::Button,
                        true,
                        "卡名色 切换".to_owned(),
                    )
                });
                let deep = st.card.layout.name_color_deep;
                let (mut light_click, mut deep_click) = (false, false);
                for (i, (label, on)) in [("浅", !deep), ("深", deep)].iter().enumerate() {
                    let r = Rect::from_min_size(
                        rect.right_top() - vec2((2 - i) as f32 * 38.0, 0.0),
                        vec2(36.0, 24.0),
                    );
                    let cell = ui.allocate_rect(r, Sense::click());
                    cell.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::Button,
                            true,
                            format!("卡名色 {label}"),
                        )
                    });
                    let pp = ui.painter_at(r);
                    if *on {
                        pp.rect_filled(r, 0.0, style::INK);
                    }
                    pixel::stroke_rect(
                        &pp,
                        r,
                        Stroke::new(1.0, style::HAIR),
                        egui::StrokeKind::Inside,
                    );
                    pp.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        *label,
                        style::label(),
                        if *on { style::ON_INK } else { style::INK },
                    );
                    if cell.clicked() {
                        if *label == "深" {
                            deep_click = true;
                        } else {
                            light_click = true;
                        }
                    }
                }
                if deep_click {
                    st.card.layout.name_color_deep = true;
                    st.mark_dirty(ui.ctx().time());
                }
                if light_click {
                    st.card.layout.name_color_deep = false;
                    st.mark_dirty(ui.ctx().time());
                }
            });
            if checkbox(ui, "英文·D-DAY", st.card.layout.name_dday) {
                st.card.layout.name_dday = !st.card.layout.name_dday;
                st.mark_dirty(now);
            }
        }
    });

    // 04 数值 ------------------------------------------------------------
    group(ui, "04", "数值", "留空 = 卡面不画", |ui| {
        opt_grid(ui, st, now);
    });

    // 05 词条与稀有 ------------------------------------------------------
    group(ui, "05", "正文 / 词条 / 稀有", "", |ui| {
        if text_field(ui, "diy_text", "卡牌正文", &mut st.card.text, 2000) {
            st.mark_dirty(now);
        }
        // 词条 chips（15 个点击开关；旧版 KEYWORDS 顺序；5 列换行）。
        ui.add_space(4.0);
        ui.label(RichText::new("词条").font(style::label()).color(style::DIM));
        ui.add_space(2.0);
        let mut toggle: Option<&'static str> = None;
        // 手动 5 列换行（Grid 在自绘滚动内容里 max_rect=∞ 会算出 NaN——坑 #29）。
        for row in DIY_KEYWORDS.chunks(5) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for kw in row {
                    let on = st.card.keywords.iter().any(|k| k == kw);
                    if chip(ui, kw, on) {
                        toggle = Some(kw);
                    }
                }
            });
        }
        if let Some(kw) = toggle {
            if st.card.keywords.iter().any(|k| k == kw) {
                st.card.keywords.retain(|k| k != kw);
            } else {
                st.card.keywords.push(kw.to_owned());
            }
            st.mark_dirty(now);
        }
        ui.add_space(6.0);
        // 稀有度段钮（默认普通——T73 拍板）。
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            let mut pick = None;
            let w = (ui.available_width() - 3.0 * 8.0) / 4.0;
            for r in [
                DiyRarity::Normal,
                DiyRarity::Limited,
                DiyRarity::Special,
                DiyRarity::Elite,
            ] {
                let on = st.card.rarity == r;
                if seg_fixed(ui, w, r.as_str(), on, true, "") && !on {
                    pick = Some(r);
                }
            }
            if let Some(r) = pick {
                st.card.rarity = r;
                st.mark_dirty(now);
            }
        });
        if num_row(
            ui,
            "diy_kw_h",
            "词条高度",
            &mut st.card.layout.keyword_height,
            -50.0,
            50.0,
            1.0,
        ) {
            st.mark_dirty(now);
        }
        let set_current = st.card.set_icon.clone();
        field_select(
            ui,
            "扩展包角标",
            set_current.as_str(),
            &SET_ICONS,
            |v| {
                st.card.set_icon = (*v).to_owned();
                st.mark_dirty(now);
            },
        );
    });

    // 06 高级折叠 --------------------------------------------------------
    group(ui, "06", "高级", "", |ui| {
        egui::CollapsingHeader::new(
            RichText::new("展开：位置 / 缩放 / 色条 / 正文").font(style::label()),
        )
        .id_salt("diy_adv")
        .default_open(false)
        .show(ui, |ui| {
            if check_row(ui, st.card.layout.show_number, "显示卡号") {
                st.card.layout.show_number = !st.card.layout.show_number;
                st.mark_dirty(now);
            }
            if check_row(ui, st.card.layout.text_custom, "正文 # 标记加粗") {
                st.card.layout.text_custom = !st.card.layout.text_custom;
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_text_size",
                "正文大小",
                &mut st.card.layout.text_size,
                20.0,
                120.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_text_off",
                "正文偏移",
                &mut st.card.layout.text_offset,
                -200.0,
                200.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_sym_h",
                "符号高度",
                &mut st.card.layout.symbol_height,
                -100.0,
                100.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_overall",
                "整体高度",
                &mut st.card.layout.overall_height,
                -100.0,
                100.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_cat_scale",
                "种类缩放",
                &mut st.card.layout.category_scale,
                0.0,
                3.0,
                0.05,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_cat_h",
                "种类 H",
                &mut st.card.layout.category_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_cat_v",
                "种类 V",
                &mut st.card.layout.category_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_icon_scale",
                "角标缩放",
                &mut st.card.layout.set_icon_scale,
                0.0,
                3.0,
                0.05,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_icon_h",
                "角标 H",
                &mut st.card.layout.set_icon_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_icon_v",
                "角标 V",
                &mut st.card.layout.set_icon_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_emb_h",
                "徽记 H",
                &mut st.card.layout.country_offset_x,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if num_row(
                ui,
                "diy_emb_v",
                "徽记 V",
                &mut st.card.layout.country_offset_y,
                -500.0,
                500.0,
                1.0,
            ) {
                st.mark_dirty(now);
            }
            if check_row(ui, st.card.layout.show_country, "显示徽记") {
                st.card.layout.show_country = !st.card.layout.show_country;
                st.mark_dirty(now);
            }
            if check_row(ui, st.card.layout.show_category, "显示种类") {
                st.card.layout.show_category = !st.card.layout.show_category;
                st.mark_dirty(now);
            }
            if check_row(ui, st.card.layout.bar_show, "国标底色条") {
                st.card.layout.bar_show = !st.card.layout.bar_show;
                st.mark_dirty(now);
            }
            if rgb_row(ui, &mut st.card.layout.bar_rgb) {
                st.mark_dirty(now);
            }
        });
    });

    // 07 作者署名 --------------------------------------------------------
    group(ui, "07", "作者署名", "", |ui| {
        footer_section(ui, st, now);
    });

    action
}

/// 02 图片节本体（选择插画 + 三滑杆；common / location / flash 共用）。
/// 返回 = 「选择插画」是否被点（调用方转 LeftAction::PickArt——闭包借用约束）。
fn art_section(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "选择插画".to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered();
    if hover {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "选择插画",
        style::label(),
        style::INK,
    );
    let picked = resp.clicked();
    let name: String = if st.art_name.is_empty() {
        "未选择插画".to_owned()
    } else {
        st.art_name.clone()
    };
    ui.label(
        RichText::new(name)
            .font(style::label_small())
            .color(style::MUTED2),
    );
    ui.add_space(6.0);
    if num_row(
        ui,
        "diy_off_x",
        "水平偏移",
        &mut st.card.layout.offset_x,
        -300.0,
        300.0,
        1.0,
    ) {
        st.mark_dirty(now);
    }
    if num_row(
        ui,
        "diy_off_y",
        "竖直偏移",
        &mut st.card.layout.offset_y,
        -500.0,
        300.0,
        1.0,
    ) {
        st.mark_dirty(now);
    }
    if num_row(
        ui,
        "diy_art_scale",
        "插画缩放",
        &mut st.card.layout.art_scale,
        0.2,
        3.0,
        0.05,
    ) {
        st.mark_dirty(now);
    }
    // 插画高度（旧版 diy.js L691「插画高度」number，artHeight 0.2–3 步 0.05——
    // T77 漏项，需求方 2026-12-17 实机补齐）。
    if num_row(
        ui,
        "diy_art_height",
        "插画高度",
        &mut st.card.layout.art_height,
        0.2,
        3.0,
        0.05,
    ) {
        st.mark_dirty(now);
    }
    picked
}

/// 兵种 + 国家两列（01 组共用；兵种候选按 unit / 全集——location / flash 不
/// 过滤指令集，越界值由 normalize 回退）。
fn type_nation_row(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) {
    ui.columns(2, |cols| {
        let unit = matches!(st.mode, Mode::Common(k) if k == DiyTemplateKind::Unit);
        let types = types_for(unit);
        let cur_type = st.card.card_type.clone();
        field_select(&mut cols[0], "兵种", cur_type.as_str(), &types, |v| {
            st.card.card_type = (*v).to_owned();
            st.mark_dirty(now);
        });
        let cur_nat = nation_label(st.card.nation);
        field_select(&mut cols[1], "国家", cur_nat, &NATION_LABELS, |v| {
            if let Some(n) = parse_nation(v) {
                st.card.nation = n;
                st.mark_dirty(now);
            }
        });
    });
}

/// 07 署名节本体（全模式共用）。
fn footer_section(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) {
    if check_row(ui, st.card.layout.show_footer, "显示署名") {
        st.card.layout.show_footer = !st.card.layout.show_footer;
        st.mark_dirty(now);
    }
    if num_row(
        ui,
        "diy_footer_size",
        "字号",
        &mut st.card.layout.footer_size,
        8.0,
        40.0,
        1.0,
    ) {
        st.mark_dirty(now);
    }
    if name_field(
        ui,
        "diy_footer_text",
        "署名",
        &mut st.card.layout.footer_text,
        60,
    ) {
        st.mark_dirty(now);
    }
    if num_row(
        ui,
        "diy_footer_x",
        "X",
        &mut st.card.layout.footer_offset_x,
        -500.0,
        500.0,
        1.0,
    ) {
        st.mark_dirty(now);
    }
    if num_row(
        ui,
        "diy_footer_y",
        "Y",
        &mut st.card.layout.footer_offset_y,
        -500.0,
        500.0,
        1.0,
    ) {
        st.mark_dirty(now);
    }
}

// ===== 模板预设（T78 任务书四节结构） =====

fn preset_form(ui: &mut egui::Ui, st: &mut DiyEditorState) -> LeftAction {
    let mut action = LeftAction::None;

    // 01 国标与底色 ------------------------------------------------------
    let mut picked: Option<PresetSlot> = None;
    group(
        ui,
        "01",
        "国标与底色",
        "bar 型保存用当前 RGB",
        |ui| {
            if rgb_row(ui, &mut st.card.layout.bar_rgb) {
                st.mark_dirty(ui.ctx().time());
            }
            // 当前色块预览。
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            let [r, g, b] = st.card.layout.bar_rgb;
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_rgb(r, g, b));
            pixel::stroke_rect(
                &ui.painter().clone(),
                rect,
                Stroke::new(1.0, style::HAIR),
                egui::StrokeKind::Inside,
            );
            ui.add_space(4.0);
            if upload_btn(
                ui,
                "上传底色图",
                st.preset.bar_img.as_ref().map(|i| &i.name),
            ) {
                picked = Some(PresetSlot::Bar);
            }
        },
    );

    // 02 种类 ------------------------------------------------------------
    group(
        ui,
        "02",
        "种类",
        "默认取官方 category 横切图中间格",
        |ui| {
            num_row(
                ui,
                "diy_preset_type_h",
                "H",
                &mut st.preset.type_h,
                -500.0,
                500.0,
                1.0,
            );
            num_row(
                ui,
                "diy_preset_type_v",
                "V",
                &mut st.preset.type_v,
                -500.0,
                500.0,
                1.0,
            );
            num_row(
                ui,
                "diy_preset_type_scale",
                "缩放",
                &mut st.preset.type_scale,
                0.0,
                2.0,
                0.05,
            );
            if upload_btn(
                ui,
                "上传种类图标",
                st.preset.type_img.as_ref().map(|i| &i.name),
            ) {
                picked = Some(PresetSlot::Type);
            }
        },
    );

    // 03 词条折叠 --------------------------------------------------------
    group(ui, "03", "词条", "", |ui| {
        egui::CollapsingHeader::new(RichText::new("展开：词条文本 / 图标").font(style::label()))
            .id_salt("diy_preset_kw")
            .default_open(true)
            .show(ui, |ui| {
                name_field(
                    ui,
                    "diy_preset_kw_text",
                    "词条名",
                    &mut st.preset.kw_text,
                    80,
                );
                name_field(
                    ui,
                    "diy_preset_kw_abbr",
                    "英文 / 缩写",
                    &mut st.preset.kw_abbr,
                    40,
                );
                if upload_btn(
                    ui,
                    "上传词条图标",
                    st.preset.kw_img.as_ref().map(|i| &i.name),
                ) {
                    picked = Some(PresetSlot::Keyword);
                }
            });
    });

    // 04 角标折叠 --------------------------------------------------------
    group(ui, "04", "角标", "", |ui| {
        egui::CollapsingHeader::new(
            RichText::new("展开：位置 / 缩放 / 角标图").font(style::label()),
        )
        .id_salt("diy_preset_corner")
        .default_open(true)
        .show(ui, |ui| {
            num_row(
                ui,
                "diy_preset_corner_h",
                "H",
                &mut st.preset.corner_h,
                -500.0,
                500.0,
                1.0,
            );
            num_row(
                ui,
                "diy_preset_corner_v",
                "V",
                &mut st.preset.corner_v,
                -500.0,
                500.0,
                1.0,
            );
            num_row(
                ui,
                "diy_preset_corner_scale",
                "缩放",
                &mut st.preset.corner_scale,
                0.0,
                2.0,
                0.05,
            );
            if upload_btn(
                ui,
                "上传角标",
                st.preset.corner_img.as_ref().map(|i| &i.name),
            ) {
                picked = Some(PresetSlot::Corner);
            }
        });
    });

    if let Some(slot) = picked {
        action = LeftAction::PickPresetImg(slot);
    }

    // 说明灰字（T78 右栏同款口径——预设应用语义见右栏说明）。
    ui.label(
        RichText::new(
            "四节输入在右栏「保存当前模板」时按所选类型取值：国标取当前 RGB，种类 / 角标取各自上传图，词条取词条名。",
        )
        .font(style::label_small())
        .color(style::MUTED2),
    );

    action
}

/// 上传钮（边框钮 + 文件名灰字回显；样式同「选择插画」）。
fn upload_btn(ui: &mut egui::Ui, label: &str, name: Option<&String>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, label.to_owned())
    });
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        style::INK,
    );
    let echo = name.cloned().unwrap_or_else(|| "未选择图片".to_owned());
    ui.label(
        RichText::new(echo)
            .font(style::label_small())
            .color(style::MUTED2),
    );
    resp.clicked()
}

// ===== 布局件 =====

/// 节容器（kz-dg：题行 + 内容；节间 28px）。
fn group(ui: &mut egui::Ui, num: &str, title: &str, hint: &str, body: impl FnOnce(&mut egui::Ui)) {
    group_header(ui, num, title, hint);
    body(ui);
    ui.add_space(28.0);
}

/// 节题行：`01 模板与兵种  副注`（h3：<b>序</b>题 + dim 副注单行）。
fn group_header(ui: &mut egui::Ui, num: &str, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(num).font(style::label_strong()));
        ui.label(RichText::new(title).font(style::label_strong()));
        if !hint.is_empty() {
            ui.label(
                RichText::new(hint)
                    .font(style::label_small())
                    .color(style::DIM),
            );
        }
    });
    ui.add_space(8.0);
}

/// 段钮（kz-seg4/seg2 口径：28px 高、1px hair 描边、选中黑底反白）。定宽变体。
/// DIY 压缩包边框钮（T79；1px hair 描边 + 悬停反色，样机 11「导入/导出」口径；
/// a11y 名独立于钮面文案——kittest 按名唯一定位）。
fn zip_btn(ui: &mut egui::Ui, w: f32, label: &str, a11y: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, a11y.to_owned())
    });
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        style::INK,
    );
    resp.clicked()
}

fn seg_fixed(
    ui: &mut egui::Ui,
    w: f32,
    label: &str,
    on: bool,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(30.0), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let clicked = resp.clicked();
    let hovered = resp.hovered();
    let p = ui.painter();
    let hover = hovered && enabled;
    if on {
        p.rect_filled(rect, 0.0, style::INK);
    } else if hover {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, if on { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if on || hover {
            style::ON_INK
        } else if enabled {
            style::INK
        } else {
            style::MUTED2
        },
    );
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip);
    }
    enabled && clicked
}

/// 关键词 chip（词条开关；选中黑底；48×24）。
fn chip(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 24.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, format!("词条 {label}"))
    });
    let p = ui.painter_at(rect);
    if on {
        p.rect_filled(rect, 0.0, style::INK);
    }
    pixel::stroke_rect(
        &p,
        rect,
        Stroke::new(1.0, if on { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if on { style::ON_INK } else { style::INK },
    );
    resp.clicked()
}

/// 勾选（egui Checkbox 自带无障碍标签，kittest 按标签点击）。返回是否被点。
fn checkbox(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let mut v = on;
    ui.checkbox(&mut v, label);
    v != on
}

/// 勾选行（高级折叠 / 署名内）：返回是否被点（调用方翻转 + mark_dirty）。
fn check_row(ui: &mut egui::Ui, on: bool, label: &str) -> bool {
    checkbox(ui, label, on)
}

/// 数值滑杆行（Y4 NumField 簇）。返回是否被改（mark_dirty 由调用方处理）。
#[allow(clippy::too_many_arguments)]
fn num_row(
    ui: &mut egui::Ui,
    salt: &'static str,
    label: &str,
    v: &mut f64,
    min: f64,
    max: f64,
    step: f64,
) -> bool {
    let before = *v;
    // NumField 内部用 with_layout(Center)——在自绘滚动内容（max_rect.y=∞）里会把
    // 行框撑到 ∞ 高、坐标成 NaN（坑 #29 族）。包一层有限高的 child 再调。
    let w = ui.available_width().max(40.0);
    ui.allocate_ui_with_layout(
        vec2(w, 52.0),
        egui::Layout::top_down(egui::Align::Min),
        |child| {
            NumField::new(v, salt, label)
                .range(min, max)
                .step(step)
                .decimals(if step < 1.0 { 2 } else { 0 })
                .show(child);
        },
    );
    *v != before
}

/// 下拉字段（kz-field 口径：dim 标签 + 下划线值文本 + Popup::menu；cards
/// sidebar 排序钮同式）。选中即回调（回调内自行 mark_dirty）。
fn field_select<T: PartialEq + Copy + std::fmt::Display>(
    ui: &mut egui::Ui,
    label: &str,
    current: T,
    options: &[T],
    mut on_pick: impl FnMut(&T),
) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).font(style::label()).color(style::DIM));
        ui.add_space(4.0);
        let resp = ui.add(
            egui::Button::new(
                RichText::new(current.to_string())
                    .font(style::label())
                    .color(style::INK),
            )
            .frame(false),
        );
        underline(ui, &resp, style::INK);
        egui::Popup::menu(&resp).show(|ui| {
            for o in options {
                if ui.selectable_label(*o == current, o.to_string()).clicked() {
                    on_pick(o);
                    ui.close();
                }
            }
        });
    });
}

/// 单行文本字段（下划线式；max_chars = 输入侧截断，与保存侧 normalized 同口径）。
fn name_field(
    ui: &mut egui::Ui,
    salt: &'static str,
    label: &str,
    buf: &mut String,
    max_chars: usize,
) -> bool {
    ui.label(RichText::new(label).font(style::label()).color(style::DIM));
    ui.add_space(4.0);
    let before = buf.clone();
    let id = ui.make_persistent_id(salt);
    let resp = ui.add(
        egui::TextEdit::singleline(buf)
            .id(id)
            .desired_width(ui.available_width())
            .font(style::label())
            .frame(egui::Frame::NONE),
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::TextInput,
            true,
            format!("{label} 输入"),
        )
    });
    underline(ui, &resp, style::INK);
    if *buf != before {
        if buf.chars().count() > max_chars {
            *buf = buf.chars().take(max_chars).collect();
        }
        true
    } else {
        false
    }
}

/// 多行正文字段（≤2000）。
fn text_field(
    ui: &mut egui::Ui,
    salt: &'static str,
    label: &str,
    buf: &mut String,
    max_chars: usize,
) -> bool {
    ui.label(RichText::new(label).font(style::label()).color(style::DIM));
    ui.add_space(4.0);
    let before = buf.clone();
    let id = ui.make_persistent_id(salt);
    // 多行 TextEdit 会撑满剩余高度——在自绘滚动内容（max_rect.y=∞）里直接把
    // 光标推到 ∞（坑 #29 族）；包有限高 child。
    let w = ui.available_width().max(60.0);
    let resp = ui
        .allocate_ui_with_layout(
            vec2(w, 72.0),
            egui::Layout::top_down(egui::Align::Min),
            |child| {
                child.add(
                    egui::TextEdit::multiline(buf)
                        .id(id)
                        .desired_width(w)
                        .desired_rows(3)
                        .font(style::label())
                        .frame(egui::Frame::NONE),
                )
            },
        )
        .inner;
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::TextInput,
            true,
            format!("{label} 输入"),
        )
    });
    underline(ui, &resp, style::INK);
    if *buf != before {
        if buf.chars().count() > max_chars {
            *buf = buf.chars().take(max_chars).collect();
        }
        true
    } else {
        false
    }
}

/// 国标底色条 RGB 三输入（0–255；diy.js barRgb 文本框的结构化等价）。
fn rgb_row(ui: &mut egui::Ui, rgb: &mut [u8; 3]) -> bool {
    ui.label(
        RichText::new("底色 RGB")
            .font(style::label())
            .color(style::DIM),
    );
    ui.add_space(4.0);
    let before = *rgb;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
        for (i, name) in ["R", "G", "B"].iter().enumerate() {
            ui.label(RichText::new(*name).font(style::label()).color(style::DIM));
            let mut f = f64::from(rgb[i]);
            let resp = num_field::value_input_flow(
                ui,
                ui.make_persistent_id(("diy_bar_rgb", i)),
                &mut f,
                0.0,
                255.0,
                0,
                46.0,
                28.0,
                true,
            );
            // 无障碍名（kittest 可及性检查：TextInput 无名即 panic；预设页 01
            // 节常开渲染这三个框）。
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::TextInput,
                    true,
                    format!("底色 RGB {name} 输入"),
                )
            });
            rgb[i] = f.round().clamp(0.0, 255.0) as u8;
        }
    });
    *rgb != before
}

// ===== 04 数值：可空字段 =====

/// 可空数值槽位（费用 / 行动费 / 攻 / 防；None = 卡面不画）。
#[derive(Clone, Copy, PartialEq, Debug)]
enum OptSlot {
    Cost,
    ActionCost,
    Attack,
    Defense,
}

/// 04 数值全表（salt / 标签 / 槽位；diy.js group 4 顺序）。
const OPT_FIELDS: [(OptSlot, &str, &str); 4] = [
    (OptSlot::Cost, "diy_cost", "费用"),
    (OptSlot::ActionCost, "diy_act", "行动费"),
    (OptSlot::Attack, "diy_atk", "攻击"),
    (OptSlot::Defense, "diy_def", "防御"),
];

fn slot_get(slot: OptSlot, card: &DiyCardFull) -> Option<u8> {
    match slot {
        OptSlot::Cost => card.cost,
        OptSlot::ActionCost => card.action_cost,
        OptSlot::Attack => card.attack,
        OptSlot::Defense => card.defense,
    }
}

fn slot_set(slot: OptSlot, card: &mut DiyCardFull, v: Option<u8>) {
    match slot {
        OptSlot::Cost => card.cost = v,
        OptSlot::ActionCost => card.action_cost = v,
        OptSlot::Attack => card.attack = v,
        OptSlot::Defense => card.defense = v,
    }
}

/// 2×2 可空数值格。None 态 = 「未填（卡面不画）」+「填写」链接；Some 态 =
/// NumField + 「清空」链接（旧版 number 输入清空即 null 的等价 UI）。
fn opt_grid(ui: &mut egui::Ui, st: &mut DiyEditorState, now: f64) {
    let mut edits: Vec<(OptSlot, Option<u8>)> = Vec::new();
    let values: [Option<u8>; 4] = [
        slot_get(OPT_FIELDS[0].0, &st.card),
        slot_get(OPT_FIELDS[1].0, &st.card),
        slot_get(OPT_FIELDS[2].0, &st.card),
        slot_get(OPT_FIELDS[3].0, &st.card),
    ];
    // 手动两列（Grid 在自绘滚动内容里 max_rect=∞ 会算出 NaN——坑 #29）。
    for (row, pair) in OPT_FIELDS.chunks(2).enumerate() {
        ui.columns(2, |cols| {
            for (c, (slot, salt, label)) in pair.iter().enumerate() {
                let i = row * 2 + c;
                let val = values[i];
                opt_cell(&mut cols[c], *slot, salt, label, val, &mut edits);
            }
        });
        ui.add_space(8.0);
    }
    for (slot, v) in edits {
        slot_set(slot, &mut st.card, v);
        st.mark_dirty(now);
    }
}

/// 04 数值单元格（可空数值：标题行 + NumField 或「未填」占位）。
#[allow(clippy::too_many_arguments)]
fn opt_cell(
    ui: &mut egui::Ui,
    slot: OptSlot,
    salt: &'static str,
    label: &str,
    val: Option<u8>,
    edits: &mut Vec<(OptSlot, Option<u8>)>,
) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).font(style::label()).color(style::DIM));
            // 右对齐清空 / 填写钮（with_layout(Center) 在 ∞ 高内容里坐标成 NaN
            // ——坑 #29 族；改占位手绘）。
            let w = ui.available_width().max(30.0);
            let (rect, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
            let (text, fill) = if val.is_some() {
                ("清空", false)
            } else {
                ("填写", true)
            };
            let btn_r = Rect::from_min_size(
                Pos2::new(rect.right() - 30.0, rect.center().y - 9.0),
                vec2(30.0, 18.0),
            );
            let r = ui.allocate_rect(btn_r, Sense::click());
            r.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    true,
                    format!("{text} {label}"),
                )
            });
            let pp = ui.painter_at(btn_r);
            pp.text(
                btn_r.center(),
                Align2::CENTER_CENTER,
                text,
                style::label_xs(),
                if r.hovered() { style::INK } else { style::DIM },
            );
            if r.clicked() {
                edits.push((slot, if fill { Some(0) } else { None }));
            }
        });
        if let Some(v0) = val {
            // NumField 有限高包裹（同 num_row，∞ 高内容里 Center 行框成 NaN）。
            let mut f = f64::from(v0);
            let cw = ui.available_width().max(40.0);
            ui.allocate_ui_with_layout(
                vec2(cw, 52.0),
                egui::Layout::top_down(egui::Align::Min),
                |child| {
                    NumField::new(&mut f, salt, label)
                        .range(0.0, 99.0)
                        .step(1.0)
                        .decimals(0)
                        .show(child);
                },
            );
            let nv = f.round().clamp(0.0, 99.0) as u8;
            if nv != v0 {
                edits.push((slot, Some(nv)));
            }
        } else {
            ui.label(
                RichText::new("未填（卡面不画）")
                    .font(style::label_small())
                    .color(style::MUTED2),
            );
        }
    });
}

// ===== 兵种 / 国家候选 =====

/// 兵种候选（diy.js typesFor L32-36）：单位 = 5 种、指令 = 指令 / 反制。
fn types_for(unit: bool) -> Vec<&'static str> {
    VALID_CARD_TYPES
        .iter()
        .copied()
        .filter(|t| {
            let command = matches!(*t, "指令" | "反制");
            if unit {
                !command
            } else {
                command
            }
        })
        .collect()
}

/// 模板切换后兵种回退（updateTypeOptions：候选集不含当前值 → 首项）。
fn normalize_card_type(st: &mut DiyEditorState) {
    let unit = matches!(st.mode, Mode::Common(k) if k == DiyTemplateKind::Unit);
    let types = types_for(unit);
    if !types.contains(&st.card.card_type.as_str()) {
        st.card.card_type = types[0].to_owned();
    }
}

/// 下拉显示用 11 国短名（diy.js NATIONS.name 顺序）。
const NATION_LABELS: [&str; 11] = [
    "德国",
    "英国",
    "日本",
    "苏联",
    "美国",
    "法国",
    "意大利",
    "波兰",
    "芬兰",
    "澳新",
    "中立",
];

fn nation_label(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "德国",
        Nation::UnitedKingdom => "英国",
        Nation::Japan => "日本",
        Nation::SovietUnion => "苏联",
        Nation::UnitedStates => "美国",
        Nation::France => "法国",
        Nation::Italy => "意大利",
        Nation::Poland => "波兰",
        Nation::Finland => "芬兰",
        Nation::Anzac => "澳新",
        Nation::Neutral => "中立",
    }
}

fn parse_nation(label: &str) -> Option<Nation> {
    Some(match label {
        "德国" => Nation::Germany,
        "英国" => Nation::UnitedKingdom,
        "日本" => Nation::Japan,
        "苏联" => Nation::SovietUnion,
        "美国" => Nation::UnitedStates,
        "法国" => Nation::France,
        "意大利" => Nation::Italy,
        "波兰" => Nation::Poland,
        "芬兰" => Nation::Finland,
        "澳新" => Nation::Anzac,
        "中立" => Nation::Neutral,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_for_matches_diy_js() {
        let unit = types_for(true);
        assert_eq!(
            unit,
            vec![
                "步兵单位",
                "坦克单位",
                "火炮单位",
                "战斗机单位",
                "轰炸机单位"
            ]
        );
        let order = types_for(false);
        assert_eq!(order, vec!["指令", "反制"]);
    }

    #[test]
    fn nation_labels_roundtrip() {
        for label in NATION_LABELS {
            let n = parse_nation(label).expect("标签应可解析");
            assert_eq!(nation_label(n), label);
        }
        assert_eq!(NATION_LABELS.len(), 11, "diy.js 11 国");
    }

    #[test]
    fn normalize_resets_out_of_set_type() {
        let mut st = DiyEditorState::default();
        st.card.card_type = "反制".to_owned();
        normalize_card_type(&mut st);
        assert_eq!(st.card.card_type, "步兵单位", "单位候选不含反制 → 回退首项");
        st.mode = Mode::Common(DiyTemplateKind::Order);
        normalize_card_type(&mut st);
        assert_eq!(st.card.card_type, "指令", "指令候选首项");
    }

    #[test]
    fn opt_fields_cover_group4() {
        assert_eq!(OPT_FIELDS.len(), 4);
        let st = DiyEditorState::default();
        assert_eq!(slot_get(OptSlot::Cost, &st.card), Some(1));
        assert_eq!(slot_get(OptSlot::ActionCost, &st.card), Some(0));
    }

    /// 总部芯片序号全覆盖（0 = 自定义 + 五国）；标签与占位一对一。
    #[test]
    fn loc_chips_cover_all_slots() {
        assert_eq!(chip_at(0), Some(("莫斯科", 1)));
        assert_eq!(chip_at(4), Some(("仰光", 5)));
        assert_eq!(chip_at(5), Some(("自定义", 0)));
        assert_eq!(chip_at(6), None);
    }

    /// 闪卡色点 UI 色值 = 样机色值（T78 任务书给定六值）。
    #[test]
    fn flash_dot_colors_match_mockup() {
        assert_eq!(flash_dot_color(FlashColor::Gold).r(), 0xd8);
        assert_eq!(flash_dot_color(FlashColor::Black).g(), 0x33);
        assert_eq!(flash_dot_color(FlashColor::Cyan).b(), 0x7f);
    }
}
