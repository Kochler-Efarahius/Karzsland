//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! std::fs 只出现在 app 层：官方数据文件句柄 + 开发期字体（core/media 零 std::fs 之外的平台依赖）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pages;
mod style;
mod widgets;

use std::path::PathBuf;
use std::time::Instant;

use anyhow::Context;
use eframe::egui;
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    OfficialData,
};
use kz_media::CardMedia;

fn main() -> eframe::Result {
    let start = Instant::now();
    let data = load_official().expect("官方数据加载失败：检查 KARZS_DATA_DIR 或 data/ 位置");
    println!(
        "Karzsland 卡兹大陆 v{} — 数据加载 {:?}（{} 卡）",
        env!("CARGO_PKG_VERSION"),
        start.elapsed(),
        data.cards.len()
    );

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_title("Karzsland 卡兹大陆"),
        ..Default::default()
    };
    eframe::run_native(
        "Karzsland 卡兹大陆",
        options,
        Box::new(move |cc| {
            style::install(&cc.egui_ctx, dev_fonts());
            let media = CardMedia::new(cc.egui_ctx.clone(), data_root().join("卡牌图片_images"));
            let cards = pages::cards::CardsPage::new(&data);
            Ok(Box::new(App {
                data,
                page: Page::Cards,
                cards,
                media,
                start,
                first_frame: true,
            }))
        }),
    )
}

fn data_root() -> PathBuf {
    match std::env::var_os("KARZS_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    }
}

/// 官方数据加载：KARZS_DATA_DIR → 默认仓库旁 data/（S5 打包后 = exe 旁）。
fn load_official() -> anyhow::Result<OfficialData> {
    let root = data_root();
    let cards = load_official_from_reader(
        std::fs::File::open(root.join("官方导出_official/cards.jsonl"))
            .context("打开 cards.jsonl")?,
    )
    .context("解析 cards")?;
    let relations = load_relations_from_reader(
        std::fs::File::open(root.join("官方导出_official/relations.jsonl"))
            .context("打开 relations.jsonl")?,
    )
    .context("解析 relations")?;
    let hqs = load_hq_placeholders_from_reader(
        std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).context("打开 hqs.json")?,
    )
    .context("解析 hqs")?;
    OfficialData::build(cards, relations, hqs).context("构建官方数据索引")
}

/// T08 字体子集未做前的开发期兜底：直挂转换版思源黑体（决策 #3；known-pitfalls #1 TTF 轮廓）。
/// 方案 A 声明字体是 Microsoft YaHei（tokens.css --font-ui）——YaHei 为 .ttc，egui 只吃 TTF，
/// 故用思源黑体近似，T08 子集时统一。
fn dev_fonts() -> egui::FontDefinitions {
    let dir = std::env::var_os("KARZS_FONT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("D:/ai-tools/runtime/fonts/source-han-sans-ttf"));
    let mut fonts = egui::FontDefinitions::default();
    for (id, file) in [
        ("kz-han", "SourceHanSansSC-Regular.ttf"),
        ("kz-han-medium", "SourceHanSansSC-Medium.ttf"),
    ] {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                fonts.font_data.insert(
                    id.to_owned(),
                    std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                );
            }
            Err(e) => eprintln!("字体缺失 {file}: {e}——中文回退默认字体"),
        }
    }
    if fonts.font_data.contains_key("kz-han") {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "kz-han".to_owned());
    }
    let medium: Vec<String> = ["kz-han-medium", "kz-han"]
        .iter()
        .filter(|id| fonts.font_data.contains_key(**id))
        .map(|id| (*id).to_owned())
        .collect();
    if !medium.is_empty() {
        fonts
            .families
            .insert(egui::FontFamily::Name(style::MEDIUM.into()), medium);
    }
    fonts
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Cards,
    Decks,
    Settings,
}

struct App {
    data: OfficialData,
    page: Page,
    cards: pages::cards::CardsPage,
    media: CardMedia,
    start: Instant,
    first_frame: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
            println!("首帧（含渲染器初始化）：{:?}", self.start.elapsed());
        }
        self.media.poll();
        #[cfg(debug_assertions)]
        widgets::anim_lab::show(ui);
        self.top_bar(ui);
        match self.page {
            Page::Cards => self.cards.show(ui, &self.data, &mut self.media),
            Page::Decks => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.label(egui::RichText::new("卡组库——T09/T10 实现").color(style::MUTED));
                });
            }
            Page::Settings => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.label(egui::RichText::new("设置——T12 实现").color(style::MUTED));
                });
            }
        }
    }
}

impl App {
    /// 方案 A 顶栏：左导航（选中 = 加粗 + 1px ink 底线）｜中央品牌｜右「新建卡组」。
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("kz_top_bar")
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    for (page, name) in [
                        (Page::Cards, "卡牌库"),
                        (Page::Decks, "卡组库"),
                        (Page::Settings, "设置"),
                    ] {
                        let selected = self.page == page;
                        let text = if selected {
                            egui::RichText::new(name).font(style::label_strong())
                        } else {
                            egui::RichText::new(name)
                                .font(style::label())
                                .color(style::MUTED)
                        };
                        let resp = ui.add(egui::Button::new(text).frame(false));
                        if resp.clicked() {
                            self.page = page;
                        }
                        if selected {
                            let r = resp.rect;
                            ui.painter().line_segment(
                                [
                                    r.left_bottom() + egui::vec2(0.0, 2.0),
                                    r.right_bottom() + egui::vec2(0.0, 2.0),
                                ],
                                egui::Stroke::new(1.5, style::INK),
                            );
                        }
                        ui.add_space(12.0);
                    }
                    // 「新建卡组」占位（T09 卡组域接入后启用；绝对右对齐待 S4 顶栏重做）。
                    ui.add_space(24.0);
                    let btn = egui::Button::new(
                        egui::RichText::new("新建卡组")
                            .color(style::ON_INK)
                            .font(style::label()),
                    )
                    .fill(style::INK);
                    let resp = ui.add(btn);
                    resp.on_hover_text("T09 卡组域接入后启用");
                });
                // 品牌：绝对居中画在可视面板中线。
                // （0.38 Panel 闭包内 max_rect ≠ 可视矩形，clip_rect 才是真实可视区。）
                let rect = ui.clip_rect();
                ui.painter().text(
                    egui::pos2(rect.center().x, rect.center().y),
                    egui::Align2::CENTER_CENTER,
                    "KARZSLAND  卡兹大陆",
                    style::brand(),
                    style::INK,
                );
                // 顶栏 1px 底线（line-soft）。
                ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    egui::Stroke::new(1.0, style::LINE_SOFT),
                );
            });
    }
}
