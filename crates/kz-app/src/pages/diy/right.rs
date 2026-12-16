//! 右栏（T77 步骤 3，Y8–Y12 + T78 模板库）：批次 b 全量——
//! - 卡模式（common / location / flash）：导入码块、国家图标条（NationGrid）、
//!   动作钮组、**版本历史**（v{n} 降序 + 时间 + 当前版本绿点；点击 → confirm 回滚）、
//!   **DIY 库**（N 张 + 缩略行 + 模板标签 + 载入 / 删 + ＋新卡）；
//! - 预设模式：**本地模板库**（kz-store diy_templates：bar=色块 / type,corner=图 /
//!   keyword=词 + 名称 + 类型标签 + 应用 / 删除[confirm]）+「保存当前模板」
//!   （命名浮层）+ 导入 / 导出预设（T79 占位禁用）+ 说明灰字。
//!
//! 纹理缓存：缩略 / 预设图由页面 [`super::DiyPage`] 持有（[`RightCtx`] 借出），
//! 按码 / id 命中；文件缺失用 `data/diy-assets/placeholder.jpg`。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use egui::{vec2, Align2, Color32, Pos2, Rect, RichText, Sense, Stroke};

use kz_core::diy::{DiyCardFull, DiyPresetKind, DiyTemplatePreset};
use kz_core::Nation;
use kz_media::CardMedia;

use super::state::{DiyEditorState, SaveState};
use crate::style;
use crate::widgets::nation_grid::{NationGrid, NationRow};
use crate::widgets::pixel;

/// 本帧右栏动作上报（mod.rs 编排）。
#[derive(Debug, Default, PartialEq, Eq)]
pub enum RightAction {
    #[default]
    None,
    /// 保存到 DIY 库（等最新帧出缩略图 → store 落库）。
    Save,
    /// 复制导入码（剪贴板 + toast）。
    CopyCode,
    /// 重新发号（diy_card_next_code 换码；偏差留审）。
    NewCode,
    /// 打开预览浮层（全屏显示当前纹理）。
    Preview,
    /// ＋新卡（清空默认 + 发新码 + fit）。
    NewCard,
    /// 载入 DIY 库卡（全字段回填 + fit + 渲染）。
    LoadCard(String),
    /// 删 DIY 库卡（→ confirm → 软删）。
    AskDeleteCard(String),
    /// 回滚版本（→ confirm → revert，生成新版本）。
    AskRevert(u32),
    /// 应用模板预设（bar/keyword/type/corner 四语义）。
    ApplyPreset(String),
    /// 删除模板预设（→ confirm → 硬删）。
    AskDeletePreset(String),
    /// 打开「保存当前模板」命名浮层。
    SavePresetOpen,
    /// 导出 PNG（T79）：app.rs rfd 保存 → 等最新帧 → 1000×1404 落盘。
    ExportPng,
    /// 打包 DIY zip（T79）：app.rs rfd 保存 → store 整包导出落盘。
    ExportZip,
}

/// 右栏帧级上下文（页面借出：纹理缓存 / DIY 文件根 / 占位图 / 版本号表）。
pub struct RightCtx<'a> {
    /// DIY 库缩略纹理缓存（码 → 纹理；页面持有跨帧复用）。
    pub thumb_tex: &'a mut BTreeMap<String, egui::TextureHandle>,
    /// 预设图预览纹理缓存（id → 纹理）。
    pub preset_tex: &'a mut BTreeMap<String, egui::TextureHandle>,
    /// 各卡最新版本号（码 → v{n}）。
    pub versions_of: &'a BTreeMap<String, u32>,
    /// DIY 文件根（无库 = None）。
    pub diy_root: Option<&'a Path>,
    /// 占位图路径（缩略 / 预设图缺失）。
    pub placeholder: &'a Path,
    /// egui 上下文（纹理加载）。
    pub ctx: &'a egui::Context,
}

