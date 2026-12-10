//! App 本体（T95 lib 化抽出）：bin 与 kittest harness 共用的渲染入口——
//! 测试跑的就是实机跑的，快照基线才有意义。main.rs 只留进程启动。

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

use crate::{pages, style, widgets};

// T94 取证通道引用（调用点在同名 cfg 块内）。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
use crate::dev_shot;

pub fn data_root() -> PathBuf {
    match std::env::var_os("KARZS_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    }
}

/// 国家图标目录（T19）：KARZS_ICON_DIR 可覆盖；默认 = crate 内 assets/nations（开发期；
/// 打包落位随 T23/M11 定）。路径注入与 data_root 同款纪律（core/media 零平台依赖）。
pub fn icon_dir() -> PathBuf {
    match std::env::var_os("KARZS_ICON_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/nations"),
    }
}

/// 官方数据加载：KARZS_DATA_DIR → 默认仓库旁 data/（S5 打包后 = exe 旁）。
pub fn load_official() -> anyhow::Result<OfficialData> {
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

/// T08 字体子集（决策 #18）：构建期 pyftsubset 按 data 字符集裁剪
/// （`脚本_scripts/subset-fonts.py`——1688 字符 0.79MB/字重 + cmap 覆盖断言 +
/// OFL 随库），include_bytes! 内嵌进 exe，运行时零外部字体依赖。
/// KARZS_FONT_DIR 仍可覆盖为全量 TTF（调试新字形用）。
/// 缺字回退 = egui 内置字体链（default_fonts feature 保留）：微软雅黑为 .ttc、
/// ab_glyph 不支持直接加载，任务卡原「系统雅黑兜底」以此替代（T08 验收 = cmap
/// 覆盖断言 + 卡名全渲染快照目测，见 07-验收/M2/T08）。
pub fn dev_fonts() -> egui::FontDefinitions {
    const SUBSET_REGULAR: &[u8] = include_bytes!("../assets/fonts/SourceHanSansSC-Regular.subset.ttf");
    const SUBSET_MEDIUM: &[u8] = include_bytes!("../assets/fonts/SourceHanSansSC-Medium.subset.ttf");
    let mut fonts = egui::FontDefinitions::default();
    let external_dir = std::env::var_os("KARZS_FONT_DIR").map(PathBuf::from);
    let sources: [(&str, &[u8], Option<&str>); 2] = [
        ("kz-han", SUBSET_REGULAR, Some("SourceHanSansSC-Regular.ttf")),
        (
            "kz-han-medium",
            SUBSET_MEDIUM,
            Some("SourceHanSansSC-Medium.ttf"),
        ),
    ];
    for (id, embedded, external_file) in sources {
        let bytes: Option<Vec<u8>> = match (&external_dir, external_file) {
            // 调试覆盖：外部目录有同名全量字体则优先
            (Some(dir), Some(file)) => std::fs::read(dir.join(file)).ok(),
            _ => None,
        };
        let data = match bytes {
            Some(b) => egui::FontData::from_owned(b),
            None => egui::FontData::from_owned(embedded.to_vec()),
        };
        fonts.font_data.insert(id.to_owned(), std::sync::Arc::new(data));
    }
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "kz-han".to_owned());
    fonts
        .families
        .insert(
            egui::FontFamily::Name(style::MEDIUM.into()),
            vec!["kz-han-medium".to_owned(), "kz-han".to_owned()],
        );
    fonts
}

/// App 状态（T95 起字段 pub：bin 与测试驱动同一份结构——测试直接设 route / 卡牌库
/// 模式即可，不走模拟输入（IME 与前台焦点是已知不可靠源，坑 #21）。
pub struct App {
    pub data: OfficialData,
    /// DIY 卡列表（T18）：官方 + DIY 合成卡牌库数据源；M9 前为空。
    pub diy: Vec<DiyCard>,
    /// 国家图标目录（T19，assets/nations）。
    pub icon_dir: PathBuf,
    pub route: pages::Route,
    pub cards: pages::cards::CardsPage,
    pub media: CardMedia,
    pub top_bar: widgets::top_bar::TopBar,
    pub toast: widgets::toast::ToastHost,
    pub hotkeys: Vec<widgets::hotkeys::Hotkey>,
    pub preheat: Option<kz_media::PreheatProgress>,
    pub preheat_total: usize,
    pub start: Instant,
    pub first_frame: bool,
    /// T94 自动快照通道（仅 debug+dev-shot 读取，release 恒 None）：KARZS_DEV_SHOT
    /// 设定时主界面稳定后拍一张即退——模拟键盘会被用户前台活动抢断（坑 #21 本轮实证）。
    pub dev_shot_pending: Option<String>,
    /// 同上：主界面起算的帧计数，攒够才拍（等 M-01 淡入完成）。
    pub dev_shot_frame: u32,
}

