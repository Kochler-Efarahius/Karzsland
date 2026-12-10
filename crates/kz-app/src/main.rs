//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! std::fs 只出现在 app 层：官方数据文件句柄 + 开发期字体（core/media 零 std::fs 之外的平台依赖）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pages;
mod style;
mod widgets;

// T94 取证快照（决策 #50 通道 B）：仅 debug + dev-shot feature 编译，release 依赖图零新增。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
mod dev_shot;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;

use anyhow::Context;
use eframe::egui;
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    DiyCard, OfficialData,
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
            .with_title("Karzsland 卡兹大陆")
            // 渲染器初始化完成前窗口先不显示：弹出来的直接是就绪画面（需求方 2026-12-10：
            // 不许先弹黑屏），第一帧 ui() 里再 Visible(true)。
            .with_visible(false),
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
                // DIY 数据源（T18 步骤 2）：M9 前为空列表，卡牌库按模式与官方数据合成。
                diy: Vec::new(),
                icon_dir: icon_dir(),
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
                // T94：KARZS_DEV_SHOT 设定名称 → 主界面稳定后自动快照一张即退（agent 无头取证）。
                dev_shot_pending: dev_shot_env(),
                dev_shot_frame: 0,
            }))
        }),
    )
}

/// T94 自动快照：KARZS_DEV_SHOT 有值 → Some(名称)；非 debug+dev-shot 构建恒 None。
fn dev_shot_env() -> Option<String> {
    #[cfg(all(debug_assertions, feature = "dev-shot"))]
    {
        std::env::var_os("KARZS_DEV_SHOT").map(|v| v.to_string_lossy().into_owned())
    }
    #[cfg(not(all(debug_assertions, feature = "dev-shot")))]
    {
        None
    }
}