/// 右栏一帧。`icon_dir` = 国家图标目录（App 装配注入）。
pub fn show(
    ui: &mut egui::Ui,
    st: &mut DiyEditorState,
    media: &mut CardMedia,
    icon_dir: &std::path::Path,
    rctx: RightCtx<'_>,
) -> RightAction {
    let mut action = RightAction::None;
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 24,
            right: 32,
            top: 20,
            bottom: 24,
        })
        .show(ui, |ui| {
            if st.mode == super::state::Mode::Preset {
                action = preset_side(ui, st, rctx);
            } else {
                action = card_side(ui, st, media, icon_dir, rctx);
            }
        });
    action
}

// ===== 卡模式右栏（Y8–Y12） =====

fn card_side(
    ui: &mut egui::Ui,
    st: &mut DiyEditorState,
    media: &mut CardMedia,
    icon_dir: &std::path::Path,
    mut rctx: RightCtx<'_>,
) -> RightAction {
    let mut action = RightAction::None;

    // 导入码块（Y8）。
    ui.label(
        RichText::new("IMPORT CODE")
            .font(style::label_xs())
            .color(style::DIM),
    );
    ui.add_space(4.0);
    // 等宽族在子集字体里为空（坑 #73 同源：界面只用 Proportional/medium 两族），
    // 码位用 Medium 字重 + 字距留白近似旧版 Consolas 口径；缺位回显 ASCII 连字符。
    // truncate：16 位码一行排不下时截断——不用默认换行（连续 ASCII 无断点会把
    // 滚动内容撑宽、整栏跟着放大，T78 存库 harness 实测踩中）。
    ui.add(
        egui::Label::new(
            RichText::new(if st.card.code.is_empty() {
                "-"
            } else {
                &st.card.code
            })
            .font(style::detail_name_font()),
        )
        .truncate(),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        if small_btn(ui, "复制导入码", "复制", st.save != SaveState::Saving).clicked() {
            action = RightAction::CopyCode;
        }
        let rec = small_btn(ui, "重新发号", "重新发号", st.save != SaveState::Saving);
        let rec_clicked = rec.clicked();
        rec.on_hover_text("换一个新导入码（旧码作废）");
        if rec_clicked {
            action = RightAction::NewCode;
        }
    });
    ui.add_space(10.0);
    // 保存态指示（旧版 statusOverride 口径）。
    ui.label(
        RichText::new(st.status_line())
            .font(style::label_small())
            .color(style::DIM),
    );
    // 分隔线（kz-code border-bottom hair）。
    hr(ui);
    ui.add_space(16.0);

    // 国家图标条（Y9：5×2 + 中立整行；选中黑底反白）。
    ui.label(RichText::new("国家 · 原版图标").font(style::label_strong()));
    ui.add_space(8.0);
    let mut selected = BTreeSet::new();
    selected.insert(st.card.nation);
    let rows = vec![
        NationRow {
            nations: vec![
                Nation::Germany,
                Nation::UnitedKingdom,
                Nation::Japan,
                Nation::SovietUnion,
                Nation::UnitedStates,
            ],
            wide: false,
            locked: false,
        },
        NationRow {
            nations: vec![
                Nation::France,
                Nation::Italy,
                Nation::Poland,
                Nation::Finland,
                Nation::Anzac,
            ],
            wide: false,
            locked: false,
        },
        NationRow {
            nations: vec![Nation::Neutral],
            wide: true,
            locked: false,
        },
    ];
    let grid = NationGrid {
        rows,
        selected: &selected,
        count: &|_| 0,
        tag: &|_| None,
        cell_h: 50.0,
        show_count: false,
    };
    let page_ctx = ui.ctx().clone();
    grid.show(ui, media, icon_dir, &mut |n| {
        if st.card.nation != n {
            st.card.nation = n;
            st.mark_dirty(page_ctx.time());
        }
    });
    ui.add_space(20.0);

    // 动作钮组（Y10）。
    ui.label(RichText::new("保存与导出").font(style::label_strong()));
    ui.add_space(8.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
        let saving = st.save == SaveState::Saving;
        // 保存 = 主钮（黑底长钮；保存中禁点——重复点无效）。
        if primary_btn(ui, "保存到 DIY 库", !saving) {
            action = RightAction::Save;
        }
        ui.add_space(8.0);
        // 导出 PNG（T79）：最新帧就绪后 1000×1404 落盘（等帧链在 mod.rs）。
        if secondary_btn(ui, "导出 PNG（1000×1404）", true).clicked() {
            action = RightAction::ExportPng;
        }
        ui.add_space(8.0);
        if secondary_btn(ui, "预览", true).clicked() {
            action = RightAction::Preview;
        }
        ui.add_space(8.0);
        // 打包 DIY zip（T79）：rfd 保存 → store 整包导出（app.rs）。
        if secondary_btn(ui, "打包 DIY zip", true).clicked() {
            action = RightAction::ExportZip;
        }
    });
    ui.add_space(24.0);

    // 版本历史（Y11 + T78）：v{n} 降序 + 时间 + 当前版本绿点。
    ui.label(RichText::new("版本历史").font(style::label_strong()));
    ui.add_space(2.0);
    ui.label(
        RichText::new("回滚生成新版本")
            .font(style::label_xs())
            .color(style::MUTED2),
    );
    ui.add_space(8.0);
    if st.card.code.is_empty() || st.versions.is_empty() {
        let empty = if st.card.code.is_empty() {
            "保存后显示版本"
        } else {
            "暂无版本"
        };
        ui.label(
            RichText::new(empty)
                .font(style::label_small())
                .color(style::MUTED2),
        );
    } else {
        let current = st.versions.first().map(|v| v.version).unwrap_or(0);
        for v in &st.versions {
            let is_cur = v.version == current;
            if version_row(ui, v.version, &v.created_at, is_cur) {
                action = RightAction::AskRevert(v.version);
            }
        }
    }
    ui.add_space(24.0);

    // DIY 库（Y12 + T78）：「DIY 库 N 张」节头 + ＋新卡（库节头）。
    let n = st.cards_cache.len();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("DIY 库 {n} 张")).font(style::label_strong()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_btn(ui, "＋新卡", "＋ 新卡", true).clicked() {
                action = RightAction::NewCard;
            }
        });
    });
    ui.add_space(8.0);
    if n == 0 {
        ui.label(
            RichText::new("DIY 库为空")
                .font(style::label_small())
                .color(style::MUTED2),
        );
    } else {
        ui.add_space(0.0);
        for card in st.cards_cache.clone() {
            let tex = thumb_texture(&card, &mut rctx);
            match lib_row(
                ui,
                &card,
                tex.as_ref(),
                rctx.versions_of.get(&card.code).copied(),
            ) {
                LibRowHit::None => {}
                LibRowHit::Load => action = RightAction::LoadCard(card.code.clone()),
                LibRowHit::Delete => action = RightAction::AskDeleteCard(card.code.clone()),
            }
        }
    }

    action
}