/// bin 与 kittest harness 共用的构造入口（T95）。
/// `with_preheat`：bin = true（启动屏全量预热）；测试 = false（headless 直接进主界面）。
pub fn build_app(cc: &eframe::CreationContext<'_>, data: OfficialData, with_preheat: bool) -> App {
    build_app_with(cc, data, with_preheat, None)
}

/// 构造入口带卡图目录替换（T95）：`media_img_dir = Some(空路径)` 时瓦片全灰底——
/// 卡图纹理异步加载在 headless 下时序不定（worker 池不受 kittest 等待机制管辖），
/// 快照基线会抖动；灰底 = kz-media failed 集既有机制（缺图不重试不崩溃），快照
/// 由此定格为确定性布局骨架。bin 恒传 None（真卡图）。
pub fn build_app_with(
    cc: &eframe::CreationContext<'_>,
    data: OfficialData,
    with_preheat: bool,
    media_img_dir: Option<PathBuf>,
) -> App {
    let img_dir = media_img_dir
        .clone()
        .unwrap_or_else(|| data_root().join("卡牌图片_images"));
    let thumbs_zip = match &media_img_dir {
        // 测试：缩略图缓存同样指向空路径 → 走源图 → 源图也不存在 → 全灰底。
        Some(_) => img_dir.join("thumbs.zip"),
        None => data_root()
            .join("../用户数据_user/cache/thumbs.zip")
            .canonicalize()
            .unwrap_or_else(|_| data_root().join("../用户数据_user/cache/thumbs.zip")),
    };
    style::install(&cc.egui_ctx, dev_fonts());
    let media = CardMedia::new(cc.egui_ctx.clone(), img_dir, thumbs_zip.clone());
    let cards = pages::cards::CardsPage::new(&data);
    // 全量预热（启动屏显示进度，完成前不进主界面——需求方 2026-12-09 建议）；
    // 缓存已建全时预热秒过，跳过启动屏。测试构造不预热（见上）。
    let preheat_total = data.cards.len();
    let preheat = if with_preheat {
        // 按 image_rel 排序：同目录连续 → 磁盘顺序读（HDD 上随机读是预热瓶颈，实测 46ms/张）。
        let mut items: Vec<(String, String)> = data
            .cards
            .iter()
            .map(|c| (c.id.clone(), c.image_rel.clone()))
            .collect();
        items.sort_by(|a, b| a.1.cmp(&b.1));
        Some(media.preheat(items, thumbs_zip))
    } else {
        None
    };
    App {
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
        preheat,
        preheat_total,
        start: Instant::now(),
        first_frame: true,
        // T94：KARZS_DEV_SHOT 设定名称 → 主界面稳定后自动快照一张即退（agent 无头取证）。
        dev_shot_pending: dev_shot_env(),
        dev_shot_frame: 0,
    }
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
            // 决策 #55④：初始窗高钳到屏幕逻辑高内（本机屏 864 逻辑 < 默认 900，底缘出屏
            // 是第四十轮返工定位的实机缺陷）。像素高 / 缩放 = 逻辑高；无缩放信息时不钳。
            let (px_h, ppp) = ui
                .ctx()
                .input(|i| (screen_px_height(), i.viewport().native_pixels_per_point));
            if let (Some(px_h), Some(ppp)) = (px_h, ppp) {
                let logical = px_h as f32 / ppp;
                let max_h = logical - 40.0; // 任务栏 + 边缘余量
                if 900.0 > max_h {
                    let h = max_h.max(600.0);
                    println!(
                        "[kz] 窗口初始高钳制：900 → {h:.0}（屏 {px_h}px / ppp {ppp} = {logical:.0} 逻辑，#55④）"
                    );
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1440.0, h)));
                }
            }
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
                // bottom:<名>：左栏滚动钳到底再拍（T96：国家格 / 稀有度 / 套装等折叠线下
                // 组块取证；自绘滚动后为确定性两帧收敛）。
                if self.dev_shot_frame == 40 {
                    if let Some(tag) = self.dev_shot_pending.clone() {
                        if let Some(name) = tag.strip_prefix("select:") {
                            self.cards.debug_select_first(&self.data, &self.diy);
                            self.dev_shot_pending = Some(name.to_owned());
                        } else if let Some(name) = tag.strip_prefix("bottom:") {
                            self.cards.debug_pin_sidebar_bottom();
                            // 窗口归位左上：本机屏高（864 逻辑）< 窗口高（900），不归位时
                            // 内容底缘出屏、CopyFromScreen 拍不到（T96 返工二实拍定位）。
                            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                                egui::pos2(0.0, 0.0),
                            ));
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

/// 主屏像素高（决策 #55④ 窗口钳制用）：手写 extern（dev_shot.rs 同款纪律，不引
/// windows crate）；SM_CYSCREEN = 1 = 主屏整屏像素高。非 Windows / 调用失败 → None 不钳。
fn screen_px_height() -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        let h = unsafe { GetSystemMetrics(1) }; // SM_CYSCREEN = 1
        if h > 0 {
            Some(h as u32)
        } else {
            None
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
extern "system" {
    fn GetSystemMetrics(index: i32) -> i32;
}
