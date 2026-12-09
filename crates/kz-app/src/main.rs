//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! std::fs 只出现在 app 层：官方数据文件句柄 + 开发期字体（core/media 零 std::fs 之外的平台依赖）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pages;
mod style;
mod widgets;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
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
            let thumbs_zip = data_root()
                .join("../用户数据_user/cache/thumbs.zip")
                .canonicalize()
                .unwrap_or_else(|_| data_root().join("../用户数据_user/cache/thumbs.zip"));
            let media = CardMedia::new(
                cc.egui_ctx.clone(),
                data_root().join("卡牌图片_images"),
                thumbs_zip.clone(),
            );
            let cards = pages::cards::CardsPage::new(&data);
            // 全量预热（启动屏显示进度，完成前不进主界面——需求方 2026-12-09 建议）；
            // 缓存已建全时预热秒过，跳过启动屏。
            let preheat_total = data.cards.len();
            // 按 image_rel 排序：同目录连续 → 磁盘顺序读（HDD 上随机读是预热瓶颈，实测 46ms/张）。
            let mut items: Vec<(String, String)> = data
                .cards
                .iter()
                .map(|c| (c.id.clone(), c.image_rel.clone()))
                .collect();
            items.sort_by(|a, b| a.1.cmp(&b.1));
            let preheat = media.preheat(items, thumbs_zip);
            Ok(Box::new(App {
                data,
                route: pages::Route::default(),
                cards,
                media,
                top_bar: widgets::top_bar::TopBar::new(),
                toast: widgets::toast::ToastHost::new(),
                hotkeys: widgets::hotkeys::default_table(),
                preheat: Some(preheat),
                preheat_total,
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

struct App {
    data: OfficialData,
    route: pages::Route,
    cards: pages::cards::CardsPage,
    media: CardMedia,
    top_bar: widgets::top_bar::TopBar,
    toast: widgets::toast::ToastHost,
    hotkeys: Vec<widgets::hotkeys::Hotkey>,
    preheat: Option<kz_media::PreheatProgress>,
    preheat_total: usize,
    start: Instant,
    first_frame: bool,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
            println!("首帧（含渲染器初始化）：{:?}", self.start.elapsed());
        }
        let ctx = ui.ctx().clone();
        self.media.poll();

        // 启动屏：全量预热完成前不进主界面（M-01 语义外的静态屏，进度条即时刷新）。
        // finished = zip 已收尾（防 done 满格但中央目录未写的竞态）。
        if let Some(ph) = &self.preheat {
            let d = ph.done.load(Ordering::Relaxed);
            let finished = ph.finished.load(Ordering::Relaxed);
            if !finished || d < self.preheat_total {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(220.0);
                        ui.label(egui::RichText::new("KARZSLAND  卡兹大陆").font(style::brand()));
                        ui.add_space(24.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "正在准备卡图 {d} / {}",
                                self.preheat_total
                            ))
                            .font(style::label())
                            .color(style::MUTED),
                        );
                        ui.add_space(12.0);
                        ui.add(
                            egui::ProgressBar::new(d as f32 / self.preheat_total.max(1) as f32)
                                .desired_width(320.0),
                        );
                    });
                });
                return;
            }
            // 预热完成：打开 zip 缓存句柄；失败也进主界面（运行时走源图路径，不影响可用）。
            if !self.media.open_cache() {
                eprintln!("[kz] 缓存 zip 不可用，运行时走源图路径");
            }
            self.preheat = None; // 预热完成，进入主界面
        }
        #[cfg(debug_assertions)]
        widgets::anim_lab::show(ui);

        // 快捷键（查表分发，T92 换键位表不改这里）。
        match widgets::hotkeys::poll(&ctx, &self.hotkeys) {
            Some(widgets::hotkeys::Action::FocusSearch) => self.top_bar.focus_search = true,
            Some(widgets::hotkeys::Action::OpenSettings) => {
                self.route.switch_to(pages::Page::Settings);
            }
            Some(widgets::hotkeys::Action::NewDeck) => {
                self.toast.show(&ctx, widgets::toast::Kind::Warn, "新建卡组——后续里程碑接入");
            }
            Some(widgets::hotkeys::Action::SendToBoard) => {
                self.toast.show(&ctx, widgets::toast::Kind::Warn, "送入白板——后续里程碑接入");
            }
            Some(widgets::hotkeys::Action::NewNote) => {
                self.toast.show(&ctx, widgets::toast::Kind::Warn, "新建便签——后续里程碑接入");
            }
            Some(widgets::hotkeys::Action::CloseOverlay) if self.route.current == pages::Page::Cards => {
                self.cards.close_overlay();
            }
            Some(_) => {}
            None => {}
        }

        // 顶栏（计数 = 卡牌库当前命中，X4；其他页在各自实现时换口径）。
        let (count, count_label) =
            (self.cards.hit_count(&self.data), "张 · 官方");
        if let Some(page) = self.top_bar.show(ui, &self.route, count, count_label) {
            self.route.switch_to(page);
        }

        // 页面分发（M-01：新页内容整体淡入，旧页直接消失）。
        let fade = widgets::anim::toggle(&ctx, self.route.fade_id(), true, style::MOTION_SMALL);
        ui.set_opacity(fade);
        if self.route.current.implemented() {
            if self.route.current == pages::Page::Cards {
                self.cards.show(ui, &self.data, &mut self.media);
            }
        } else {
            self.route.show_placeholder(ui);
        }

        // 状态提示画在页面之上（M-03）。
        self.toast.draw(&ctx);
    }
}