/// 版本行：`v{n}  HH:MM`（当前版本绿点标；点击 → 回滚 confirm）。
fn version_row(ui: &mut egui::Ui, version: u32, created_at: &str, current: bool) -> bool {
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("回滚版本 v{version}"),
        )
    });
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    let mut x = rect.left() + 10.0;
    if current {
        p.circle_filled(
            Pos2::new(x + 4.0, rect.center().y),
            4.0,
            Color32::from_rgb(0x4d, 0x7a, 0x4a),
        );
        x += 14.0;
    }
    p.text(
        Pos2::new(x, rect.center().y),
        Align2::LEFT_CENTER,
        format!("v{version}"),
        style::label_strong(),
        style::INK,
    );
    p.text(
        Pos2::new(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        hhmm(created_at),
        style::label_small(),
        style::DIM,
    );
    resp.clicked()
}

/// ISO 时刻 → HH:MM（旧版行 span 显示全串——右栏窄，取时分段；无 T 位回原串）。
fn hhmm(iso: &str) -> String {
    let t = iso.split('T').nth(1).unwrap_or(iso);
    let t = t.trim_end_matches('Z');
    t.chars().take(5).collect()
}

/// DIY 库行命中（删除优先——行内小钮盖在行点击区之上，同帧先判删）。
enum LibRowHit {
    None,
    Load,
    Delete,
}