fn data_root() -> PathBuf {
    match std::env::var_os("KARZS_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    }
}

/// 国家图标目录（T19）：KARZS_ICON_DIR 可覆盖；默认 = crate 内 assets/nations（开发期；
/// 打包落位随 T23/M11 定）。路径注入与 data_root 同款纪律（core/media 零平台依赖）。
fn icon_dir() -> PathBuf {
    match std::env::var_os("KARZS_ICON_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/nations"),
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
    /// DIY 卡列表（T18）：官方 + DIY 合成卡牌库数据源；M9 前为空。
    diy: Vec<DiyCard>,
    /// 国家图标目录（T19，assets/nations）。
    icon_dir: PathBuf,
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
    /// T94 自动快照通道（仅 debug+dev-shot 读取，release 恒 None）：KARZS_DEV_SHOT
    /// 设定时主界面稳定后拍一张即退——模拟键盘会被用户前台活动抢断（坑 #21 本轮实证）。
    dev_shot_pending: Option<String>,
    /// 同上：主界面起算的帧计数，攒够才拍（等 M-01 淡入完成）。
    dev_shot_frame: u32,
}

impl eframe::App for App {
    // 清屏色 = 方案 A 纸底（X5 白）。eframe 默认是深灰近黑（epi.rs 默认实现）——
    // 渲染初始化空档与 M-01 淡入起点会露它；2026-12-10 需求方拍板不许露黑。
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        style::BG.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
            println!("首帧（含渲染器初始化）：{:?}", self.start.elapsed());
            // 首帧就绪才显示窗口：黑窗（渲染器初始化期）整段不出现，弹出来即加载/主界面。
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(true));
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

        // 顶栏（计数 = 卡牌库当前命中，跟随模式 T18；X4；其他页在各自实现时换口径）。
        // T91：顶栏先画——搜索下拉展开时它吃掉本帧 Esc，全局快捷键整帧跳过（焦点纪律）。
        let (count, count_label) = (
            self.cards.hit_count(&self.data, &self.diy),
            self.cards.mode_label(),
        );
        let hint = self
            .hotkeys
            .iter()
            .find(|h| h.action == widgets::hotkeys::Action::FocusSearch)
            .map(|h| format!("CTRL {}", format!("{:?}", h.key).to_uppercase()))
            .unwrap_or_default();
        let out = self.top_bar.show(
            ui,
            &self.route,
            count,
            count_label,
            &self.data,
            &mut self.media,
            &hint,
        );
        if let Some(page) = out.page {
            self.route.switch_to(page, ctx.time());
        }
        if let Some((card_id, query)) = out.card_pick {
            self.route.switch_to(pages::Page::Cards, ctx.time());
            self.cards.jump_to(&query, &card_id);
        }

        // 快捷键（查表分发，T92 换键位表不改这里）；搜索下拉展开时整帧抑制（任务卡 T91 步骤 4）。
        #[cfg(debug_assertions)]
        if ctx.input(|i| i.key_pressed(egui::Key::F8)) {
            // debug 钩子：注入测试查询展开下拉，专验「点行→跳转」链路（自动化输入被 IME 拦）。
            self.top_bar.debug_prime_search("T-34");
        }
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            // T94 取证快照（决策 #50 通道 B）：进程内截屏 + meta.json 落
            // 用户数据_user/dev/shots/，替代外部 PowerShell 取证链（坑 #21/#24/IME/坐标手测）。
            let route_dbg = format!("{:?}", self.route.current);
            let meta = dev_shot::ShotMeta {
                route: &route_dbg,
                mode: count_label,
                hit_count: count,
            };
            let out_dir = data_root().join("../用户数据_user/dev/shots");
            match dev_shot::capture(_frame, out_dir, &meta) {
                Ok(msg) => self.toast.show(&ctx, widgets::toast::Kind::Success, msg),
                Err(e) => self.toast.show(
                    &ctx,
                    widgets::toast::Kind::Error,
                    format!("F11 快照失败：{e:#}"),
                ),
            }
        }
        // T94 自动快照通道：KARZS_DEV_SHOT 设定时，主界面稳定（40 帧 ≈ M-01 淡入完成）
        // 拍一张即退。无键盘、无前台竞争——用户操作机器时也能由 agent 驱动
        // （模拟键盘会被前台活动抢断，坑 #21 本轮实证；此通道非模拟输入，不违反该纪律）。
        if self.dev_shot_pending.is_some() {
            self.dev_shot_frame += 1;
            #[cfg(all(debug_assertions, feature = "dev-shot"))]
            {
                // 保活重绘：静止时 egui 不重绘、ui() 不执行——选卡后的 M-05 淡入一结束
                // frame 就停在阈值下永远拍不出（R4 实测）。取证流程期间显式保活，
                // 拍完 take() 置 None 自然恢复静止零重绘（T90 语义不破坏）。
                ctx.request_repaint();
                // select:<名>：第 40 帧先选中网格第一张卡（详情面板 M-05 淡入 320ms ≈
                // 20 帧），第 70 帧才拍——交互后状态全程零键盘取证。
                // bottom:<名>：侧栏跳过前 5 组再拍（国家→卡池）；
                // bottom2:<名>：跳过前 8 组再拍（现役/卡池/关系）。
                // ——T96 折叠线下组块取证；egui 0.38 滚动通道实测到不了底（坑 #29），
                // 取证期临时绕过（需求方知情），正式运行零影响。
                if self.dev_shot_frame == 40 {
                    if let Some(tag) = self.dev_shot_pending.clone() {
                        if let Some(name) = tag.strip_prefix("select:") {
                            self.cards.debug_select_first(&self.data, &self.diy);
                            self.dev_shot_pending = Some(name.to_owned());
                        } else if let Some(name) = tag.strip_prefix("bottom:") {
                            self.cards.debug_skip_sidebar_blocks(5);
                            self.dev_shot_pending = Some(name.to_owned());
                        } else if let Some(name) = tag.strip_prefix("bottom2:") {
                            self.cards.debug_skip_sidebar_blocks(8);
                            self.dev_shot_pending = Some(name.to_owned());
                        }
                    }
                }
                if self.dev_shot_frame >= 70 {
                    let tag = self.dev_shot_pending.take().unwrap_or_default();
                    let route_dbg = format!("{:?}", self.route.current);
                    let meta = dev_shot::ShotMeta {
                        route: &route_dbg,
                        mode: count_label,
                        hit_count: count,
                    };
                    let out_dir = data_root().join("../用户数据_user/dev/shots");
                    match dev_shot::capture(_frame, out_dir, &meta) {
                        Ok(msg) => {
                            println!("[dev-shot] {tag}：{msg}");
                            self.toast.show(&ctx, widgets::toast::Kind::Success, msg);
                        }
                        Err(e) => {
                            println!("[dev-shot] {tag} 失败：{e:#}");
                            self.toast.show(
                                &ctx,
                                widgets::toast::Kind::Error,
                                format!("快照失败：{e:#}"),
                            );
                        }
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if !self.top_bar.search_open {
            match widgets::hotkeys::poll(&ctx, &self.hotkeys) {
                Some(widgets::hotkeys::Action::FocusSearch) => self.top_bar.focus_search = true,
                Some(widgets::hotkeys::Action::OpenSettings) => {
                    self.route.switch_to(pages::Page::Settings, ctx.time());
                }
                Some(widgets::hotkeys::Action::NewDeck) => {
                    self.toast
                        .show(&ctx, widgets::toast::Kind::Warn, "新建卡组——后续里程碑接入");
                }
                Some(widgets::hotkeys::Action::SendToBoard) => {
                    self.toast
                        .show(&ctx, widgets::toast::Kind::Warn, "送入白板——后续里程碑接入");
                }
                Some(widgets::hotkeys::Action::NewNote) => {
                    self.toast
                        .show(&ctx, widgets::toast::Kind::Warn, "新建便签——后续里程碑接入");
                }
                Some(widgets::hotkeys::Action::CloseOverlay)
                    if self.route.current == pages::Page::Cards =>
                {
                    self.cards.close_overlay(ctx.time());
                }
                Some(_) => {}
                None => {}
            }
        }

        // 页面分发（M-01：新页内容整体淡入，旧页直接消失；手动插值见 Route::fade_alpha）。
        let fade = self.route.fade_alpha(&ctx);
        ui.set_opacity(fade);
        if self.route.current.implemented() {
            if self.route.current == pages::Page::Cards {
                self.cards
                    .show(ui, &self.data, &self.diy, &self.icon_dir, &mut self.media);
                // 页内跳转请求（T18 DIY 空态「去 DIY 编辑器」等）：取走并切页。
                if let Some(p) = self.cards.requested_page.take() {
                    self.route.switch_to(p, ctx.time());
                }
                // 页内提示（T20 复制导入码成功 / 「后续里程碑接入」）：取走并 toast。
                if let Some((kind, msg)) = self.cards.notice.take() {
                    self.toast.show(&ctx, kind, msg);
                }
            }
        } else {
            self.route.show_placeholder(ui);
        }

        // 状态提示画在页面之上（M-03）。
        self.toast.draw(&ctx);
    }
}
