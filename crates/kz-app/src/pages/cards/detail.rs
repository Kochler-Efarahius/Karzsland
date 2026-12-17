//! 卡牌库右详情面板（C2b 拆分：详情绘制独立成文件）。T80：DIY 卡详情
//!（产品 88——混合 / DIY 模式点开 DIY 卡可见同名信息面；官方面板零改动）。

use super::rows::opt_str;
use super::*;

impl CardsPage {
    pub(super) fn detail_panel(
        &mut self,
        ui: &mut egui::Ui,
        data: &OfficialData,
        diy: &[DiyCard],
        media: &mut CardMedia,
    ) -> bool {
        let mut close = false;
        let Some(id) = self.selected.clone() else {
            return false;
        };
        if data.card(&id).is_none() {
            // DIY 分支（T80）：码在官方索引之外 = DIY 卡（缺官方卡详情照旧返回 false）。
            if let Some(d) = diy.iter().find(|d| d.code == id) {
                return self.diy_detail_panel(ui, d, media);
            }
            return false;
        }
        let Some(card) = data.card(&id) else {
            return false;
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("×").color(style::MUTED)).frame(false)) // × 非 ✕：字体无 U+2715
                .clicked()
            {
                close = true;
            }
        });
        // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
        // ✕ 与面板本体即时出现，关闭直接消失不淡出。
        let dctx = ui.ctx().clone();
        let delapsed = (dctx.time() - self.detail_switched_at) as f32;
        let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if dt < 1.0 {
            dctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
        // 内容超下缘可滚（T20 挂账项）：✕ 固定在滚动区外，其余（图 → 动作按钮）在
        // 自绘滚动区内（T96 返工二：egui ScrollArea Panel 内滚轮失效——坑 #29）。
        let mut right_off = self.right_scroll;
        scroll_region(
            ui,
            Id::unique(("scroll", "detail")),
            &mut right_off,
            false,
            false,
            |ui| {
                // 卡图（T96 返工：右栏收窄到 253 后图框撑满面板——需求方「放大卡图比例」；
                // 返工二修 box_h 系数：÷IMG_RATIO 写反致框 163 高、图只占灰块一半——实拍定位）：
                // 宽 = 面板宽 − 左右留白 12×2，高按卡图比例正推（229×322），图 contain 后
                // 左右上下恰满灰块；极窄窗口按可用宽收容器宽防溢出；未加载 = 灰底占位。
                let box_w = (style::SIDE_DETAIL_W - 24.0).min(ui.available_width());
                let box_h = box_w * IMG_RATIO;
                let rect = ui
                    .vertical_centered(|ui| {
                        ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover())
                            .0
                    })
                    .inner;
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, style::SURFACE2);
                if let Some(tex) = media.grid_texture(&id, &card.image_rel) {
                    let tex_size = tex.resolution_vec2();
                    let scale = (rect.width() / tex_size.x).min(rect.height() / tex_size.y);
                    let draw = tex_size * scale;
                    let pos = rect.center() - draw * 0.5;
                    painter.image(
                        tex.id(),
                        egui::Rect::from_min_size(pos, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
                // C16：右下「放大」黑底小按钮（T21 放大浮层入口；起点 = 网格瓦片 rect，滚出视野
                // 则 M-06 兜底）。必须画在图**之后**——图 fit 后盖满 rect，先画会被盖住。
                let zoom_btn = Rect::from_min_size(
                    egui::pos2(rect.right() - 64.0, rect.bottom() - 32.0),
                    vec2(58.0, 26.0),
                );
                let zoom = ui.allocate_rect(zoom_btn, Sense::click());
                zoom.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "放大卡牌")
                });
                if zoom.clicked() {
                    self.zoom = Some(Overlay::open(self.selected_tile_rect, dctx.time()));
                }
                let zpainter = ui.painter_at(zoom_btn);
                zpainter.rect_filled(zoom_btn, 0.0, style::INK);
                zpainter.text(
                    zoom_btn.center(),
                    Align2::CENTER_CENTER,
                    "放大",
                    style::label(),
                    style::ON_INK,
                );
                ui.add_space(8.0);
                // M-05（T20）：面板打开 / 换卡内容淡入（小档 180ms；手动插值——坑 #19 对策）；
                // ✕ 与面板本体即时出现，关闭直接消失不淡出。
                let dctx = ui.ctx();
                let delapsed = (dctx.time() - self.detail_switched_at) as f32;
                let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
                if dt < 1.0 {
                    dctx.request_repaint();
                }
                ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} · {} · {}",
                            nation_label(card.nation),
                            card.card_type.trim_end_matches("单位"),
                            card.series,
                            rarity_label(card.rarity)
                        ))
                        .color(style::DIM),
                    );
                    // 卡名 16px 粗（样机 `.kz-detail h2`）。
                    ui.label(egui::RichText::new(&card.name).font(style::detail_name_font()));
                    // 英文名（C18 / 验收 24：中英文名齐全）。
                    ui.label(
                        egui::RichText::new(&card.english)
                            .font(style::label_small())
                            .color(style::MUTED2),
                    );
                    // 正文（样机 `.kz-text`：居中、max-width 232）。
                    let text_galley = ui.painter().layout(
                        card.text_flat.clone(),
                        style::label(),
                        style::INK2,
                        232.0,
                    );
                    let (trect, _) = ui.allocate_exact_size(text_galley.size(), Sense::hover());
                    ui.painter()
                        .galley(trect.left_top(), text_galley, style::INK2);
                });
                // 关键词行（任务卡 T20 步骤 2）。
                if !card.keywords.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(card.keywords.join(" · "))
                                .font(style::label_small())
                                .color(style::MUTED),
                        );
                    });
                }
                ui.add_space(10.0);

                // 属性两列表（费用/攻击、防御/行动、导入码/卡池），每行 1px 底线。
                let attrs: [(&str, String, &str, String); 3] = [
                    ("费用", opt_str(card.cost), "攻击", opt_str(card.attack)),
                    (
                        "防御",
                        opt_str(card.defense),
                        "行动",
                        opt_str(card.action_cost),
                    ),
                    (
                        "导入码",
                        card.import_code.clone().unwrap_or_else(|| "—".into()),
                        "卡池",
                        card.pool.clone(),
                    ),
                ];
                // 手写两列（样机 02：标签左对齐 + 值贴列右缘，行底 1px 细线）。
                // 不用 Grid：列宽吃 interact_size 下限、且旧「horizontal 嵌 RTL」写法
                // 实测值叠回长标签（「导入码 9s」重叠，R4 放大复核发现——坑 #22 同族）。
                // 列距 20 / 行高 28 紧排（样机 `.kz-stats` gap 0 20、行高 28）。
                let pair_w = (ui.available_width() - style::ATTR_GAP) / 2.0;
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (l1, v1, l2, v2) in &attrs {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::ATTR_GAP;
                            attr_pair(ui, pair_w, l1, v1);
                            attr_pair(ui, pair_w, l2, v2);
                        });
                    }
                });
                // 复制导入码（任务卡 T20 步骤 4 / 验收 26）：egui 自带剪贴板。
                if let Some(code) = &card.import_code {
                    ui.vertical_centered(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("复制导入码")
                                        .color(style::MUTED)
                                        .font(style::label()),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(code.clone());
                            self.notice = Some((
                                crate::widgets::toast::Kind::Success,
                                "导入码已复制".to_owned(),
                            ));
                        }
                    });
                }
                // 关联卡（任务卡 T20 步骤 3 / 验收 25）：入边 + 出边去重，角色按对方卡类别标注；
                // 点一张 → 网格选中并滚动定位（列表视图同样生效）。
                let mut related: Vec<(&str, &'static str)> = Vec::new();
                for (rid, _) in card.from_relations.iter().chain(card.to_relations.iter()) {
                    if related.iter().any(|(id, _)| *id == rid.as_str()) {
                        continue;
                    }
                    if let Some(rc) = data.card(rid) {
                        let tag = match rc.category {
                            Category::Veteran => "老兵",
                            Category::Derivative => "衍生物",
                            Category::Official => "基础",
                        };
                        related.push((rid.as_str(), tag));
                    }
                }
                if !related.is_empty() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("关联卡").font(style::label_strong()));
                    for (rid, tag) in &related {
                        if let Some(rc) = data.card(rid) {
                            // relrow（样机 `.kz-relrow`）：行高 36、缩略图 28 高 contain、名称居左
                            // 角色灰字右贴、行底 hair 线、hover 灰底。整行可点跳转 + 滚动定位。
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 36.0),
                                egui::Sense::click(),
                            );
                            let p = ui.painter_at(rect);
                            if resp.hovered() {
                                p.rect_filled(rect, 0.0, style::SURFACE2);
                            }
                            pixel::line(
                                &p,
                                [rect.left_bottom(), rect.right_bottom()],
                                Stroke::new(1.0, style::HAIR),
                            );
                            let cy = rect.center().y;
                            const REL_IMG_H: f32 = 28.0;
                            if let Some(tex) = media.grid_texture(rid, &rc.image_rel) {
                                let ts = tex.resolution_vec2();
                                let scale = (REL_IMG_H / ts.y).min(1.0);
                                let draw = ts * scale;
                                let pos = pos2(rect.left() + 2.0 + draw.x * 0.5, cy) - draw * 0.5;
                                p.image(
                                    tex.id(),
                                    egui::Rect::from_min_size(pos, draw),
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    style::BG,
                                );
                            } else {
                                let r = egui::Rect::from_center_size(
                                    pos2(rect.left() + 2.0 + REL_IMG_H * IMG_RATIO * 0.5, cy),
                                    vec2(REL_IMG_H * IMG_RATIO, REL_IMG_H),
                                );
                                p.rect_filled(r, 0.0, style::SURFACE2);
                            }
                            // 名称超长由 painter_at 裁剪兜底（不越行；卡名实测均远短于可用宽）。
                            p.text(
                                pos2(rect.left() + 32.0, cy),
                                Align2::LEFT_CENTER,
                                &rc.official_name,
                                style::label(),
                                style::INK,
                            );
                            p.text(
                                pos2(rect.right() - 2.0, cy),
                                Align2::RIGHT_CENTER,
                                tag,
                                style::label(),
                                style::DIM,
                            );
                            if resp.clicked() {
                                self.selected = Some((*rid).to_owned());
                                self.scroll_to_id = Some((*rid).to_owned());
                            }
                        }
                    }
                }
                ui.add_space(12.0);
                let join = egui::Button::new(
                    egui::RichText::new("加入卡组")
                        .color(style::ON_INK)
                        .font(style::label()),
                )
                .fill(style::INK);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 28.0), join)
                    .clicked()
                {
                    self.requested_join = true; // App 层开加入浮层（T31）
                }
                // 送入白板（1px ink 描边钮；T96 返工：宽度整宽对齐「加入卡组」——需求方）。
                let send = egui::Button::new(
                    egui::RichText::new("送入白板")
                        .color(style::INK)
                        .font(style::label()),
                )
                .fill(style::BG)
                // egui 内部绘制：宽度物理像素化（决策 #79，同 top_bar 下拉框）。
                .stroke(Stroke::new(
                    pixel::phys_width(1.0, ui.ctx().pixels_per_point()),
                    style::INK,
                ));
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 28.0), send)
                    .clicked()
                {
                    self.requested_send_board = true; // App 层开送入白板浮层（T62 / 产品 66）
                }
            },
        );
        self.right_scroll = right_off;

        close
    }

    /// DIY 卡详情（T80 / 产品 88）：版式与官方面板同源——图（缩略 416×585 通道）+
    /// 元信息行 + 名称 + 正文 + 属性两列表（导入码 = 16 位码、卡池 = DIY）+
    /// 「加入卡组」。稀有度显示官方映射档（铁 / 铜 / 银 / 金，A2 偏差 2 拍板）；
    /// 无英文名 / 关联卡 / 「复制导入码」钮（16 位码本身在属性表可见）。
    fn diy_detail_panel(
        &mut self,
        ui: &mut egui::Ui,
        card: &DiyCard,
        media: &mut CardMedia,
    ) -> bool {
        let id = card.code.clone();
        let mut close = false;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("×").color(style::MUTED)).frame(false)) // × 非 ✕：字体无 U+2715
                .clicked()
            {
                close = true;
            }
        });
        let dctx = ui.ctx().clone();
        let delapsed = (dctx.time() - self.detail_switched_at) as f32;
        let dt = (delapsed / style::MOTION_SMALL.open_dur).clamp(0.0, 1.0);
        if dt < 1.0 {
            dctx.request_repaint();
        }
        ui.set_opacity((style::MOTION_SMALL.open_ease)(dt));
        let mut right_off = self.right_scroll;
        scroll_region(
            ui,
            Id::unique(("scroll", "detail")),
            &mut right_off,
            false,
            false,
            |ui| {
                // 卡图框与官方面板同参数（SIDE_DETAIL_W − 24 宽、IMG_RATIO 高）。
                let box_w = (style::SIDE_DETAIL_W - 24.0).min(ui.available_width());
                let box_h = box_w * IMG_RATIO;
                let rect = ui
                    .vertical_centered(|ui| {
                        ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover())
                            .0
                    })
                    .inner;
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, style::SURFACE2);
                if let Some(tex) = media.grid_texture(&id, &card.thumb_rel) {
                    let tex_size = tex.resolution_vec2();
                    let scale = (rect.width() / tex_size.x).min(rect.height() / tex_size.y);
                    let draw = tex_size * scale;
                    let pos = rect.center() - draw * 0.5;
                    painter.image(
                        tex.id(),
                        egui::Rect::from_min_size(pos, draw),
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        style::BG,
                    );
                }
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "DIY · {} · {} · {} · {}",
                            nation_label(card.nation),
                            card.card_type.trim_end_matches("单位"),
                            if card.series.is_empty() {
                                "—"
                            } else {
                                &card.series
                            },
                            rarity_label(card.rarity)
                        ))
                        .color(style::DIM),
                    );
                    ui.label(egui::RichText::new(&card.name).font(style::detail_name_font()));
                    let text_galley =
                        ui.painter()
                            .layout(card.text.clone(), style::label(), style::INK2, 232.0);
                    let (trect, _) = ui.allocate_exact_size(text_galley.size(), Sense::hover());
                    ui.painter()
                        .galley(trect.left_top(), text_galley, style::INK2);
                });
                // 关键词行（官方面板同款）。
                if !card.keywords.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(card.keywords.join(" · "))
                                .font(style::label_small())
                                .color(style::MUTED),
                        );
                    });
                }
                ui.add_space(10.0);
                let attrs: [(&str, String, &str, String); 3] = [
                    ("费用", opt_str(card.cost), "攻击", opt_str(card.attack)),
                    (
                        "防御",
                        opt_str(card.defense),
                        "行动",
                        opt_str(card.action_cost),
                    ),
                    ("导入码", id.clone(), "卡池", "DIY".to_owned()),
                ];
                let pair_w = (ui.available_width() - style::ATTR_GAP) / 2.0;
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (l1, v1, l2, v2) in &attrs {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = style::ATTR_GAP;
                            attr_pair(ui, pair_w, l1, v1);
                            attr_pair(ui, pair_w, l2, v2);
                        });
                    }
                });
                ui.add_space(12.0);
                let join = egui::Button::new(
                    egui::RichText::new("加入卡组")
                        .color(style::ON_INK)
                        .font(style::label()),
                )
                .fill(style::INK);
                if ui
                    .add_sized(Vec2::new(ui.available_width(), 28.0), join)
                    .clicked()
                {
                    self.requested_join = true; // App 层开加入浮层（DIY 分支见 add_card_to_deck）
                }
            },
        );
        self.right_scroll = right_off;
        close
    }
}

/// 属性行（样机 02 口径）：标签左对齐 + 值贴列右缘，行底 1px 细线。
/// horizontal(shrink) 嵌 RTL 的旧写法会把值叠回 3 字标签上（「导入码 9s」实测重叠）——
/// 改整行 allocate 后 painter 两端定位，宽由调用方（属性表两列）分配。
fn attr_pair(ui: &mut egui::Ui, w: f32, label: &str, value: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, style::ATTR_ROW_H), egui::Sense::hover());
    let cy = rect.center().y;
    ui.painter().text(
        egui::pos2(rect.left(), cy),
        egui::Align2::LEFT_CENTER,
        label,
        style::label(),
        style::DIM,
    );
    ui.painter().text(
        egui::pos2(rect.right(), cy),
        egui::Align2::RIGHT_CENTER,
        value,
        style::label(),
        style::INK,
    );
    pixel::line(
        ui.painter(),
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, style::HAIR),
    );
}