/// DIY 库行：缩略图（22×30，缺省占位）+ 名称 + 「单位 · v3」标签 + 尾部「删」钮。
fn lib_row(
    ui: &mut egui::Ui,
    card: &DiyCardFull,
    tex: Option<&egui::TextureHandle>,
    version: Option<u32>,
) -> LibRowHit {
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("载入 {}", card.name),
        )
    });
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    // 缩略图 22×30（旧版 diy-lib-row img 口径）。
    let img_r = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(rect.left() + 4.0, rect.center().y - 15.0),
            vec2(22.0, 30.0),
        ),
        ui.ctx().pixels_per_point(),
    );
    if let Some(tex) = tex {
        p.image(
            tex.id(),
            img_r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        p.rect_filled(img_r, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        &p,
        img_r,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    // 名称（截断单行）+ 模板 · 版本标签。
    let name_x = img_r.right() + 8.0;
    let tag = match version {
        Some(v) => format!("{} · v{v}", DiyEditorState::template_label(card.template)),
        None => DiyEditorState::template_label(card.template).to_owned(),
    };
    p.text(
        Pos2::new(name_x, rect.center().y),
        Align2::LEFT_CENTER,
        ellipsize(&card.name, 12),
        style::label(),
        style::INK,
    );
    p.text(
        Pos2::new(rect.right() - 42.0, rect.center().y),
        Align2::RIGHT_CENTER,
        tag,
        style::label_xs(),
        style::DIM,
    );
    // 行尾「删」小钮（行点击区之上；命中即删，行点击作废）。
    let del_r = Rect::from_min_size(
        Pos2::new(rect.right() - 34.0, rect.center().y - 11.0),
        vec2(30.0, 22.0),
    );
    let del = ui.interact(
        del_r,
        egui::Id::unique(("diy_lib_del", &card.code)),
        Sense::click(),
    );
    del.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("删 {}", card.name),
        )
    });
    if del.hovered() {
        p.rect_filled(del_r, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        &p,
        del_r,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        del_r.center(),
        Align2::CENTER_CENTER,
        "删",
        style::label_xs(),
        style::INK,
    );
    if del.clicked() {
        return LibRowHit::Delete;
    }
    if resp.clicked() {
        return LibRowHit::Load;
    }
    LibRowHit::None
}

/// 单行截断（按字符数；右栏窄，超长省略号）。
fn ellipsize(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// 缩略纹理：码命中缓存 → 读盘解码（缓存）；缺文件 → 占位图纹理（也缓存）。
fn thumb_texture(card: &DiyCardFull, rctx: &mut RightCtx<'_>) -> Option<egui::TextureHandle> {
    if let Some(tex) = rctx.thumb_tex.get(&card.code) {
        return Some(tex.clone());
    }
    let bytes = card
        .thumb_rel
        .as_deref()
        .and_then(|rel| read_diy(rctx.diy_root, rel))
        .or_else(|| std::fs::read(rctx.placeholder).ok())?;
    let tex = CardMedia::texture_from_bytes(rctx.ctx, &format!("diy_thumb_{}", card.code), &bytes)?;
    rctx.thumb_tex.insert(card.code.clone(), tex.clone());
    Some(tex)
}

/// 预设预览纹理（type / corner 型；id 命中缓存）。
fn preset_texture(tpl: &DiyTemplatePreset, rctx: &mut RightCtx<'_>) -> Option<egui::TextureHandle> {
    if let Some(tex) = rctx.preset_tex.get(&tpl.id) {
        return Some(tex.clone());
    }
    let rel = tpl.image_rel.as_deref()?;
    let bytes = read_diy(rctx.diy_root, rel)?;
    let tex = CardMedia::texture_from_bytes(rctx.ctx, &format!("diy_preset_{}", tpl.id), &bytes)?;
    rctx.preset_tex.insert(tpl.id.clone(), tex.clone());
    Some(tex)
}

/// `diy/xxx` 相对路径读字节。
fn read_diy(root: Option<&Path>, rel: &str) -> Option<Vec<u8>> {
    let sub = rel.strip_prefix("diy/")?;
    std::fs::read(root?.join(sub)).ok()
}

// ===== 预设模式右栏（T78 本地模板库） =====

fn preset_side(ui: &mut egui::Ui, st: &mut DiyEditorState, mut rctx: RightCtx<'_>) -> RightAction {
    let mut action = RightAction::None;

    ui.label(
        RichText::new("TEMPLATE PRESETS")
            .font(style::label_xs())
            .color(style::DIM),
    );
    ui.label(RichText::new("本地模板库").font(style::detail_name_font()));
    ui.label(
        RichText::new("国标底色 / 种类 / 词条 / 角标")
            .font(style::label_small())
            .color(style::DIM),
    );
    ui.add_space(12.0);

    // 「保存当前模板」黑底钮（→ 命名浮层）。
    if primary_btn(ui, "保存当前模板", true) {
        action = RightAction::SavePresetOpen;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let w = (ui.available_width() - 8.0) / 2.0;
        let imp = secondary_fixed(ui, w, "导入预设");
        imp.on_hover_text("预设随 DIY 压缩包导入（左栏顶部）");
        let exp = secondary_fixed(ui, w, "导出预设");
        exp.on_hover_text("预设随 DIY 压缩包导出（左栏顶部）");
    });
    ui.add_space(16.0);

    // 预设列表。
    ui.horizontal(|ui| {
        ui.label(RichText::new("全部预设").font(style::label_strong()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("共 {} 条", st.presets.len()))
                    .font(style::label_xs())
                    .color(style::MUTED2),
            );
        });
    });
    ui.add_space(8.0);
    if st.presets.is_empty() {
        ui.label(
            RichText::new("还没有预设，先在上面保存一个。")
                .font(style::label_small())
                .color(style::MUTED2),
        );
    }
    for tpl in st.presets.clone() {
        if let Some(a) = preset_row(ui, &tpl, &mut rctx) {
            action = a;
        }
    }
    ui.add_space(16.0);

    // 说明灰字（旧版 presetSide 说明段）。
    ui.label(RichText::new("说明").font(style::label_strong()));
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "预设保存在 user.db，随备份 / zip 走；应用到卡时图片会复制到卡目录，删预设不影响旧卡。应用语义：国标 = 开底色条 + 取色；词条 = 追加去重；种类 / 角标 = 图复制 + 覆盖偏移缩放。",
        )
        .font(style::label_small())
        .color(style::MUTED2),
    );

    action
}

/// 预设行：预览（bar=色块 / type,corner=图 / keyword=词）+ 名称 + 类型标签 +
/// 应用 / 删除。返回动作。
fn preset_row(
    ui: &mut egui::Ui,
    tpl: &DiyTemplatePreset,
    rctx: &mut RightCtx<'_>,
) -> Option<RightAction> {
    let mut action = None;
    let w = ui.available_width().max(60.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::hover());
    let p = ui.painter_at(rect);
    if resp.hovered() {
        p.rect_filled(rect, 0.0, style::HAIR);
    }
    // 预览位 22×30。
    let img_r = pixel::snap_rect(
        Rect::from_min_size(
            Pos2::new(rect.left() + 4.0, rect.center().y - 15.0),
            vec2(22.0, 30.0),
        ),
        ui.ctx().pixels_per_point(),
    );
    match tpl.kind {
        DiyPresetKind::Bar => {
            let rgb = tpl.color_rgb.unwrap_or([0, 0, 0]);
            p.rect_filled(img_r, 0.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
        DiyPresetKind::Keyword => {
            p.rect_filled(img_r, 0.0, style::BG);
            p.text(
                img_r.center(),
                Align2::CENTER_CENTER,
                ellipsize(
                    tpl.text
                        .as_deref()
                        .or(Some(tpl.name.as_str()))
                        .unwrap_or(""),
                    2,
                ),
                style::label_xs(),
                style::INK,
            );
        }
        DiyPresetKind::Type | DiyPresetKind::Corner => match preset_texture(tpl, rctx) {
            Some(tex) => {
                p.image(
                    tex.id(),
                    img_r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                p.rect_filled(img_r, 0.0, style::HAIR);
            }
        },
    }
    pixel::stroke_rect(
        &p,
        img_r,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        Pos2::new(img_r.right() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        ellipsize(&tpl.name, 10),
        style::label(),
        style::INK,
    );
    p.text(
        Pos2::new(rect.right() - 110.0, rect.center().y),
        Align2::RIGHT_CENTER,
        kind_label(tpl.kind),
        style::label_xs(),
        style::DIM,
    );
    // 应用 / 删除两枚小钮（右侧对齐；kittest 按名点）。
    let bw = 40.0;
    let del_r = Rect::from_min_size(
        Pos2::new(rect.right() - 8.0 - bw, rect.center().y - 12.0),
        vec2(bw, 24.0),
    );
    let app_r = Rect::from_min_size(
        Pos2::new(del_r.left() - 6.0 - bw, rect.center().y - 12.0),
        vec2(bw, 24.0),
    );
    let app = ui.interact(
        app_r,
        egui::Id::unique(("diy_tpl_app", &tpl.id)),
        Sense::click(),
    );
    app.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("应用 {}", tpl.name),
        )
    });
    if app.hovered() {
        p.rect_filled(app_r, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        &p,
        app_r,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        app_r.center(),
        Align2::CENTER_CENTER,
        "应用",
        style::label_xs(),
        style::INK,
    );
    if app.clicked() {
        action = Some(RightAction::ApplyPreset(tpl.id.clone()));
    }
    let del = ui.interact(
        del_r,
        egui::Id::unique(("diy_tpl_del", &tpl.id)),
        Sense::click(),
    );
    del.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::accesskit::Role::Button,
            true,
            format!("删除 {}", tpl.name),
        )
    });
    if del.hovered() {
        p.rect_filled(del_r, 0.0, style::HAIR);
    }
    pixel::stroke_rect(
        &p,
        del_r,
        Stroke::new(1.0, style::HAIR),
        egui::StrokeKind::Inside,
    );
    p.text(
        del_r.center(),
        Align2::CENTER_CENTER,
        "删除",
        style::label_xs(),
        style::INK,
    );
    if del.clicked() {
        action = Some(RightAction::AskDeletePreset(tpl.id.clone()));
    }
    action
}

/// 预设类型标签（旧版 labels 表）。
fn kind_label(k: DiyPresetKind) -> &'static str {
    match k {
        DiyPresetKind::Bar => "国标底色",
        DiyPresetKind::Type => "种类",
        DiyPresetKind::Keyword => "词条",
        DiyPresetKind::Corner => "角标",
    }
}

// ===== 小控件 =====

/// 分隔线（1px hair）。
fn hr(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0, style::HAIR),
    );
}

/// 小钮（复制 / 重新发号 / ＋新卡：定宽 72、1px hair 描边、悬停 ink 描边）。
/// 定宽勿用 available_width——右栏横向会被自身反馈撑宽（T78 实测踩中）。
fn small_btn(ui: &mut egui::Ui, a11y: &str, label: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(72.0, 24.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, a11y.to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered() && enabled;
    pixel::stroke_rect(
        p,
        rect,
        Stroke::new(1.0, if hover { style::INK } else { style::HAIR }),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label(),
        if hover || enabled {
            style::INK
        } else {
            style::MUTED2
        },
    );
    resp
}

/// 主钮（黑底白字长钮；kz-pri：height 30、700 字重）。
fn primary_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let p = ui.painter();
    p.rect_filled(rect, 0.0, style::INK);
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        style::label_strong(),
        style::ON_INK,
    );
    enabled && resp.clicked()
}

/// 次钮（1px hair 描边长钮；enabled = 可点）。
fn secondary_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, enabled, label.to_owned())
    });
    let p = ui.painter();
    let hover = resp.hovered() && enabled;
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
        label,
        style::label(),
        if enabled { style::INK } else { style::MUTED2 },
    );
    resp
}

/// 定宽次钮（导入 / 导出预设两枚并排）。
fn secondary_fixed(ui: &mut egui::Ui, w: f32, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(30.0), 28.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, false, label.to_owned())
    });
    let p = ui.painter();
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
        style::MUTED2,
    );
    resp
}
