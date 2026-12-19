//! App 本体（T95 lib 化抽出）：bin 与 kittest harness 共用的渲染入口——
//! 测试跑的就是实机跑的，快照基线才有意义。main.rs 只留进程启动。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Context;
use egui;
use kz_core::{
    load_hq_placeholders_from_reader, load_official_from_reader, load_relations_from_reader,
    random_buildable_card, random_buildable_sample, DiyCard, OfficialData, Rng,
};
use kz_media::CardMedia;

use crate::{pages, state, style, widgets};

// T94 取证通道引用（调用点在同名 cfg 块内）。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
use crate::dev_shot;

pub fn data_root() -> PathBuf {
    match std::env::var_os("KARZS_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => crate::runtime::paths().data.clone(),
    }
}

/// 用户数据根（tech-design §2.2，决策 #29）：程序唯一可写区——user.db / backups/ /
/// logs/ / state.json 全部落此；安装版与便携版的默认目录见 runtime。
pub fn user_root() -> PathBuf {
    crate::runtime::paths().user.clone()
}

/// 国家图标目录（T19）：KARZS_ICON_DIR 可覆盖；默认 = crate 内 assets/nations（开发期；
/// 打包落位随 T23/M11 定）。路径注入与 data_root 同款纪律（core/media 零平台依赖）。
pub fn icon_dir() -> PathBuf {
    match std::env::var_os("KARZS_ICON_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => crate::runtime::paths().assets.join("nations"),
    }
}

/// 字体目录（T46 卡组图导出兜底用）：KARZS_FONT_DIR 可覆盖；默认 = crate 内
/// assets/fonts（两个子集 + OFL 许可）。界面走 include_bytes 内嵌，不经这里。
pub fn font_dir() -> PathBuf {
    match std::env::var_os("KARZS_FONT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => crate::runtime::paths().assets.join("fonts"),
    }
}

/// 首页宣传截图目录（T22-②）：crate 内 assets/home-shots（入库资产，决策 #56④
/// 拍板；打包落位随 T23/M11 与 icon_dir 同步定）。
pub fn home_shots_dir() -> PathBuf {
    match std::env::var_os("KARZS_SHOT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => crate::runtime::paths().assets.join("home-shots"),
    }
}

/// DIY 卡面字体根序（T77）：生产先 `data/diy-assets/fonts-private`（本地原版
/// Frank / D-DAY / 方正楷体，不入公开仓）后 `data/diy-assets/fonts`（OFL 替代，
/// 决策 #46）；测试 harness（media_img_dir = Some 哨兵，T95 口径）只用 OFL 目录
/// ——快照基线与无私字体环境一致。路径由本层装配注入 DiyPage（core/media 零
/// 平台依赖同纪律）。
fn diy_font_roots(test: bool) -> Vec<PathBuf> {
    let data = data_root();
    let mut roots = Vec::new();
    if !test {
        roots.push(data.join("diy-assets/fonts-private"));
    }
    roots.push(data.join("diy-assets/fonts"));
    roots
}

/// 数据条版本号（T22-③）：counts.json 的 official_version（数据侧维护，更新数据
/// 自动跟随——不写死日期）；读失败 → 「—」（防御，不因此崩）。
fn official_version() -> String {
    let path = data_root().join("AI索引_ai-index/counts.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|v| {
            v.get("official_version")
                .and_then(|x| x.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "—".into())
}

/// 导出浮层「官方卡组 N 套」的计数（R5a）：与 kz-store `pack_export` 的实跳口径
/// 对齐——只数官方卡组，DIY 卡组导入导出都会跳过，不应计入。
fn official_deck_count(decks: &[kz_core::Deck]) -> usize {
    decks
        .iter()
        .filter(|d| d.mode == kz_core::MODE_OFFICIAL)
        .count()
}

/// 按完整行拆分卡表。并行收集保持块顺序；坏数据交给同一解析器串行定位全局行号。
fn parse_cards(bytes: &[u8]) -> Result<Vec<kz_core::Card>, kz_core::KzError> {
    use rayon::prelude::*;
    const BLOCK: usize = 128 * 1024;
    if bytes.len() <= BLOCK {
        return load_official_from_reader(bytes);
    }
    let mut rest = bytes;
    let mut blocks = Vec::new();
    while let Some(tail) = rest.get(BLOCK..) {
        let Some(end) = tail.iter().position(|&b| b == b'\n') else {
            break;
        };
        let (block, next) = rest.split_at(BLOCK + end + 1);
        blocks.push(block);
        rest = next;
    }
    if !rest.is_empty() {
        blocks.push(rest);
    }
    let parsed: Result<Vec<_>, _> = blocks
        .into_par_iter()
        .map(load_official_from_reader)
        .collect();
    match parsed {
        Ok(parts) => Ok(parts.into_iter().flatten().collect()),
        Err(_) => load_official_from_reader(bytes),
    }
}

/// 官方数据加载：KARZS_DATA_DIR → 默认仓库旁 data/（S5 打包后 = exe 旁）。
pub fn load_official() -> anyhow::Result<OfficialData> {
    let root = data_root();
    let cards = parse_cards(
        &std::fs::read(root.join("官方导出_official/cards.jsonl")).context("读取 cards.jsonl")?,
    )
    .context("解析 cards")?;
    let relations = load_relations_from_reader(
        std::fs::File::open(root.join("官方导出_official/relations.jsonl"))
            .context("打开 relations.jsonl")?,
    )
    .context("解析 relations")?;
    let hqs = load_hq_placeholders_from_reader(std::io::BufReader::new(
        std::fs::File::open(root.join("AI索引_ai-index/hqs.json")).context("打开 hqs.json")?,
    ))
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

/// 卡组图内嵌兜底字体（T47 出图；与界面同一两份子集。resolve_fonts 链路 =
/// 自定义 → 系统微软雅黑 → 这里兜底，决策 #95②——正常 Windows 路径走不到内嵌）。
const DECK_IMG_FONT_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/SourceHanSansSC-Regular.subset.ttf");
const DECK_IMG_FONT_BOLD: &[u8] =
    include_bytes!("../assets/fonts/SourceHanSansSC-Medium.subset.ttf");

/// T08 字体子集（决策 #18）：构建期 pyftsubset 按 data 字符集裁剪
/// （`tools/data/subset_fonts.py`——1688 字符 0.79MB/字重 + cmap 覆盖断言 +
/// OFL 随库），include_bytes! 内嵌进 exe，运行时零外部字体依赖。
/// KARZS_FONT_DIR 仍可覆盖为全量 TTF（调试新字形用）。
/// 缺字回退 = egui 内置字体链（default_fonts feature 保留）：微软雅黑为 .ttc、
/// ab_glyph 不支持直接加载，任务卡原「系统雅黑兜底」以此替代（T08 验收 = cmap
/// 覆盖断言 + 卡名全渲染快照目测，见
/// `archive/2026-12-19-restructure/acceptance/m02-home-shell/T08-字体子集.md`）。
pub fn dev_fonts() -> egui::FontDefinitions {
    const SUBSET_REGULAR: &[u8] =
        include_bytes!("../assets/fonts/SourceHanSansSC-Regular.subset.ttf");
    const SUBSET_MEDIUM: &[u8] =
        include_bytes!("../assets/fonts/SourceHanSansSC-Medium.subset.ttf");
    let mut fonts = egui::FontDefinitions::default();
    let external_dir = std::env::var_os("KARZS_FONT_DIR").map(PathBuf::from);
    let sources: [(&str, &[u8], Option<&str>); 2] = [
        (
            "kz-han",
            SUBSET_REGULAR,
            Some("SourceHanSansSC-Regular.ttf"),
        ),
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
            None => egui::FontData::from_static(embedded),
        };
        fonts
            .font_data
            .insert(id.to_owned(), std::sync::Arc::new(data));
    }
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "kz-han".to_owned());
    // T89 说明书的六个缺字单独回退，避免更动主字库影响现有页面（坑 #81）。
    fonts.font_data.insert(
        "kz-guide".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/guide.ttf"
        ))),
    );
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("kz-guide".into());
    fonts.families.insert(
        egui::FontFamily::Name(style::MEDIUM.into()),
        vec!["kz-han-medium".to_owned(), "kz-han".to_owned()],
    );
    fonts
}

/// 挂起的确认动作（共用 [`widgets::confirm::ConfirmDialog`]）。
#[derive(Clone, Default, PartialEq, Eq)]
enum PendingConfirm {
    #[default]
    DeleteDeck,
    ConvertDiy,
    /// T50：彻底删除回收站条目（携带条目 id）。
    PurgeTrash(String),
    /// T50：清空回收站（#101④「全部删除」）。
    TrashPurgeAll,
    /// T83：手动备份（满 7 先移除最早一份的确认已过，执行侧再判滚动轮换）。
    BackupNow,
    /// T83：恢复备份（携带备份主文件名）。
    RestoreBackup(String),
    /// fix-B8：卡组 zip 导入确认（>1 GiB 才挂起；携带待导入包路径，
    /// 确认 → [`App::import_deck_zip_at`]）。
    ImportDeckZip(PathBuf),
    /// fix-B8：DIY zip 导入确认（>1 GiB 才挂起；携带待导入包路径，
    /// 确认 → [`App::run_diy_zip_import`]）。
    ImportDiyZip(PathBuf),
}

/// fix-B8 导入确认浮层文案（卡组包）：(标题, 正文行)。正文 = 文件名、套数
/// （清点不出给原因行）、解压后约体积。独立纯函数：快照测试注入探测值直接
/// 驱动，不必造 >1 GiB 真包。
pub fn deck_import_confirm_text(
    probe: &kz_store::PackProbe,
    file_name: &str,
) -> (String, Vec<String>) {
    let mut lines = vec![format!("文件：{file_name}")];
    lines.push(match probe.deck_count {
        Some(n) => format!("卡组：{n} 套"),
        None => "卡组：未能清点".to_owned(),
    });
    if let Some(note) = probe.deck_note.as_deref() {
        lines.push(confirm_note_line(note));
    }
    lines.push(format!("解压后约：{}", human_bytes(probe.total_bytes)));
    ("导入卡组包".to_owned(), lines)
}

/// fix-B8 导入确认浮层文案（DIY 包）：(标题, 正文行)。正文 = 文件名、卡数、
/// 预设数（各自清点不出给原因行）、解压后约体积。
pub fn diy_import_confirm_text(
    probe: &kz_store::DiyZipProbe,
    file_name: &str,
) -> (String, Vec<String>) {
    let mut lines = vec![format!("文件：{file_name}")];
    lines.push(match probe.card_count {
        Some(n) => format!("卡牌：{n} 张"),
        None => "卡牌：未能清点".to_owned(),
    });
    if let Some(note) = probe.card_note.as_deref() {
        lines.push(confirm_note_line(note));
    }
    lines.push(match probe.template_count {
        Some(n) => format!("预设：{n} 条"),
        None => "预设：未能清点".to_owned(),
    });
    if let Some(note) = probe.template_note.as_deref() {
        lines.push(confirm_note_line(note));
    }
    lines.push(format!("解压后约：{}", human_bytes(probe.total_bytes)));
    ("导入 DIY 包".to_owned(), lines)
}

/// fix-B8：确认浮层清点原因行（探测的中文备注；面板宽 360、左起 28px，一行
/// 约 24 个全角字——超长截断加省略号，全文在导入失败 / 结果路径仍可见）。
fn confirm_note_line(note: &str) -> String {
    const MAX_CHARS: usize = 24;
    if note.chars().count() <= MAX_CHARS {
        format!("· {note}")
    } else {
        let cut: String = note.chars().take(MAX_CHARS).collect();
        format!("· {cut}…")
    }
}

/// fix-B8：解压后体积人类可读（二进制单位，阈值 1 GiB = 2³0 同族）：
/// ≥1 GiB 两位小数、≥1 MB 一位、≥1 KB 一位、其余整字节。
fn human_bytes(total: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    const GIB: f64 = 1024.0 * MIB;
    let b = total as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KB", b / KIB)
    } else {
        format!("{total} B")
    }
}

/// fix-B8：浮层文件名行取文件名（取不到 = 显示完整路径）。
fn import_file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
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
    /// 首页（T22，决策 #56 三屏宣传画面；本轮骨架，三屏随 T22-②③ 填充）。
    pub home: pages::home::HomePage,
    /// 首页宣传截图目录（T22-②）：字段化供快照测试指空路径（占位灰底确定性，坑 #35 同款）。
    pub shots_dir: PathBuf,
    /// 持久化应用状态（T22-①，决策 #56⑤）：启动落点 / 各页位置 / 动态列对象名；
    /// 内存内随时更新，落盘在 on_exit（state.rs：体验加速器，坏档回默认）。
    pub state: state::AppState,
    /// 今日一卡（T22 第三屏，#56：每次启动随机一张可构筑官方卡；kz-core
    /// random_buildable_card + 系统时间种子）。测试确定性：直接覆盖本 pub 字段。
    pub today_card: Option<String>,
    /// 卡牌墙随机卡池（T22 四层背景，2026-12-11 返工）：构造时 random_buildable_sample
    /// 抽好固定序（同种子派生——两次启动墙不同）。测试确定性：直接覆盖本 pub 字段。
    pub wall_cards: Vec<String>,
    /// 数据条版本号（T22-③，counts.json official_version；构造读一次）。
    pub official_version: String,
    pub media: CardMedia,
    /// 卡图源句柄（T47 面板「出图」读卡图字节；与 media 内部同一实例，clone 共享）。
    pub card_images: Arc<kz_media::CardSource>,
    pub top_bar: widgets::top_bar::TopBar,
    pub toast: widgets::toast::ToastHost,
    pub hotkeys: Vec<widgets::hotkeys::Hotkey>,
    pub first_frame: bool,
    /// T23 性能取证（KARZS_PERF=1 启用，构造读一次）：帧计数 + 每 5s 打印一次
    /// ——静止零重绘（Δ帧数=0）与动效帧间隔（连开浮层看节奏）的 release 测量通道。
    pub perf_log: bool,
    pub perf_frame_count: u64,
    pub perf_last_report: Instant,
    /// 离开首页释放轮播图。恢复备份回到首页时重新允许加载和驱逐。
    pub home_evicted: bool,
    /// T94 自动快照通道（仅 debug+dev-shot 读取，release 恒 None）：KARZS_DEV_SHOT
    /// 设定时主界面稳定后拍一张即退——模拟键盘会被用户前台活动抢断（坑 #21 本轮实证）。
    pub dev_shot_pending: Option<String>,
    /// 同上：主界面起算的帧计数，攒够才拍（等 M-01 淡入完成）。
    pub dev_shot_frame: u32,
    /// 连拍会话（决策 #72；仅 debug+dev-shot）：按住 Shift+F11 期间或连拍脚本运行时有值。
    #[cfg(all(debug_assertions, feature = "dev-shot"))]
    pub dev_burst: Option<dev_shot::Burst>,
    /// 建窗时写入一次，原生文件对话框和调试取证共用。无窗口测试为 None。
    pub window_hwnd: Option<isize>,
    #[cfg(test)]
    cards_export_target: Option<std::path::PathBuf>,
    /// 用户库句柄（T26 接入，T27 卡组页起用）：bin 启动时 open_user_db 注入；
    /// kittest 快照等无库路径为 None。
    pub store: Option<kz_store::Store>,
    /// 卡组缓存（T27）：构造时 store 有则读一次；快照测试直接设（pub 同 today_card 先例）。
    /// 写侧变更（T29 高亮/删除）时同步刷新。
    pub decks: Vec<kz_core::Deck>,
    /// 卡组库页（T27）。
    pub decks_page: pages::decks::DecksPage,
    /// 新建卡组浮层（T28；内存态不落盘）。
    pub deck_new: pages::deck_new::DeckNewPage,
    /// 设置卡组封面浮层（T48 / #102：确认后直接覆盖 cover_card_id）。
    pub deck_cover: pages::deck_cover::DeckCoverPage,
    /// 回收站浮层（T50 / #101④）：动作上报，落库与二次确认在 app.rs。
    pub deck_trash: pages::deck_trash::DeckTrashPage,
    /// zip 导出勾选浮层（T51 / #101⑤ B 方案）。
    pub pack_export: pages::pack_io::PackExportPage,
    /// zip 导入结果浮层（T51 / #101⑤，设置键可关）。
    pub pack_report: pages::pack_io::PackReportPage,
    /// 设置页（T82 / 产品 §3.10）：控件改动入 pending_writes，落库在 settings_after_show。
    pub settings_page: pages::settings::SettingsPage,
    /// 通用二次确认浮层（T29：删除卡组等危险操作共用）。
    pub confirm: widgets::confirm::ConfirmDialog,
    /// 加入卡组浮层（T31；内存态不落盘）。
    pub deck_join: pages::deck_join::DeckJoinPage,
    /// 送入白板浮层（T62 / 产品 66；内存态不落盘）。
    pub board_join: pages::board_join::BoardJoinPage,
    /// 卡组编辑器（T35；内存态，卡组本体仍在 decks 缓存 / user.db）。
    pub deck_edit: pages::deck_edit::DeckEditPage,
    /// 测评白板（T55；工作副本内存态，离页 flush 落库——不做自动保存，T60 接）。
    pub board: pages::board::BoardPage,
    /// 数据分析（T67 三栏骨架；T71 起参数面按卡组落库 / 恢复 +「数据分析」入口）。
    pub analysis: pages::analysis::AnalysisPage,
    /// DIY 编辑器（T77 批次 a：三栏骨架 + Common{单位|指令} + 后台渲染链；页
    /// 自管状态，保存 / 发号走 store——App.diy 是卡牌库的 DIY 卡缓存，勿混）。
    pub diy_editor: pages::diy::DiyPage,
    /// 当前挂起的确认动作（T36：删除卡组 / 官方转 DIY 共用 confirm 浮层）。
    pending_confirm: PendingConfirm,
    /// 减少动效旗标（T82 / #106：REDUCE_MOTION 缓存，每帧喂 `anim::set_reduce_motion`
    /// 写 ctx data——动效件读同一 Context，跨页零传递）。
    pub reduce_motion: bool,
    /// 精确输入开关（T82c / 产品 90：PRECISE_INPUT 缓存，每帧喂
    /// `num_field::set_precise_input` 写 ctx data——NumField 簇读同一 Context）。
    pub precise_input: bool,
    /// 顶栏四统计勾选缓存（T84 / TOPBAR_STATS，顺序 = kz-core `TOPBAR_STAT_KEYS`）：
    /// 启动读一次；设置页勾选即时同步（settings_after_show）、恢复后随库重读。
    pub topbar_stats_shown: [bool; 4],
    /// 启动窗口尺寸（T84 / WINDOW_SIZE 键 `[宽, 高]` 逻辑像素；None = 程序默认）：
    /// sw 宿主建窗后应用，仍过 #55④ 钳制。
    pub start_window_size: Option<[u32; 2]>,
    /// 每日备份完成回传（T84 recents 备份事件）：后台线程建份成功 → 备份名经信道
    /// 回传，主线程每帧取走写 state.recents（App 状态不跨线程——线程安全路径）。
    daily_backup_rx: Option<std::sync::mpsc::Receiver<String>>,
    /// 冷启动每日备份线程句柄（A6 挂账拍板 2026-12-18）：「恢复备份」换库前必须
    /// join 收尾——备份线程持独立连接（含图片包可跑数秒），Windows 下文件占用会让
    /// restore 换名失败或备份撕裂。
    daily_backup_join: Option<std::thread::JoinHandle<()>>,
    /// 本帧还在编辑器 / 白板页（离页 flush 的「刚离开首帧立即试一次」闸；A6 F1
    /// 失败保留会话后，后续帧的落库重试以页内 save_due 到点为闸，不逐帧硬闯）。
    editor_on_page: bool,
    board_on_page: bool,
    /// 退出窗口尺寸已落键闸（T84：CloseRequested 与 exiting 兜底双路径只写一次）。
    window_size_saved: bool,
    /// 系统剪贴板（T47 粘贴导入读侧；写侧走 egui `copy_text` 平台出口）。
    clipboard: egui_winit::clipboard::Clipboard,
    /// DIY zip 导入后台回传（T79）：线程搬走 Store（Connection 单写者随迁），
    /// 完成后经信道归还；None = 无在途导入（在途期 self.store = None）。
    diy_import_rx: Option<
        std::sync::mpsc::Receiver<(
            kz_store::Store,
            kz_store::Result<kz_store::diy::DiyImportReport>,
        )>,
    >,
    /// DIY 导入进度浮层（在途遮罩；完成 / 失败即关）。
    diy_import_progress: widgets::modal::Modal,
    /// T26 坏库自愈提示（决策 #22）：sw 宿主启动时赋值，首帧转 toast 后置 None。
    pub startup_recovery: Option<String>,
    /// 启动时卡组读失败的原因（读失败 ≠ 没有卡组）：首帧转 toast 后置 None。
    pub startup_decks_error: Option<String>,
}

/// 数据已就绪的构造入口。与桌面启动共用资源准备和 App 构造。
/// `media_img_dir = Some(空路径)` 时瓦片全灰底（T95 快照确定性，坑 #35 同款）；
/// `with_preheat`：bin = true（读取已有缩略图缓存）；测试 = false（headless 直接进主界面）；
/// `state`：调用方加载好传入（bin 读盘 / 测试手造——测试不碰真档）。
pub fn build_app_ctx(
    ctx: &egui::Context,
    data: OfficialData,
    with_preheat: bool,
    media_img_dir: Option<PathBuf>,
    state: state::AppState,
    store: Option<kz_store::Store>,
) -> App {
    let resources = prepare_resources(ctx, with_preheat, media_img_dir);
    build_app(ctx, resources, data, state, store)
}

pub(crate) struct StartupResources {
    media: CardMedia,
    card_images: Arc<kz_media::CardSource>,
    test_fonts: bool,
    with_preheat: bool,
}

/// 只读卡图和已有缓存的目录，不等用户库。缺失的缩略图仍由首帧提交后触发生成。
pub(crate) fn prepare_resources(
    ctx: &egui::Context,
    with_preheat: bool,
    media_img_dir: Option<PathBuf>,
) -> StartupResources {
    let img_dir = media_img_dir
        .clone()
        .unwrap_or_else(|| data_root().join("卡牌图片_images"));
    let thumbs_zip = with_preheat.then(|| match &media_img_dir {
        Some(_) => img_dir.join("thumbs.zip"),
        None => user_root().join("cache/thumbs.zip"),
    });
    // 卡图容器与卡图目录同级（data/cards.zip）；测试目录下若无容器 → 目录回落 → 灰底。
    let cards_zip = Some(img_dir.with_file_name("cards.zip"));
    let card_images = Arc::new(kz_media::CardSource::open(img_dir, cards_zip));
    style::install(ctx, dev_fonts());
    StartupResources {
        media: CardMedia::new(ctx.clone(), Arc::clone(&card_images), thumbs_zip),
        card_images,
        test_fonts: media_img_dir.is_some(),
        with_preheat,
    }
}

pub(crate) fn build_app(
    ctx: &egui::Context,
    resources: StartupResources,
    data: OfficialData,
    state: state::AppState,
    mut store: Option<kz_store::Store>,
) -> App {
    // 卡组缓存（T27）：store 有则读一次；无库（快照/降级）= 空。排序同写后刷新
    // （规则在 kz-core `sort_for_library`，接口列表与界面共用）。
    // 读失败 ≠ 没有卡组：让卡组库保持空态会让用户以为数据全丢（还会往同一个库上重建），
    // 所以把错误带到首帧 toast（`startup_decks_error`），列表仍留空。
    let mut migrate_error = None;
    let mut decks_read_error = None;
    // T98 / #91④ 启动即分类迁移：重判 mode + DIY 默认名全局重编号（幂等，无变更零写）。
    // 失败不阻塞启动（下次启动重试），但要让用户看见，而不是静默带着旧形态跑。
    if let Some(s) = store.as_mut() {
        if let Err(e) = s.migrate_deck_classification(&data) {
            migrate_error = Some(e.to_string());
        }
    }
    let mut decks = match store.as_ref().map(kz_store::Store::deck_list) {
        None => Vec::new(),
        Some(Ok(list)) => list,
        Some(Err(e)) => {
            decks_read_error = Some(e.to_string());
            Vec::new()
        }
    };
    // A6 挂账拍板（2026-12-18）：迁移失败与读取失败并列一条提示（单槽会被后者
    // 覆盖）；只有一个原因时只显示那一个。
    let startup_decks_error = match (migrate_error, decks_read_error) {
        (Some(m), Some(d)) => Some(format!(
            "卡组分类迁移失败（{m}）；卡组读取失败（{d}），本次以空列表启动"
        )),
        (Some(m), None) => Some(format!("卡组分类迁移失败（{m}），名称与模式可能未更新")),
        (None, Some(d)) => Some(format!("卡组读取失败（{d}），本次以空列表启动")),
        (None, None) => None,
    };
    kz_core::deck::sort_for_library(&mut decks);
    // T80 / 产品 88 前半：DIY 卡牌库索引缓存（store 有则读一次；写侧变更由
    // refresh_diy_index 重建）。thumb_rel 以绝对路径落位——kz-media CardSource
    // 目录回落 `root.join(rel)` 对绝对路径整体替换，官方容器 / 目录链路不受影响。
    let diy = load_diy_index(store.as_ref());
    let mut cards = pages::cards::CardsPage::new(&data);
    // 卡牌列表默认形式（T84 / CARDS_LIST_FORM / 产品 13「设置可选默认形式」）：
    // 键只定初始值，会话内侧栏手动切换仍内存态、不回写键。
    if let Some(s) = store.as_ref() {
        if let Ok(Some(raw)) = s.setting_get(kz_core::settings::keys::CARDS_LIST_FORM) {
            cards.set_default_list_form(kz_core::settings::cards_list_form_or(Some(&raw)));
        }
    }
    // 启动落点（决策 #56）：上次退出页；首次运行 / 键失效 → Home（新默认落点页）。
    let landing = state
        .last_page
        .as_deref()
        .and_then(pages::Page::from_key)
        .unwrap_or(pages::Page::Home);
    // 今日一卡（#56：每次启动随机一张可构筑官方卡；时间种子在启动方——kz-core
    // 纯结构不碰时钟）。空数据集 → None（防御；1745 卡实际不发生）。
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let today_card = random_buildable_card(&data, &mut Rng::new(seed)).map(|c| c.id.clone());
    // 卡牌墙池（2026-12-11 返工）：同一时间种子派生（旋转 32 位防同序——洗牌路径
    // 与今日一卡错开），WALL_POOL 张不重复可构筑卡；墙格循环取用。
    let wall_cards = random_buildable_sample(
        &data,
        &mut Rng::new(seed.rotate_left(32)),
        pages::home::WALL_POOL,
    )
    .into_iter()
    .map(|c| c.id.clone())
    .collect();
    let official_version = official_version();
    // 第二屏中图所属页（决策 #56）：上次会话最后所在功能页；无 → 默认 Cards（第 0 项）。
    let center_idx = state
        .last_function_page
        .as_deref()
        .and_then(pages::Page::from_key)
        .and_then(|p| pages::Page::ALL.iter().position(|&x| x == p))
        .unwrap_or(0);
    // bin 启动播 M-19 入场，首页首帧才设钟。
    // 测试走 build_app_with 恒 false = 终态，快照确定性不随时钟漂移。
    let mut home = pages::home::HomePage::new();
    home.center_idx = center_idx;
    home.entrance_pending = resources.with_preheat;
    // 设置页（T82）：启动读一次键表（容错回落默认），减少动效旗标随之装配。
    let mut settings_page = pages::settings::SettingsPage::default();
    settings_page.reload(store.as_ref());
    let reduce_motion = settings_page.reduce_motion();
    // 精确输入开关（T82c）：同一套容错读（kz-core `bool_or`）作 ctx 旗标初值
    // （缺省 true = NumField 簇照常显示；无库 = 缺省）。
    let precise_input = store
        .as_ref()
        .and_then(|s| {
            s.setting_get(kz_core::settings::keys::PRECISE_INPUT)
                .ok()
                .flatten()
        })
        .is_none_or(|v| kz_core::settings::bool_or(Some(v.as_str()), true));
    // 键位表（T92）：启动从 settings 键 SHORTCUTS 读（kz-core 容错读 + kz-app 键名
    // 转换，坏行 / 缺行回落默认表）——「重启还在」的读侧半边。
    let hotkeys = store
        .as_ref()
        .and_then(|s| {
            s.setting_get(kz_core::settings::keys::SHORTCUTS)
                .ok()
                .flatten()
        })
        .map(|raw| widgets::hotkeys::table_from_json(&raw))
        .unwrap_or_else(widgets::hotkeys::default_table);
    // 每日自动备份（T83 / 产品 93）：每天第一次启动建一份（含图片包）。后台线程
    // 不挡首帧（决策 #67 响应红线；P3 冷启动优化不回退）——create_backup 自带
    // 独立连接，不搬 Store（单写者不受影响，WAL 多连接读一致）；失败只留日志
    // （备份是保险不是门槛，T26 安全副本同口径）。T84：建份成功经信道回传备份名，
    // 主线程写 state.recents 备份事件（App 状态不跨线程）。
    let (daily_backup_rx, daily_backup_join) = store
        .as_ref()
        .map(|s| {
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let db = s.db_path().to_path_buf();
            let images = s.images_root().to_path_buf();
            let backups = crate::pages::settings::backups_dir_of(&db);
            // 判重接线 fix-B1（A1 审计 F5）：库份 + 当日图片包双条件——zip 打包失败过
            // 的当天，下次启动自动补做（旧 daily_backup_needed 只看库份）。
            let join = std::thread::spawn(move || {
                let today = kz_store::today_utc();
                if !kz_store::daily_backup_needed_full(&backups, &today, &images) {
                    return;
                }
                match kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily) {
                    Ok(item) => {
                        let _ = tx.send(item.name);
                    }
                    Err(e) => tracing::warn!(error = %e, "每日自动备份失败（不影响本次使用）"),
                }
            });
            (Some(rx), Some(join))
        })
        .unwrap_or((None, None));
    // 顶栏四统计勾选（T84 / TOPBAR_STATS）：容错读（缺行 / 坏行回落 ["cards","diy"]），
    // 顺序口径 = kz-core TOPBAR_STAT_KEYS（cards / diy / decks / boards）。
    let topbar_stats_raw = store
        .as_ref()
        .and_then(|s| s.setting_get(kz_core::settings::keys::TOPBAR_STATS).ok())
        .flatten();
    let topbar_stats_sel = kz_core::settings::topbar_stats_or(topbar_stats_raw.as_deref());
    let mut topbar_stats_shown = [false; 4];
    for (i, k) in kz_core::settings::TOPBAR_STAT_KEYS.iter().enumerate() {
        topbar_stats_shown[i] = topbar_stats_sel.contains(k);
    }
    // 顶栏默认收起（T84 / TOPBAR_COLLAPSED）：只定启动初始态（会话内切换即时落库，
    // 不回写本键口径照旧版 live.js「切换即 save」——切的是现状键，本键读侧同源）。
    let topbar_collapsed = store
        .as_ref()
        .and_then(|s| {
            s.setting_get(kz_core::settings::keys::TOPBAR_COLLAPSED)
                .ok()
        })
        .flatten()
        .is_some_and(|v| kz_core::settings::bool_or(Some(v.as_str()), false));
    let mut top_bar = widgets::top_bar::TopBar::new();
    top_bar.expanded = !topbar_collapsed;
    // 启动窗口尺寸（T84 / WINDOW_SIZE）：null / 缺行 / 坏形状 → None（程序默认）。
    let start_window_size = store
        .as_ref()
        .and_then(|s| s.setting_get(kz_core::settings::keys::WINDOW_SIZE).ok())
        .flatten()
        .and_then(|raw| serde_json::from_str::<Option<[u32; 2]>>(&raw).ok())
        .flatten();
    App {
        data,
        // DIY 数据源（T18 视图 + T80 真数据）：卡牌库混合 / DIY 模式的 DIY 列表。
        diy,
        icon_dir: icon_dir(),
        route: pages::Route::starting_at(landing),
        cards,
        home,
        shots_dir: home_shots_dir(),
        state,
        today_card,
        wall_cards,
        official_version,
        media: resources.media,
        card_images: resources.card_images,
        top_bar,
        toast: widgets::toast::ToastHost::new(),
        hotkeys,
        first_frame: true,
        perf_log: std::env::var_os("KARZS_PERF").is_some(),
        perf_frame_count: 0,
        perf_last_report: Instant::now(),
        home_evicted: false,
        // T94：KARZS_DEV_SHOT 设定名称 → 主界面稳定后自动快照一张即退（agent 无头取证）。
        dev_shot_pending: dev_shot_env(),
        dev_shot_frame: 0,
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        dev_burst: None,
        window_hwnd: None,
        #[cfg(test)]
        cards_export_target: None,
        decks_page: pages::decks::DecksPage::default(),
        deck_new: pages::deck_new::DeckNewPage::default(),
        deck_cover: pages::deck_cover::DeckCoverPage::default(),
        deck_trash: pages::deck_trash::DeckTrashPage::default(),
        pack_export: pages::pack_io::PackExportPage::default(),
        pack_report: pages::pack_io::PackReportPage::default(),
        settings_page,
        confirm: widgets::confirm::ConfirmDialog::default(),
        deck_join: pages::deck_join::DeckJoinPage::default(),
        board_join: pages::board_join::BoardJoinPage::default(),
        deck_edit: pages::deck_edit::DeckEditPage::default(),
        board: pages::board::BoardPage::default(),
        analysis: pages::analysis::AnalysisPage::default(),
        diy_editor: pages::diy::DiyPage::new_with_ctx(
            ctx.clone(),
            pages::diy::DiyAssets {
                card_make_dir: data_root().join("diy-assets/CardMake"),
                font_roots: diy_font_roots(resources.test_fonts),
            },
        ),
        pending_confirm: PendingConfirm::DeleteDeck,
        reduce_motion,
        precise_input,
        topbar_stats_shown,
        start_window_size,
        daily_backup_rx,
        daily_backup_join,
        editor_on_page: false,
        board_on_page: false,
        window_size_saved: false,
        // SAFETY: 不传显示句柄（Windows 的 arboard 不需要；sw 探针同款，坑 #0 口径）。
        clipboard: unsafe { egui_winit::clipboard::Clipboard::new(None) },
        diy_import_rx: None,
        diy_import_progress: widgets::modal::Modal::new(),
        decks,
        store,
        startup_recovery: None,
        startup_decks_error,
    }
}

/// DIY 卡牌库索引读侧（T80 / 产品 88 前半）：store 缺失（快照 / 降级）= 空列表；
/// 读失败 = 空列表（与 decks 启动读同款口径，错误不在这里出声——启动期 toast 通道
/// 未就绪，首次刷新由 refresh_diy_index 补）。thumb_rel 以**绝对路径**落位：
/// kz-media `CardSource::read` 目录回落 = `root.join(rel)`，Rust `join` 对绝对
/// 路径整体替换 → 官方容器 / 目录链路零改动即可命中 `<db 父目录>/diy/` 缩略
/// （kz-media 白名单外不改源的最小方案，验收文档偏差记录）。
fn load_diy_index(store: Option<&kz_store::Store>) -> Vec<DiyCard> {
    let Some(s) = store else {
        return Vec::new();
    };
    // rel 前缀 `diy/` 相对 db 父目录（kz-store 落盘口径 `用户数据_user/diy/…`）。
    let root = s.db_path().parent();
    match s.list_cards_for_index() {
        Ok(list) => absolutize_diy_thumbs(list, root),
        Err(_) => Vec::new(),
    }
}

/// thumb_rel 相对路径 → 绝对路径（rel 自带 `diy/` 前缀，相对 db 父目录；空串与
/// 已是绝对路径原样保留）。
fn absolutize_diy_thumbs(
    mut list: Vec<DiyCard>,
    diy_root: Option<&std::path::Path>,
) -> Vec<DiyCard> {
    let Some(root) = diy_root else {
        return list;
    };
    for c in &mut list {
        if c.thumb_rel.is_empty() {
            continue;
        }
        let p = std::path::Path::new(&c.thumb_rel);
        if p.is_absolute() {
            continue;
        }
        c.thumb_rel = root.join(p).to_string_lossy().into_owned();
    }
    list
}

/// 渲染主体（S1 解耦，原 eframe::App::ui）：sw 主路径 `run_ui` 传入 root Ui 调用，
/// 与原 eframe 0.38 glow 集成传参语义一致（kittest build_ui_state 同款）。
impl App {
    /// DIY 卡牌库索引缓存重建（T80 / 产品 88 前半）：`list_cards_for_index` →
    /// thumb_rel 绝对路径化（读侧解释见 [`load_diy_index`])。失败 toast 出声保留
    /// 旧缓存（T29 星标同类坑：静默保留会让「刚存的 DIY 卡不出现」像写丢）。
    fn refresh_diy_index(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_ref() else {
            return;
        };
        let root = store.db_path().parent();
        match store.list_cards_for_index() {
            Ok(list) => self.diy = absolutize_diy_thumbs(list, root),
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("DIY 库读取失败：{e}"),
            ),
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.report_perf(ui);

        self.leave_editor_flush(ui);
        self.leave_board_flush(ui);
        self.evict_home_icons_once();
        self.first_frame(ui);

        let ctx = ui.ctx().clone();
        self.media.poll();

        // 减少动效旗标每帧喂入（T82 / #106）：`widgets::anim` 闸从 ctx data 读，
        // 位移类动效直接到位、透明度照常过渡。
        widgets::anim::set_reduce_motion(&ctx, self.reduce_motion);
        // 精确输入开关每帧喂入（T82c）：`widgets::num_field` 簇从 ctx data 读，
        // 关时隐藏数值输入框与 ± 步进（只留滑杆本体）。
        widgets::num_field::set_precise_input(&ctx, self.precise_input);

        // 每日备份完成回传（T84 / recents 备份事件）：与手动备份 / 恢复同键
        // "backup"（最新事件覆盖旧值），首页动态列机制用（footer 动态列仍按
        // 决策 #56 五页渲染，键不入列）。
        if let Some(rx) = self.daily_backup_rx.as_ref() {
            while let Ok(name) = rx.try_recv() {
                self.state.recents.insert(
                    "backup".to_owned(),
                    state::RecentEntry {
                        object: Some(name),
                        kind: "备份".to_owned(),
                    },
                );
            }
        }

        #[cfg(debug_assertions)]
        widgets::anim_lab::show(ui);

        let (count, count_label) = self.top_bar(ui, &ctx);
        self.dev_shot_hooks(ui, count, count_label);
        // T92：切离设置页 = 放弃录制（决策 #43「切页 = 放弃，该行回到修改前」——
        // 录制未落库，回滚即清态）。
        if self.route.current != pages::Page::Settings {
            self.settings_page.cancel_recording();
        }
        self.hotkeys(&ctx);

        // T80 刷新钩子：DIY 页保存 / 删除 / zip 导入置位的库变更标记 → 重建卡牌库
        // DIY 索引缓存（产品 88：卡牌库 DIY 模式能看到刚保存的卡）。
        if self.diy_editor.take_library_changed() {
            self.refresh_diy_index(&ctx);
        }

        self.dispatch_page(ui, &ctx);

        self.show_overlays(ui, &ctx);

        // 状态提示画在页面之上（M-03）。
        self.toast.draw(&ctx);
    }

    /// 帧收尾的性能账（KARZS_PERF=1）：帧计数 + 每 5s 一行（静止 Δ=0 = 零重绘证据）。
    fn report_perf(&mut self, ui: &egui::Ui) {
        // T23 性能取证：帧计数；KARZS_PERF=1 时每 5s 报一次（静止时 Δ=0 = 零重绘证据）。
        // 测账模式每帧自唤醒（首帧就要请求——否则静止后 perf 块永无执行机会）；
        // 正常模式零成本不受影响。
        self.perf_frame_count += 1;
        if self.perf_log {
            if self.perf_last_report.elapsed().as_secs() >= 5 {
                println!(
                    "[perf] 5s 帧数 = {} | Rust堆 {:.0}MB | 纹理池 grid={} icons={} (grid上限 {})",
                    self.perf_frame_count,
                    crate::heap_live_bytes() as f32 / 1048576.0,
                    self.media.grid_len(),
                    self.media.icon_len(),
                    kz_media::CACHE_MAX
                );
                // GPU 纹理账目：egui 纹理表全遍历（atlas 字体 + 页面位图），像素×4B ≈ 显存字节。
                let tm = ui.ctx().tex_manager();
                let tm = tm.read();
                let (mut n, mut total, mut biggest) = (0usize, 0u64, (0u32, 0u32));
                for (_id, m) in tm.allocated() {
                    n += 1;
                    let [w, h] = m.resolution;
                    total += (w as u64) * (h as u64) * m.bytes_per_pixel as u64;
                    if (w * h) as u64 * m.bytes_per_pixel as u64 > (biggest.0 * biggest.1) as u64 {
                        biggest = (w as u32, h as u32);
                    }
                }
                println!(
                    "[perf] egui纹理 n={} 总量 {:.0}MB 最大 {}×{}",
                    n,
                    total as f64 / 1048576.0,
                    biggest.0,
                    biggest.1
                );
                self.perf_last_report = Instant::now();
                self.perf_frame_count = 0;
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(5));
        }
    }

    /// 离开编辑器（T36 / #84）：未落库改动（含未提交名称）最后 flush 一次，随后清会话 + 缓存重排。
    /// 保存失败不重置会话（A6 审计 F1）：草稿 + 撤销栈留在页内可重试，重试以页内
    /// save_due（retry_save_later 重排的 800ms）到点为闸，不逐帧硬闯。
    fn leave_editor_flush(&mut self, ui: &egui::Ui) {
        if self.route.current == pages::Page::DeckEdit {
            self.editor_on_page = true;
            return;
        }
        if self.deck_edit.deck_id().is_none() {
            return;
        }
        let ctx = ui.ctx().clone();
        let now = ctx.time();
        // 刚离页的首帧：名称缓冲并入工作副本并立即落库一次（原行为，最后一次机会）。
        if self.editor_on_page {
            self.editor_on_page = false;
            if let Some(draft) = self.deck_edit.draft_for_exit() {
                if !self.persist_editor_deck(ui.ctx(), &draft) {
                    self.request_save_retry(&ctx); // 失败：会话保留，等下一个到点帧
                    return;
                }
            }
            self.deck_edit = pages::deck_edit::DeckEditPage::default();
            self.refresh_decks(ui.ctx());
            return;
        }
        // 之后的帧：以页内 800ms 防抖到点为闸（retry_save_later 重排的节奏）重试。
        if let Some(draft) = self.deck_edit.take_save_request(now) {
            if !self.persist_editor_deck(ui.ctx(), &draft) {
                self.request_save_retry(&ctx);
                return;
            }
            self.deck_edit = pages::deck_edit::DeckEditPage::default();
            self.refresh_decks(ui.ctx());
        } else if self.deck_edit.is_dirty() {
            self.request_save_retry(&ctx); // dirty 未到点：短暂自唤醒等闸（事件驱动循环无输入不醒）
        }
    }

    /// 离开白板页（T55）：工作副本 flush 落库一次，随后重置页面状态——下次进页
    /// ensure_board 重新加载。编辑器离页 flush 同模式；保存失败不重置会话（A6 审计
    /// F1），重试以页内 save_due 到点为闸。
    fn leave_board_flush(&mut self, ui: &egui::Ui) {
        if self.route.current == pages::Page::Board {
            self.board_on_page = true;
            return;
        }
        if self.board.loaded_id.is_none() {
            return;
        }
        let ctx = ui.ctx().clone();
        let now = ctx.time();
        // 刚离页的首帧：立即 flush 一次（原行为）；之后的帧以 800ms 防抖到点为闸。
        let due_now = self.board_on_page || self.board.take_save_request(now);
        self.board_on_page = false;
        if due_now && !self.persist_board(&ctx) {
            // 失败：dirty + 重试钟留页内（persist_board 已 toast），会话保留待重试。
            self.board.retry_save_later(now);
            self.request_save_retry(&ctx);
            return;
        }
        if self.board.board_for_save().is_some() {
            self.request_save_retry(&ctx); // dirty 未到点：短暂自唤醒等闸
            return;
        }
        self.board = pages::board::BoardPage::default();
    }

    /// 保存重试等待期的自唤醒（决策 #67 事件驱动循环无输入不醒）：离页 flush 有
    /// dirty 未到点时，不唤醒就永远等不到落库帧。100ms 轮询只发生在「有草稿等重试」
    /// 的窗口，落库成功 / 会话重置后归零。
    fn request_save_retry(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// 白板工作副本落库（`board_for_save` = dirty 才有值；失败 toast 出声保留 dirty，
    /// 用户重进页面前离页再 flush 兜底——编辑器 persist_editor_deck 同纪律）。
    /// 返回 true = 已落库（T60 自动保存据此决定是否重排防抖）。
    fn persist_board(&mut self, ctx: &egui::Context) -> bool {
        let Some(store) = self.store.as_mut() else {
            return true; // 无库环境没有「待落」概念（内存态画布，T55 口径）
        };
        let now = kz_store::now_iso();
        let Some(mut board) = self.board.board_for_save() else {
            return true;
        };
        board.updated_at = now.clone();
        match store.board_update(&board, &now) {
            Ok(()) => {
                self.board.mark_saved();
                true
            }
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("白板保存失败：{e}"),
                );
                false
            }
        }
    }

    /// T59「图片」工具钮：rfd 选文件（可多选；旧版 importPicker.accept =
    /// png/jpeg/webp/gif、multiple=true）→ 导入管线。rfd 取消 = 静默返回。
    fn import_board_images_from_dialog(&mut self, ctx: &egui::Context) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_files()
        else {
            return; // 用户取消
        };
        self.import_board_images(ctx, paths);
    }

    /// T77 DIY「选择插画」：rfd 选单文件（T40 边框钮流程复用）→ 读字节 →
    /// 页内校验解码（8MB + 魔数走 [`kz_core::diy::decode_image`]）→ 置脏排渲染。
    /// headless（kittest 无窗口句柄）直接吞请求——rfd 同步模态会挂死测试。
    fn import_diy_art(&mut self, ctx: &egui::Context) {
        if self.window_hwnd.is_none() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_file()
        else {
            return; // 用户取消
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("图片读取失败：{e}"),
                );
                return;
            }
        };
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Err(msg) = self.diy_editor.set_art(bytes, name, ctx.time()) {
            self.toast.show(ctx, widgets::toast::Kind::Warn, msg);
        }
    }

    /// T78 DIY 预设输入图上传（Preset 模式左栏四个上传钮共用 rfd 通道）：
    /// 读字节 → 页内按槽位回填（校验在保存链）。headless 同 [`Self::import_diy_art`] 吞请求。
    fn import_diy_preset_img(&mut self, ctx: &egui::Context, slot: pages::diy::state::PresetSlot) {
        if self.window_hwnd.is_none() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
        else {
            return; // 用户取消
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("图片读取失败：{e}"),
                );
                return;
            }
        };
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.diy_editor.set_preset_img(slot, bytes, name);
    }

    /// T79 导出 PNG（产品 84 / 旧版 exportPng 口径）：默认名 =
    /// `{卡名}_1000x1404_{yyyyMMddHHmmss}.png`（卡名空 = 「未命名」；Windows
    /// 非法字符清洗同 image_file_name 口径）→ rfd 保存 → 页内等最新帧编码落盘
    ///（DiyPage PNG 门）。headless 吞请求（rfd 同步模态会挂死测试）。
    fn export_diy_png(&mut self, _ctx: &egui::Context) {
        if self.window_hwnd.is_none() {
            return;
        }
        let name = self.diy_editor.st.card.name.trim().to_owned();
        let base: String = if name.is_empty() {
            "未命名".to_owned()
        } else {
            name.chars()
                .map(|c| {
                    if c.is_control() || "\\/:*?\"<>|".contains(c) {
                        '_'
                    } else {
                        c
                    }
                })
                .collect()
        };
        let stamp: String = kz_store::now_iso()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(14)
            .collect();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG 图片", &["png"])
            .set_file_name(format!("{base}_1000x1404_{stamp}.png"))
            .save_file()
        else {
            return; // 用户取消
        };
        self.diy_editor.begin_png_export(path);
    }

    /// T79 打包 DIY zip（产品 89）：rfd 保存（默认 `DIY导出_{时间戳}.zip`）→
    /// store 整包导出（icons 源 = 国家图标目录）→ 落盘 toast 报路径。headless
    /// 同 [`Self::import_diy_art`] 吞请求。
    fn export_diy_zip(&mut self, ctx: &egui::Context) {
        if self.window_hwnd.is_none() {
            return;
        }
        let Some(store) = self.store.as_ref() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法导出");
            return;
        };
        let stamp: String = kz_store::now_iso()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(14)
            .collect();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("zip 压缩包", &["zip"])
            .set_file_name(format!("DIY导出_{stamp}.zip"))
            .save_file()
        else {
            return; // 用户取消
        };
        match store.diy_zip_export(&self.icon_dir) {
            Ok(bytes) => match std::fs::write(&path, &bytes) {
                Ok(()) => self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已导出 DIY zip {}", path.display()),
                ),
                Err(e) => self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("写入文件失败：{e}"),
                ),
            },
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("导出失败：{e}")),
        }
    }

    /// T79 导入 DIY 压缩包：rfd 选文件 → [`Self::begin_diy_zip_import`]。
    fn import_diy_zip_from_dialog(&mut self, ctx: &egui::Context) {
        if self.window_hwnd.is_none() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("zip 压缩包", &["zip"])
            .pick_file()
        else {
            return; // 用户取消
        };
        self.begin_diy_zip_import(ctx, path);
    }

    /// T79 整包导入（后台线程）：Store 随线程迁出（Connection 单写者随迁），
    /// 完成经信道归还；在途画进度浮层挡交互。测试直调本方法（绕 rfd）。
    /// fix-B8：先只读探测（`kz_store::diy_zip_probe`），解压后总体积 >
    /// [`kz_store::IMPORT_CONFIRM_BYTES`]（1 GiB）先弹确认浮层，确认 →
    /// [`Self::run_diy_zip_import`]；≤ 阈值或探测失败（错误仍由执行段按旧
    /// 口径报）→ 直接导入，旧交互不变。
    pub fn begin_diy_zip_import(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        if self.diy_import_rx.is_some() {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "已有导入在进行");
            return;
        }
        if let Some(probe) = kz_store::diy_zip_probe(&path)
            .ok()
            .filter(|p| kz_store::import_needs_confirm(p.total_bytes))
        {
            let (title, lines) = diy_import_confirm_text(&probe, &import_file_name(&path));
            self.pending_confirm = PendingConfirm::ImportDiyZip(path);
            self.confirm
                .ask_detail(ctx.time(), title, "", lines, "确认导入");
            return;
        }
        self.run_diy_zip_import(ctx, path);
    }

    /// DIY zip 导入执行段（原 `begin_diy_zip_import` 主体，T79）：读文件 →
    /// 后台线程整包导入。fix-B8 起由确认闸（[`Self::begin_diy_zip_import`]）
    /// 或浮层确认直接调；在途闸保留（确认浮层开着时理论上无并发入口，双保险）。
    fn run_diy_zip_import(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        if self.diy_import_rx.is_some() {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "已有导入在进行");
            return;
        }
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("读取文件失败：{e}"),
                );
                return;
            }
        };
        let Some(mut store) = self.store.take() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法导入");
            return;
        };
        let note = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let now = kz_store::now_iso();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let (tx, rx) = std::sync::mpsc::channel();
        self.diy_import_rx = Some(rx);
        self.diy_import_progress.open(ctx.time());
        ctx.request_repaint();
        std::thread::spawn(move || {
            let mut rng = kz_core::Rng::new(seed);
            let result = store.diy_zip_import(&bytes, &note, &mut rng, &now);
            let _ = tx.send((store, result));
        });
    }

    /// T79 测试探针：DIY zip 导入是否在途（Store 已迁出未归还）。
    pub fn diy_import_in_flight(&self) -> bool {
        self.diy_import_rx.is_some()
    }

    /// T79 导入回传轮询 + 在途进度浮层（App::ui 每帧调）：完成 → 归还 Store、
    /// 刷新 DIY 页缓存、toast 摘要 + 结果浮层。
    fn poll_diy_import(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.diy_import_rx.is_none() {
            return;
        }
        let done = self
            .diy_import_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        match done {
            Some((store, result)) => {
                self.diy_import_rx = None;
                self.store = Some(store);
                self.diy_import_progress.close(ctx.time());
                match result {
                    Ok(report) => {
                        let store = self.store.as_ref().expect("刚归还");
                        self.diy_editor.refresh_library(store);
                        // T80：卡牌库 DIY 索引同步（zip 导入刷新钩子，产品 88）。
                        self.diy = load_diy_index(self.store.as_ref());
                        let summary = format!(
                            "已导入 {} 张 · 预设 {} 条 · 跳过 {}",
                            report.imported,
                            report.templates_imported,
                            report.skipped.len()
                        );
                        self.toast.show(ctx, widgets::toast::Kind::Success, summary);
                        self.diy_editor.zip_report.open(ctx.time(), report);
                    }
                    Err(e) => {
                        let msg = format!("导入失败：{e}");
                        self.toast.show(ctx, widgets::toast::Kind::Error, msg);
                    }
                }
            }
            None => {
                // 在途：遮罩 + 进度面板，定时唤醒保帧循环。
                let Some((t, _)) = self.diy_import_progress.progress(ctx) else {
                    return;
                };
                self.diy_import_progress.mask(ui, t);
                widgets::modal::panel(
                    ui,
                    "diy_import_progress_panel",
                    egui::Vec2::new(320.0, 130.0),
                    t,
                    |_ui, panel, p| {
                        p.text(
                            egui::Pos2::new(panel.center().x, panel.top() + 46.0),
                            egui::Align2::CENTER_CENTER,
                            "正在导入 DIY 压缩包…",
                            egui::FontId::proportional(13.0),
                            crate::style::INK,
                        );
                        p.text(
                            egui::Pos2::new(panel.center().x, panel.top() + 78.0),
                            egui::Align2::CENTER_CENTER,
                            "导入期间用户库暂不可用",
                            egui::FontId::proportional(11.0),
                            crate::style::DIM,
                        );
                    },
                );
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
    }

    /// T59 图片导入管线（选文件与系统拖入共用汇合点）：逐文件独立成败（旧版
    /// importFiles 循环逐个 try 同款）。
    fn import_board_images(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        for path in paths {
            self.import_one_board_image(ctx, &path);
        }
    }

    /// 单张图片导入：读字节 → 大小 / 格式校验（旧版 upload_asset 口径：6MB 上限、
    /// png/jpg/webp；白板按 `image_ext` 白名单校验）→ sha256（kz-core
    /// 手写实现）→ store 落盘 + board_assets 登记（板内按内容去重）→ 图片对象入板
    /// （落板宽 ≤320 保比例、视口中心 −120/−120，旧版 addImageUrl / importFiles 同
    /// 口径）→ 页面扩展名缓存增量。
    fn import_one_board_image(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("图片读取失败：{e}"),
                );
                return;
            }
        };
        if bytes.is_empty() || bytes.len() > 6 * 1024 * 1024 {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "单张图片不能超过 6MB");
            return;
        }
        let (Some((w, h)), Some(ext)) = (
            kz_media::image_dimensions(&bytes),
            kz_media::image_ext(&bytes),
        ) else {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Warn,
                "仅支持 png/jpg/webp/gif 图片",
            );
            return;
        };
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，图片未导入");
            return;
        };
        let Some(board_id) = self.board.loaded_id.clone() else {
            return;
        };
        let sha = kz_core::sha256_hex(&bytes);
        if let Err(e) = store.board_asset_put(&board_id, &sha, ext, &bytes) {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("图片导入失败：{e}"),
            );
            return;
        }
        self.board.image_exts.insert(sha.clone(), ext.to_owned());
        // 落板尺寸：自然宽 ≤320 用自然宽（1:1），超宽 scaleToWidth(320)；高按实比。
        let vp = self.board.canvas_viewport;
        let c = self.board.view.to_canvas(vp.center());
        let w_board = (w as f32).clamp(1.0, 320.0);
        let h_board = (w_board * h as f32 / w as f32).max(1.0);
        self.board
            .add_object(kz_core::BoardObject::Image(kz_core::board::ImageObj {
                sha256: sha,
                pos: kz_core::board::Pt {
                    x: c.x - 120.0,
                    y: c.y - 120.0,
                },
                size: kz_core::board::Size {
                    w: w_board,
                    h: h_board,
                },
                rotation: 0.0,
                color: Some("#FFFFFF".to_owned()),
            }));
    }

    /// T60 白板导出 PNG（产品 72 / 旧版 exportPng 口径）：空板 toast 不导出；rfd
    /// 保存对话框（文件名 = `{标题}-{日期}.png` 预填，deck_image::image_file_name
    /// 同款清洗）；渲染在 sw 帧后处理（`pending_export_path`，卡图 / 图片像素在
    /// sw TexTable——UI pass 内拿不到）。
    fn export_board_png(&mut self, ctx: &egui::Context) {
        if self.board.data.objects.is_empty() {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "白板为空，无法导出");
            return;
        }
        let date = kz_store::now_iso();
        let date = &date[..10.min(date.len())];
        let title = self.board.title.trim();
        let title = if title.is_empty() { "白板" } else { title };
        let file = kz_media::deck_image::image_file_name(title, date);
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG 图片", &["png"])
            .set_file_name(&file)
            .save_file()
        else {
            return; // 用户取消
        };
        self.board.pending_export_path = Some(path);
    }

    /// 只驱逐轮播图，卡牌库瓦片和国家图标保留（#65）。
    fn evict_home_icons_once(&mut self) {
        if self.route.current == pages::Page::Home {
            self.home_evicted = false;
        } else if !self.home_evicted {
            self.media.evict_icons_prefixed("home:");
            self.media.evict_icons_prefixed("homeg:");
            self.home_evicted = true;
        }
    }

    /// 首帧：显示窗口 + 消费启动提示（坏库自愈 / 读卡组失败）。
    fn first_frame(&mut self, ui: &egui::Ui) {
        if self.first_frame {
            self.first_frame = false;
            // 主界面首帧显示窗口。
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(true));
            // T26 损坏自愈提示（决策 #22「换用安全副本并提示」）：sw 宿主启动时赋值，
            // 此处消费一次转 toast。
            if let Some(msg) = self.startup_recovery.take() {
                self.toast.show(ui.ctx(), widgets::toast::Kind::Warn, msg);
            }
            // 启动读卡组失败（与上一条同渠道；空列表 + 错误出声，别装成「没有卡组」）。
            if let Some(msg) = self.startup_decks_error.take() {
                self.toast.show(ui.ctx(), widgets::toast::Kind::Error, msg);
            }
            // 决策 #55④ 初始窗高钳制已迁 sw.rs `clamp_initial_height`（建窗后显示前，
            // 外框 ≤ 工作区口径）：首帧 InnerSize 旧口径「屏逻辑高 − 40」没算标题栏/边框
            // 装饰，1.25 缩放下底边被任务栏盖 ≈36 逻辑像素（862 实测 > 824 目标，补记六十五）。
        }
    }

    /// 顶栏：计数 + 配色 + 导航/搜索输出接线；返回 (命中数, 计数标签) 供取证钩子复用。
    fn top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> (usize, &'static str) {
        // 顶栏（计数 = 卡牌库当前命中，跟随模式 T18；X4；其他页在各自实现时换口径）。
        // T91：顶栏先画——搜索下拉展开时它吃掉本帧 Esc，全局快捷键整帧跳过（焦点纪律）。
        let (count, count_label) = if self.route.current == pages::Page::DeckEdit {
            (self.deck_edit.total_hint(), "张")
        } else {
            (
                self.cards.hit_count(&self.data, &self.diy),
                self.cards.mode_label(),
            )
        };
        let hint = self
            .hotkeys
            .iter()
            .find(|h| h.action == widgets::hotkeys::Action::FocusSearch)
            .map(|h| h.display())
            .unwrap_or_default();
        // 配色随屏区反相（决策 #56②）：首页第一屏白（scroll=0 → NORMAL），滚入
        // 黑屏区渐变到纯黑（#61 = 不透明）；第二→第三屏再渐变到墙观感色（#61 衔接
        // 动效——墙顶升到顶栏底缘同刻完成，分界消失）；功能页恒方案 A。
        let bar_colors = if self.route.current == pages::Page::Home {
            // 整窗高（此刻顶栏 Panel 尚未消费空间）− 顶栏 = 首页视口高。
            let view_h = (ui.max_rect().height() - widgets::top_bar::BAR_H_EXPANDED).max(1.0);
            let inv = widgets::top_bar::BarColors::lerp(
                &widgets::top_bar::BarColors::NORMAL,
                &widgets::top_bar::BarColors::INVERTED,
                pages::home::topbar_t(self.home.scroll, view_h),
            );
            widgets::top_bar::BarColors::lerp(
                &inv,
                &widgets::top_bar::BarColors::WALL,
                pages::home::topbar_wall_t(self.home.scroll, view_h),
            )
        } else {
            widgets::top_bar::BarColors::NORMAL
        };
        // 四统计（T84）：官方卡 / DIY 索引缓存 / 卡组缓存逐帧取现值（随数据变化），
        // 白板数走库轻量 COUNT（boards 表行数量级小，免缓存失效钩子链）。
        let stats = widgets::top_bar::TopBarStats {
            cards: self.data.cards.len(),
            diy: self.diy.len(),
            decks: self.decks.len(),
            boards: self
                .store
                .as_ref()
                .and_then(|s| s.board_count().ok())
                .unwrap_or(0),
            shown: self.topbar_stats_shown,
        };
        let out = self.top_bar.show(
            ui,
            &self.route,
            count,
            count_label,
            &self.data,
            &self.decks,
            &mut self.media,
            &hint,
            &bar_colors,
            &stats,
        );
        // 收起/展开切换即时落键（T84 / TOPBAR_COLLAPSED，旧版「切换即 save」口径）。
        if let Some(collapsed) = self.top_bar.collapsed_toggled.take() {
            if let Some(store) = self.store.as_mut() {
                let json = if collapsed { "true" } else { "false" };
                if let Err(e) = store.setting_set(kz_core::settings::keys::TOPBAR_COLLAPSED, json) {
                    self.toast.show(
                        ctx,
                        widgets::toast::Kind::Error,
                        format!("设置「顶栏收起状态」保存失败：{e}"),
                    );
                }
            }
        }
        if let Some(page) = out.page {
            self.route.switch_to(page, ctx.time());
        }
        if let Some((card_id, query)) = out.card_pick {
            self.route.switch_to(pages::Page::Cards, ctx.time());
            self.cards.jump_to(&query, &card_id);
        }
        // 卡组搜索点选（product-spec 98，T27）：跳卡组库 + 定位描边；T47 步骤 4 =
        // 落地自动展开它的操作面板（open_panel 一并置 M-12 起点）。
        if let Some(id) = out.deck_pick {
            self.route.switch_to(pages::Page::Decks, ctx.time());
            self.decks_page.located = Some(id.clone());
            self.decks_page.open_panel(&id, ctx.time());
        }
        (count, count_label)
    }

    /// 取证钩子（debug + dev-shot 双门）：F8 注入查询 / F11 单拍 / Shift+F11 连拍 / KARZS_DEV_SHOT 自动拍。
    // 默认构建（无 dev-shot feature）里 count / count_label 只被取证块用，编译后无消费者。
    #[cfg_attr(not(feature = "dev-shot"), allow(unused_variables))]
    fn dev_shot_hooks(&mut self, ui: &egui::Ui, count: usize, count_label: &str) {
        let ctx = ui.ctx().clone();
        // 快捷键（查表分发，T92 换键位表不改这里）；搜索下拉展开时整帧抑制（任务卡 T91 步骤 4）。
        #[cfg(debug_assertions)]
        if ctx.input(|i| i.key_pressed(egui::Key::F8)) {
            // debug 钩子：注入测试查询展开下拉，专验「点行→跳转」链路（自动化输入被 IME 拦）。
            self.top_bar.debug_prime_search("T-34");
        }
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        if ctx.input(|i| i.key_pressed(egui::Key::F11) && !i.modifiers.shift) {
            // T94 取证快照（决策 #50 通道 B）：进程内截屏 + meta.json 落
            // 用户数据_user/dev/shots/，替代外部 PowerShell 取证链（坑 #21/#24/IME/坐标手测）。
            // 句柄由后端建窗时写入 window_hwnd（S1 解耦——glow/sw 双后端同钩）。
            match self.window_hwnd {
                Some(hwnd) => {
                    let route_dbg = format!("{:?}", self.route.current);
                    let meta = dev_shot::ShotMeta {
                        route: &route_dbg,
                        mode: count_label,
                        hit_count: count,
                    };
                    let out_dir = user_root().join("dev/shots");
                    match dev_shot::capture(hwnd, out_dir, &meta) {
                        Ok(msg) => self.toast.show(&ctx, widgets::toast::Kind::Success, msg),
                        Err(e) => self.toast.show(
                            &ctx,
                            widgets::toast::Kind::Error,
                            format!("F11 快照失败：{e:#}"),
                        ),
                    }
                }
                None => self.toast.show(
                    &ctx,
                    widgets::toast::Kind::Error,
                    "F11 快照失败：后端未提供窗口句柄".to_owned(),
                ),
            }
        }
        #[cfg(all(debug_assertions, feature = "dev-shot"))]
        {
            // 连拍（决策 #72）：按住 Shift+F11 期间每帧一张，松开后统一编码落盘。
            // 脚本通道（KARZS_DEV_SHOT=burst:<场景>）起拍后由脚本收拍，这里不因没按键而收。
            let burst_held = ctx.input(|i| i.key_down(egui::Key::F11) && i.modifiers.shift);
            if burst_held {
                self.dev_burst.get_or_insert_with(dev_shot::Burst::default);
            }
            let mut burst_full = false;
            if let Some(burst) = self.dev_burst.as_mut() {
                // 保活重绘：静止时不重绘，就看不到松键那一帧、也就不会收拍。
                ctx.request_repaint();
                let hwnd = self.window_hwnd;
                // 收不住 = 拷屏失败或到了内存上限，本次就收拍。
                // 没有句柄 = 无头环境：拍不了也不收（否则按键开关逻辑没法在测试里验）。
                burst_full = hwnd.is_some_and(|h| !matches!(burst.push(ctx.time(), h), Ok(true)));
            }
            let burst_scripted = self
                .dev_shot_pending
                .as_deref()
                .is_some_and(|t| t.starts_with("burst:"));
            if (burst_full || !(burst_held || burst_scripted)) && self.dev_burst.is_some() {
                self.flush_dev_burst(&ctx, count_label, count);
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
                        } else if let Some(name) = tag.strip_prefix("route:") {
                            // T22-① 资产取证：切页再拍（KARZS_DEV_SHOT=route:<Page::key>），
                            // 40→70 帧间隔 500ms 足够 M-01 淡入完成。窗口归位左上同 bottom:
                            // 先例——连续拍摄窗口位置层叠漂移，会把后面的窗口残影拍进来
                            //（decks 首拍实証），归位后六张位置一致、按 meta.json 客户区裁剪。
                            if let Some(p) = pages::Page::from_key(name) {
                                self.route.switch_to(p, ctx.time());
                            }
                            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                                egui::pos2(0.0, 0.0),
                            ));
                            self.dev_shot_pending = Some(name.to_owned());
                        } else if let Some(y) = tag.strip_prefix("home:") {
                            // T22-②：首页带滚动拍（KARZS_DEV_SHOT=home:<y>；762 = 第二屏）。
                            self.route.switch_to(pages::Page::Home, ctx.time());
                            self.home.scroll = y.parse::<f32>().unwrap_or(0.0);
                            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                                egui::pos2(0.0, 0.0),
                            ));
                            self.dev_shot_pending = Some(y.to_owned());
                        }
                    }
                }
                // 连拍脚本（决策 #72；KARZS_DEV_SHOT=burst:<场景>）——无人值守出连续帧：
                // 动作由程序触发，第 34 帧起拍、第 70 帧收拍即退（起拍再早，前几帧拍到的是
                // 卡组封面还在加载）。场景：
                // deck-new = 开新建浮层（M-06）/ deck-unlock = 浮层开着选主国，盟国格解锁（M-10）
                // / deck-star = 切一次星标，重排淡入（M-11）。
                if let Some(scenario) = self
                    .dev_shot_pending
                    .as_deref()
                    .and_then(|t| t.strip_prefix("burst:"))
                {
                    let f = self.dev_shot_frame;
                    if f == 10 {
                        // 窗口归位左上（同 route: 先例）+ 进卡组库，等切页淡入走完再起拍。
                        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                            0.0, 0.0,
                        )));
                        self.route.switch_to(pages::Page::Decks, ctx.time());
                    }
                    if f == 34 {
                        self.dev_burst = Some(dev_shot::Burst::default());
                        if scenario == "deck-unlock" {
                            self.decks_page.requested_new = true;
                        }
                    }
                    let act = if scenario == "deck-unlock" { 48 } else { 38 };
                    if f == act {
                        match scenario {
                            "deck-new" => self.decks_page.requested_new = true,
                            "deck-unlock" => {
                                self.deck_new.main = Some(kz_core::Nation::SovietUnion)
                            }
                            "deck-star" => {
                                self.decks_page.highlight_request =
                                    self.decks.first().map(|d| (d.id.clone(), !d.highlighted))
                            }
                            _ => {}
                        }
                    }
                }
                if self.dev_shot_frame >= 70 {
                    let tag = self.dev_shot_pending.take().unwrap_or_default();
                    if tag.starts_with("burst:") {
                        println!(
                            "[dev-shot] {}",
                            self.flush_dev_burst(&ctx, count_label, count)
                        );
                    } else {
                        match self.window_hwnd {
                            Some(hwnd) => {
                                let route_dbg = format!("{:?}", self.route.current);
                                let meta = dev_shot::ShotMeta {
                                    route: &route_dbg,
                                    mode: count_label,
                                    hit_count: count,
                                };
                                let out_dir = user_root().join("dev/shots");
                                match dev_shot::capture(hwnd, out_dir, &meta) {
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
                            }
                            None => println!("[dev-shot] {tag} 失败：后端未提供窗口句柄"),
                        }
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    /// 全局快捷键（查表分发；搜索下拉展开时整帧跳过——T91 焦点纪律；T92 录制中
    /// 整帧让路——按下的键归设置页录制器，不触发动作本身）。
    fn hotkeys(&mut self, ctx: &egui::Context) {
        if self.settings_page.recording_active() {
            return;
        }
        if !self.top_bar.search_open {
            match widgets::hotkeys::poll(ctx, &self.hotkeys) {
                // T77b：DIY 页 Ctrl+S = 保存（旧版 onKey L1079-1082 口径）——
                // 全局 FocusSearch（同为 Ctrl+S）在本页让位给保存链。
                Some(widgets::hotkeys::Action::FocusSearch)
                    if self.route.current == pages::Page::Diy =>
                {
                    self.diy_editor
                        .request_save_public(ctx, self.store.as_mut());
                }
                Some(widgets::hotkeys::Action::FocusSearch) => self.top_bar.focus_search = true,
                Some(widgets::hotkeys::Action::OpenSettings) => {
                    self.route.switch_to(pages::Page::Settings, ctx.time());
                }
                Some(widgets::hotkeys::Action::NewDeck) => {
                    self.open_deck_new(ctx);
                }
                Some(widgets::hotkeys::Action::SendToBoard) => {
                    // T62（产品 4(B)）：B / Ctrl+B = 把当前卡送入白板。「当前卡」=
                    // 卡牌库当前详情/选中的卡——只在卡牌库页生效（其他页无「当前卡」）。
                    // 单键 B 的输入框焦点守卫在 poll 内（egui_wants_keyboard_input 时
                    // 单键不触发）；搜索下拉展开时整帧跳过（T91 焦点纪律）。
                    if self.route.current == pages::Page::Cards {
                        match self.cards.selected_id().map(str::to_owned) {
                            Some(id) => self.open_board_send(ctx, &id),
                            None => self.toast.show(
                                ctx,
                                widgets::toast::Kind::Warn,
                                "送入白板：先选中一张卡",
                            ),
                        }
                    } else {
                        self.toast.show(
                            ctx,
                            widgets::toast::Kind::Warn,
                            "送入白板：先在卡牌库选中一张卡",
                        );
                    }
                }
                Some(widgets::hotkeys::Action::NewNote)
                    if self.route.current == pages::Page::Board =>
                {
                    // T56：W 置位便签请求标志（坑 #61 置位点；T57 便签弹窗消费并清除）。
                    self.board.want_new_note = true;
                }
                Some(widgets::hotkeys::Action::NewNote) => {
                    self.toast
                        .show(ctx, widgets::toast::Kind::Warn, "新建便签——后续里程碑接入");
                }
                Some(widgets::hotkeys::Action::DeleteDeck)
                    if self.route.current == pages::Page::Decks =>
                {
                    // T29：删除选中的卡组；confirm_delete_deck 设置（默认 true）决定是否二次确认。
                    let confirm_first = self
                        .store
                        .as_ref()
                        .and_then(|s| {
                            s.setting_get_typed::<bool>(
                                kz_core::settings::keys::CONFIRM_DELETE_DECK,
                            )
                            .ok()
                        })
                        .unwrap_or(true);
                    let selected = self.decks_page.selected.clone().and_then(|id| {
                        self.decks
                            .iter()
                            .find(|d| d.id == id)
                            .map(|d| d.name.clone())
                    });
                    if let Some(name) = selected {
                        if confirm_first {
                            self.pending_confirm = PendingConfirm::DeleteDeck;
                            self.confirm.ask(ctx.time(), format!("删除「{name}」？"));
                        } else {
                            self.delete_selected_deck(ctx);
                        }
                    }
                }
                // Esc 关最上面那一层：确认浮层 > 新建卡组浮层 > 加入卡组浮层 >
                // 送入白板浮层 > 回收站 / 封面 / 导出 / 导入报告 / DIY 导入报告 >
                // 卡牌库放大浮层（M-06：点遮罩、点 ×、按 Esc 走同一套；A6 F5 拍板
                // 「一并收」——后三者在拍板前不在链上）。DIY 报告壳只在 DIY 页逐帧
                // 重绘（show 里才有 finish），臂加页守卫防止离页时吞掉 Esc。
                Some(widgets::hotkeys::Action::CloseOverlay) if self.confirm.active() => {
                    self.confirm.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.deck_join.active() => {
                    self.deck_join.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.board_join.active() => {
                    self.board_join.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.deck_new.active() => {
                    self.deck_new.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.deck_trash.active() => {
                    self.deck_trash.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.deck_cover.active() => {
                    self.deck_cover.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.pack_export.active() => {
                    self.pack_export.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay) if self.pack_report.active() => {
                    self.pack_report.close(ctx.time());
                }
                Some(widgets::hotkeys::Action::CloseOverlay)
                    if self.route.current == pages::Page::Diy
                        && self.diy_editor.zip_report.active() =>
                {
                    self.diy_editor.zip_report.close(ctx.time());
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
    }

    /// 页面分发：按 route 画当前页并接走页内请求（M-01 淡入由 Route 管）。
    fn dispatch_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // 页面分发（M-01：新页内容整体淡入，旧页直接消失；手动插值见 Route::fade_alpha）。
        let fade = self.route.fade_alpha(ctx);
        ui.set_opacity(fade);
        if self.route.current.implemented() {
            if self.route.current == pages::Page::Cards {
                self.cards
                    .show(ui, &self.data, &self.diy, &self.icon_dir, &mut self.media);
                // 「导出列表」（T47 / 产品 28）：取走请求 → rfd 落 TSV 文件。
                if std::mem::take(&mut self.cards.export_list_request) {
                    self.export_cards_list(ctx);
                }
                // 页内跳转请求（T18 DIY 空态「去 DIY 编辑器」等）：取走并切页。
                if let Some(p) = self.cards.requested_page.take() {
                    self.route.switch_to(p, ctx.time());
                }
                // 「加入卡组」（T31）：取走请求 → 开浮层（卡组数据在 App）。
                if std::mem::take(&mut self.cards.requested_join) {
                    if let Some(id) = self.cards.selected_id().map(str::to_owned) {
                        self.deck_join.open_with(ctx.time(), &id);
                    }
                }
                // 「送入白板」（T62 / 产品 66）：取走请求 → 开浮层（板列表与落库在 App/store）。
                if std::mem::take(&mut self.cards.requested_send_board) {
                    if let Some(id) = self.cards.selected_id().map(str::to_owned) {
                        self.open_board_send(ctx, &id);
                    }
                }
                // 页内提示（T20 复制导入码成功 / 「后续里程碑接入」）：取走并 toast。
                if let Some((kind, msg)) = self.cards.notice.take() {
                    self.toast.show(ctx, kind, msg);
                }
                // 动态列机制先行（决策 #56，数据随 M3+ 齐全）：卡牌库「上一次查看的卡」
                // → state.recents（内存随时更新，落盘在 on_exit）。
                if let Some(id) = self.cards.selected_id() {
                    if let Some(&idx) = self.data.by_id.get(id) {
                        let name = self.data.cards[idx].name.clone();
                        let entry =
                            self.state
                                .recents
                                .entry("cards".to_owned())
                                .or_insert_with(|| state::RecentEntry {
                                    object: None,
                                    kind: "卡".to_owned(),
                                });
                        if entry.object.as_deref() != Some(name.as_str()) {
                            entry.object = Some(name);
                        }
                    }
                }
            } else if self.route.current == pages::Page::Decks {
                let last_edited = self
                    .state
                    .last_edited_deck
                    .as_deref()
                    .and_then(|id| self.decks.iter().find(|d| d.id == id));
                self.decks_page.show(
                    ui,
                    &self.decks,
                    &self.data,
                    &self.diy,
                    &self.icon_dir,
                    &mut self.media,
                    last_edited,
                );
                // 动态列（T33）：卡组库「上一次打开的卡组」→ state.recents（同卡牌库那条的写法）。
                let opened = self.decks_page.selected.as_deref().and_then(|id| {
                    self.decks
                        .iter()
                        .find(|d| d.id == id)
                        .map(|d| d.name.clone())
                });
                if let Some(name) = opened {
                    let entry = self
                        .state
                        .recents
                        .entry("decks".to_owned())
                        .or_insert_with(|| state::RecentEntry {
                            object: None,
                            kind: "卡组".to_owned(),
                        });
                    if entry.object.as_deref() != Some(name.as_str()) {
                        entry.object = Some(name);
                    }
                }
                // 星标切换（T29）：写库 + 高亮优先重排 + M-11 重排淡入。
                if let Some((id, on)) = self.decks_page.highlight_request.take() {
                    match self.store.as_mut() {
                        Some(store) => {
                            // 写失败必须出声：否则淡入照播、星标却没变（T29 实测时补的漏）。
                            let r = store.deck_get(&id).and_then(|d| {
                                let mut d = d.ok_or_else(|| {
                                    kz_store::Error::NotFound(format!("卡组 {id}"))
                                })?;
                                d.highlighted = on;
                                store.deck_update(&d, &kz_store::now_iso())
                            });
                            if let Err(e) = r {
                                self.toast.show(
                                    ctx,
                                    widgets::toast::Kind::Error,
                                    format!("高亮失败：{e}"),
                                );
                            }
                        }
                        None => self.toast.show(
                            ctx,
                            widgets::toast::Kind::Warn,
                            "用户库未打开，无法高亮",
                        ),
                    }
                    self.refresh_decks(ctx);
                    self.reorder_fade_from(ctx);
                }
                // T47 操作面板动作（app 一处判定出口；出图接线随下一批）。
                if let Some((id, action)) = self.decks_page.panel_request.take() {
                    self.handle_panel_action(ctx, &id, action);
                }
                // T47 粘贴导入（草图 G2）：剪贴板直读多码批量建组，无浮层。
                if std::mem::take(&mut self.decks_page.paste_import_request) {
                    self.paste_import_from_clipboard(ctx);
                }
                // 回收站浮层（T50）：拉条目打开（产品 40）。
                if std::mem::take(&mut self.decks_page.trash_request) {
                    let entries = self
                        .store
                        .as_ref()
                        .map(|s| s.trash_list())
                        .transpose()
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    self.deck_trash.open(ctx.time(), entries);
                }
                // zip 导出（T51 / #101⑤ / T82 产品 91）：按 EXPORT_DEFAULT 分流——
                // image/both 跳过勾选浮层直接打含图包；code（默认）保持现行（开浮层）。
                if std::mem::take(&mut self.decks_page.export_zip_request) {
                    self.export_deck_zip_with_default(ctx);
                }
                // zip 导入（T51）：rfd 选文件 → 备份 + 整包事务导入。
                if std::mem::take(&mut self.decks_page.import_zip_request) {
                    self.import_zip(ctx);
                }
                if self.decks_page.requested_new {
                    self.decks_page.requested_new = false;
                    self.open_deck_new(ctx);
                }
                // 双击卡组卡进编辑器（T35 / 决策 #80）。
                if let Some(id) = self.decks_page.requested_edit.take() {
                    self.open_deck_edit(ctx, &id);
                }
            } else if self.route.current == pages::Page::DeckEdit {
                // T35：编辑器三栏（左 = 卡牌库筛选栏 + 名称/国家表头，中 = 候选，右 = 清单）。
                self.deck_edit.show(
                    ui,
                    &self.decks,
                    &self.data,
                    &self.diy,
                    &self.icon_dir,
                    &mut self.media,
                );
                // T38：保存并退出 = 立即落库（含未提交名称）；成功才回卡组库。
                if self.deck_edit.requested_save_exit {
                    self.deck_edit.requested_save_exit = false;
                    let draft = self.deck_edit.draft_for_exit();
                    let saved = draft
                        .as_ref()
                        .is_none_or(|d| self.persist_editor_deck(ctx, d));
                    if saved {
                        if draft.is_some() {
                            self.deck_edit.mark_saved();
                        }
                        let msg = draft.as_ref().map_or_else(
                            || "已保存".to_owned(),
                            |d| format!("已保存 · {}", d.name),
                        );
                        self.route.switch_to(pages::Page::Decks, ctx.time());
                        self.toast.show(ctx, widgets::toast::Kind::Success, msg);
                    }
                }
                // T36/T38：800ms 防抖到点才落库；失败保留 dirty（离页 / 关窗再 flush）。
                if let Some(deck) = self.deck_edit.take_save_request(ctx.time()) {
                    self.persist_editor_deck(ctx, &deck);
                }
                if self.deck_edit.request_diy_confirm {
                    self.deck_edit.request_diy_confirm = false;
                    self.pending_confirm = PendingConfirm::ConvertDiy;
                    self.confirm.ask_diy(ctx.time());
                }
                if self.deck_edit.requested_back {
                    self.deck_edit.requested_back = false;
                    self.route.switch_to(pages::Page::Decks, ctx.time());
                    self.toast
                        .show(ctx, widgets::toast::Kind::Warn, "卡组不存在，已回卡组库");
                }
                if let Some(p) = self.deck_edit.requested_page.take() {
                    self.route.switch_to(p, ctx.time());
                }
            } else if self.route.current == pages::Page::Board {
                // T55：进页第一步 = 空库兜底一块默认板（T54 ensure_default_board 接线，
                // 懒加载一次）；随后整页自管（画布 / 交互 / 撤销都在 BoardPage 内）。
                if let Some(store) = self.store.as_mut() {
                    self.board.ensure_board(store);
                }
                // T56：库句柄进页——标签行新建 / 切换 / 重命名 / 删除直接落库；
                // T57：纹理池 + 官方数据进页——卡牌对象卡图与选卡浮层渲染。
                self.board
                    .show(ui, self.store.as_mut(), &mut self.media, &self.data);
                // T57：双击卡牌 = 「查看」跳卡牌库并选中（home 今日一卡同通道）。
                if let Some(id) = self.board.requested_card_view.take() {
                    self.route.switch_to(pages::Page::Cards, ctx.time());
                    self.cards.jump_to("", &id);
                }
                // T57：页内提示（链接流程三条 toast，旧版同文案）。
                if let Some((kind, msg)) = self.board.notice.take() {
                    self.toast.show(ctx, kind, msg);
                }
                // T62 首页接入：进过白板页 = 「上次白板」（state.last_board，继续上次
                // 跳回用）+ 动态列白板名（recents["board"]，标题跟随工作副本改名）。
                if let Some(id) = self.board.loaded_id.clone() {
                    if self.state.last_board.as_deref() != Some(id.as_str()) {
                        self.state.last_board = Some(id);
                    }
                    let title = self.board.title.clone();
                    if !title.is_empty() {
                        let entry =
                            self.state
                                .recents
                                .entry("board".to_owned())
                                .or_insert_with(|| state::RecentEntry {
                                    object: None,
                                    kind: "白板".to_owned(),
                                });
                        if entry.object.as_deref() != Some(title.as_str()) {
                            entry.object = Some(title);
                        }
                    }
                }
                // T60 自动保存：800ms 防抖到点才落库（编辑器 T36 同式）；失败保留
                // dirty 并重排防抖（离页 / 关窗再 flush 兜底）。
                if self.board.take_save_request(ctx.time()) && !self.persist_board(ctx) {
                    self.board.retry_save_later(ctx.time());
                }
                // T59 图片导入两入口汇合：工具钮 rfd 选文件（旧版 importPicker）+
                // 系统拖入（RawInput::dropped_files）→ 同一导入管线。
                if std::mem::take(&mut self.board.requested_image_pick) {
                    self.import_board_images_from_dialog(ctx);
                }
                let dropped = std::mem::take(&mut self.board.dropped_images);
                if !dropped.is_empty() {
                    self.import_board_images(ctx, dropped);
                }
                // T60 导出 PNG：空板检查 + rfd 保存对话框（旧版 exportPng 口径）；
                // 渲染在 sw 帧后处理（卡图像素在 sw TexTable，UI pass 内拿不到）。
                if std::mem::take(&mut self.board.requested_export) {
                    self.export_board_png(ctx);
                }
            } else if self.route.current == pages::Page::Analysis {
                // T67 三栏骨架 + T68 参数面板：页自管左栏选中、中栏折叠与参数
                // 内存态；空态「从卡组库导入」/「选择其他卡组」上报跳卡组库。
                // T71：用户库进页——参数面按卡组落库 / 恢复（产品 81）。
                self.analysis.show(
                    ui,
                    &self.decks,
                    &self.data,
                    &self.diy,
                    &mut self.media,
                    self.store.as_mut(),
                );
                if let Some(p) = self.analysis.requested_page.take() {
                    self.route.switch_to(p, ctx.time());
                }
            } else if self.route.current == pages::Page::Diy {
                // T77 三栏编辑器（批次 a）：页自管状态 / 后台渲染链；用户库进页
                // （发号 / 保存），国家图标走 media。
                self.diy_editor
                    .show(ui, self.store.as_mut(), &mut self.media, &self.icon_dir);
                // 动态列（T81）：DIY「上一次编辑的卡」→ state.recents——只在
                // persisted（载入的卡 / 已保存的卡）时记，默认「新制卡」不算；
                // 同 cards/decks/board 的每帧回写式（落盘在 on_exit）。
                if self.diy_editor.persisted {
                    let card = &self.diy_editor.st.card;
                    let entry = self
                        .state
                        .recents
                        .entry("diy".to_owned())
                        .or_insert_with(|| state::RecentEntry {
                            object: None,
                            kind: "DIY 卡".to_owned(),
                        });
                    if entry.object.as_deref() != Some(card.name.as_str()) {
                        entry.object = Some(card.name.clone());
                    }
                }
                // 页内提示（复制码 / 保存结果 / 发号失败）：取走并 toast。
                if let Some((kind, msg)) = self.diy_editor.notice.take() {
                    self.toast.show(ctx, kind, msg);
                }
                // 「选择插画」：rfd 选文件 → 页内校验解码入栈（T40 流程复用）。
                if std::mem::take(&mut self.diy_editor.requested_art_pick) {
                    self.import_diy_art(ctx);
                }
                // T78 预设输入图上传：rfd 选文件 → 页内回填对应槽位。
                if let Some(slot) = self.diy_editor.requested_preset_pick.take() {
                    self.import_diy_preset_img(ctx, slot);
                }
                // T79 导出 PNG：rfd 保存 → 等最新帧 → 1000×1404 落盘。
                if std::mem::take(&mut self.diy_editor.requested_png_export) {
                    self.export_diy_png(ctx);
                }
                // T79 打包 DIY zip（右栏钮 / 左栏导出钮同函数）。
                if std::mem::take(&mut self.diy_editor.requested_zip_export) {
                    self.export_diy_zip(ctx);
                }
                // T79 导入 DIY 压缩包：rfd 选文件 → 后台线程整包导入。
                if std::mem::take(&mut self.diy_editor.requested_zip_import) {
                    self.import_diy_zip_from_dialog(ctx);
                }
            } else if self.route.current == pages::Page::Settings {
                // T82 设置页（产品 §3.10）：进页 reload 一次 → 渲染 → 落库与请求分派。
                self.settings_page
                    .ensure_loaded(self.store.as_ref(), self.route.switched_at());
                self.settings_page.show(ui);
                self.settings_after_show(ctx);
            } else if self.route.current == pages::Page::Home {
                // T22-②③：一二三屏+页底（hero M-19 + 轮播 + 今日一卡 + 页底三列）。
                let shots_dir = self.shots_dir.clone();
                let deps = pages::home::HomeDeps {
                    media: &mut self.media,
                    shots_dir: &shots_dir,
                    data: &self.data,
                    today_card: self.today_card.as_deref(),
                    official_version: &self.official_version,
                    deck_count: self.decks.len(),
                    diy_count: self.diy.len(),
                    recents: &self.state.recents,
                    wall_cards: &self.wall_cards,
                };
                self.home.show(ui, deps);
                // 点中图/功能列 → 跳页（同 cards.rs requested_page 通道）。
                if let Some(p) = self.home.requested_page.take() {
                    self.settings_page.focus_shortcuts =
                        std::mem::take(&mut self.home.requested_shortcuts);
                    self.route.switch_to(p, ctx.time());
                    // 动态列点进卡组库 = 定位到上一次的卡组（T33）。
                    let from_recent = std::mem::take(&mut self.home.requested_from_recent);
                    if from_recent && p == pages::Page::Decks {
                        let found = self
                            .state
                            .recents
                            .get("decks")
                            .and_then(|e| e.object.as_deref())
                            .and_then(|n| self.decks.iter().find(|d| d.name == n))
                            .map(|d| d.id.clone());
                        if found.is_some() {
                            self.decks_page.located = found;
                        }
                    }
                    // 动态列点进白板 = 继续上次的白板（T62）：跳回白板页并切到那块板
                    // （板已删 = request_load 兜底回默认板）。
                    if from_recent && p == pages::Page::Board {
                        if let Some(id) = self.state.last_board.clone() {
                            self.board.request_load(id);
                        }
                    }
                }
                // 今日一卡「送入白板」（T62 / 产品 9 的 M7 接入部分）：取走请求 → 开浮层。
                if std::mem::take(&mut self.home.requested_card_send) {
                    if let Some(id) = self.today_card.clone() {
                        self.open_board_send(ctx, &id);
                    }
                }
                // 功能列「新建卡组」（T28 三入口之三）→ 打开新建浮层。
                if std::mem::take(&mut self.home.requested_new_deck) {
                    self.open_deck_new(ctx);
                }
                // 点今日一卡 = 「查看」（product-spec 9）：跳卡牌库并选中（加入卡组/
                // 送入白板随 M3/M7 接入）。
                if let Some(id) = self.home.requested_card.take() {
                    self.route.switch_to(pages::Page::Cards, ctx.time());
                    self.cards.jump_to("", &id);
                }
                // 更多列外链：用户点击才开系统浏览器（决策 #56；#21 = 不监听端口，
                // 与显式外开不冲突）。start 首参数 = 窗口标题占位（URL 带参数时必须）。
                if let Some(url) = self.home.open_url.take() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", &url])
                        .spawn();
                }
            }
        } else {
            self.route.show_placeholder(ui);
        }
    }

    /// 顶层浮层：新建卡组 / 二次确认 / 加入卡组（画在页面内容之上，不随 M-01 淡入）。
    fn show_overlays(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // 设置卡组封面浮层（T48）：确认 → 写 cover_card_id（#102 直接覆盖）。
        if self.deck_cover.active() {
            if let Some((deck_id, card_id)) =
                self.deck_cover
                    .show(ui, &mut self.media, &self.data, &self.diy)
            {
                self.deck_cover.close(ctx.time());
                self.set_deck_cover(ctx, &deck_id, &card_id);
            }
        }

        // 回收站浮层（T50 / #101④）：Purge* 动作先二次确认（confirm 盖在本浮层上）。
        if self.deck_trash.active() {
            if let Some(act) = self.deck_trash.show(ui) {
                match act {
                    pages::deck_trash::TrashAction::Restore(id) => {
                        self.trash_restore_one(ctx, &id);
                    }
                    pages::deck_trash::TrashAction::RestoreAll => {
                        self.trash_restore_everything(ctx);
                    }
                    pages::deck_trash::TrashAction::Purge(id) => {
                        self.pending_confirm = PendingConfirm::PurgeTrash(id.clone());
                        let name = self
                            .store
                            .as_ref()
                            .and_then(|s| {
                                s.trash_list().ok().and_then(|l| {
                                    l.into_iter().find(|e| e.id == id).map(|e| e.name)
                                })
                            })
                            .unwrap_or_default();
                        self.confirm
                            .ask(ctx.time(), format!("彻底删除「{name}」？不可找回。"));
                    }
                    pages::deck_trash::TrashAction::PurgeAll => {
                        self.pending_confirm = PendingConfirm::TrashPurgeAll;
                        self.confirm
                            .ask(ctx.time(), "清空回收站？全部彻底删除，不可找回。");
                    }
                }
            }
        }

        // zip 导出勾选浮层（T51 / #101⑤ B 方案）：确认 → rfd 保存 → pack_export。
        if self.pack_export.active() {
            if let Some(include_images) =
                self.pack_export.show(ui, official_deck_count(&self.decks))
            {
                self.pack_export.close(ctx.time());
                self.export_zip(ctx, include_images);
            }
        }

        // zip 导入结果浮层（T51 / #101⑤）：设置键 import_result_popup 关时改 toast。
        if self.pack_report.active() {
            self.pack_report.show(ui);
        }

        // DIY zip 导入（T79）：后台线程回传轮询（在途画进度浮层 + 保帧唤醒）。
        self.poll_diy_import(ui, ctx);

        // 新建卡组浮层（T28）：画在页面内容之上（不随 M-01 淡入透明）；
        // 「创建并进入编辑器」→ 关浮层 + 写库（M4 前编辑器未实装，回卡组库提示）。
        if self.deck_new.active() {
            if let Some((m, a, mode, cm, ca)) =
                self.deck_new.show(ui, &mut self.media, &self.icon_dir)
            {
                self.deck_new.close(ctx.time());
                self.create_deck(ctx, m, a, mode, Some((cm, ca)));
            }
        }

        // 二次确认浮层（T29）：置顶；确认 → 执行待删 / 待转动作（T36 加 DIY 转换）。
        if self.confirm.active() && self.confirm.show(ui) {
            match self.pending_confirm.clone() {
                PendingConfirm::DeleteDeck => self.delete_selected_deck(ctx),
                PendingConfirm::ConvertDiy => {
                    // T98：转 DIY 时官方默认名形态换成 DIY 默认名（全库全局号；自定义名保留）。
                    let diy_name = self.editor_diy_default_name();
                    self.deck_edit.convert_to_diy(ctx.time(), diy_name);
                }
                PendingConfirm::PurgeTrash(id) => self.trash_purge_one(ctx, &id),
                PendingConfirm::TrashPurgeAll => self.trash_purge_everything(ctx),
                PendingConfirm::BackupNow => self.backup_now(ctx),
                PendingConfirm::RestoreBackup(name) => self.restore_backup(ctx, &name),
                // fix-B8：导入确认 → 执行段直接导入（路径在挂起时已探测过，不再二次探测）。
                PendingConfirm::ImportDeckZip(path) => self.import_deck_zip_at(ctx, path),
                PendingConfirm::ImportDiyZip(path) => self.run_diy_zip_import(ctx, path),
            }
        }

        // 加入卡组浮层（T31）：选定卡组 → 写库 + 关浮层。
        if self.deck_join.active() {
            if let Some(deck_id) = self.deck_join.show(ui, &self.decks, &self.data) {
                self.deck_join.close(ctx.time());
                if let Some(card_id) = self.deck_join.card_id().map(str::to_owned) {
                    self.add_card_to_deck(ctx, &deck_id, &card_id);
                }
            }
        }

        // 送入白板浮层（T62 / 产品 66）：选定目标 → 写库 + 关浮层；板列表 = 每帧
        // 浮层开着才读一次（board_list 轻查，deck_join 用 App.decks 缓存同位）。
        if self.board_join.active() {
            let boards = self
                .store
                .as_ref()
                .map(|s| s.board_list().unwrap_or_default())
                .unwrap_or_default();
            if let Some(target) = self.board_join.show(ui, &boards, &self.data) {
                self.board_join.close(ctx.time());
                if let Some(card_id) = self.board_join.card_id().map(str::to_owned) {
                    match target {
                        pages::board_join::SendTarget::New { title } => {
                            self.create_board_with_card(ctx, title, &card_id);
                        }
                        pages::board_join::SendTarget::Existing { board_id } => {
                            let title = boards
                                .iter()
                                .find(|b| b.id == board_id)
                                .map(|b| b.title.clone())
                                .unwrap_or_default();
                            self.send_card_to_board(
                                ctx,
                                &board_id,
                                &card_id,
                                format!("已放入 {title}"),
                            );
                        }
                    }
                }
            }
        }

        // 状态提示画在页面之上（M-03）。
    }

    /// M-11 重排淡入起点（T29）：星标切换后网格整片淡入。淡入途中再次切换 → 从当前
    /// 不透明度接着淡入（起点往回拨），不闪回全透明。时长 = 动效规范中档（M-11）。
    fn reorder_fade_from(&mut self, ctx: &egui::Context) {
        let now = ctx.time();
        let dur = f64::from(style::MOTION_MID.open_dur);
        let done = self
            .decks_page
            .reorder_at
            .map_or(1.0, |t0| ((now - t0) / dur).clamp(0.0, 1.0));
        self.decks_page.reorder_at = Some(now - done * dur);
    }

    /// 从库刷新卡组缓存：高亮在前（T29 排序口径），其余按更新时间新→旧。
    /// 卡组缓存重读（写侧变更后同步）。读失败 = 保留旧缓存 + toast 出声：
    /// 静默保留会让「刚建/刚改的卡组不出现」看起来像写丢了（T29 星标那条的同类坑）。
    fn refresh_decks(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_ref() else {
            return;
        };
        match store.deck_list() {
            Ok(mut list) => {
                kz_core::deck::sort_for_library(&mut list);
                self.decks = list;
            }
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("卡组读取失败：{e}"),
            ),
        }
    }

    /// 删除当前选中的卡组（软删；T29。星标请求与确认浮层共用出口）。
    fn delete_selected_deck(&mut self, ctx: &egui::Context) {
        let Some(id) = self.decks_page.selected.clone() else {
            return;
        };
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法删除");
            return;
        };
        match store.deck_delete(&id, &kz_store::now_iso()) {
            Ok(()) => {
                self.refresh_decks(ctx);
                self.decks_page.selected = None;
                // 动态列不留已删卡组（T33）：上一次的卡组名对不上任何现存卡组就清空。
                let gone = self
                    .state
                    .recents
                    .get("decks")
                    .and_then(|e| e.object.as_deref())
                    .is_some_and(|n| !self.decks.iter().any(|d| d.name == n));
                if gone {
                    if let Some(e) = self.state.recents.get_mut("decks") {
                        e.object = None;
                    }
                }
                // 定位描边同清（搜索跳转后立刻删，不留悬空 id）。
                if self.decks_page.located.as_deref() == Some(id.as_str()) {
                    self.decks_page.located = None;
                }
                self.toast
                    .show(ctx, widgets::toast::Kind::Success, "已删除卡组");
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("删除失败：{e}")),
        }
    }

    /// 加入卡组（T31）：浮层选定卡组 → `Store::deck_add_card`（规则引擎把关）→ 刷新缓存
    /// + toast「已加入 X」。T33 今日一卡的「加入卡组」也走这里。
    ///
    /// T80：DIY 卡分支 = `can_add_entry` 同一套规则（目标官方卡组按国别拦、DIY 卡组
    /// 放开国家）→ 工作副本加卡后 `deck_update`（DIY 码不走官方 store 出口）。
    fn add_card_to_deck(&mut self, ctx: &egui::Context, deck_id: &str, card_id: &str) {
        let Some(store) = self.store.as_mut() else {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Warn,
                "用户库未打开，无法加入卡组",
            );
            return;
        };
        let now = kz_store::now_iso();
        let diy = self.data.card(card_id).is_none().then(|| {
            self.diy
                .iter()
                .find(|d| d.code == card_id)
                .map(kz_core::CardEntry::Diy)
        });
        if let Some(entry) = diy.flatten() {
            let res = store.deck_get(deck_id).and_then(|d| {
                let mut deck =
                    d.ok_or_else(|| kz_store::Error::NotFound(format!("卡组 {deck_id}")))?;
                kz_core::deck::can_add_entry(
                    &entry,
                    &deck,
                    &self.data,
                    deck.card_count(entry.id()),
                )
                .map_err(kz_store::Error::Rule)?;
                deck.add_card(entry.id(), 1);
                store.deck_update(&deck, &now)?;
                Ok(deck.name)
            });
            match res {
                Ok(name) => {
                    self.refresh_decks(ctx);
                    self.toast
                        .show(ctx, widgets::toast::Kind::Success, format!("已加入 {name}"));
                }
                Err(e) => {
                    self.toast
                        .show(ctx, widgets::toast::Kind::Error, format!("加入失败：{e}"))
                }
            }
            return;
        }
        let Some(card) = self.data.card(card_id) else {
            return;
        };
        match store.deck_add_card(deck_id, card, &self.data, &now) {
            Ok(name) => {
                self.refresh_decks(ctx);
                self.toast
                    .show(ctx, widgets::toast::Kind::Success, format!("已加入 {name}"));
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("加入失败：{e}")),
        }
    }

    // ===== T62 送入白板（三入口汇合：卡牌库详情钮 / 首页今日一卡 / 快捷键 B）=====

    /// 打开送入白板浮层：「新建白板」行预填 store 下一默认名（旧版 evalTitle 同口径；
    /// 无库 = 固定「测评白板 1」占位，落库时另有守卫）。
    fn open_board_send(&mut self, ctx: &egui::Context, card_id: &str) {
        let default_title = self
            .store
            .as_ref()
            .and_then(|s| s.board_next_default_title().ok())
            .unwrap_or_else(|| "测评白板 1".to_owned());
        self.board_join
            .open_with(ctx.time(), card_id, default_title);
    }

    /// 送卡入已有白板（T62 / 产品 66「加入已有白板」）：唯一出口 = store
    /// `board_add_card`（T61：重复 = 409「已在这块白板里」整次不写库；默认
    /// 220×308 无描边）。落点 = 板内已有卡数错位（白板页 place_card 同 240/340
    /// 网格）。`success` = 成功 toast 文案（新建分支传「已放入新白板」）。
    fn send_card_to_board(
        &mut self,
        ctx: &egui::Context,
        board_id: &str,
        card_id: &str,
        success: String,
    ) {
        let Some(store) = self.store.as_mut() else {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Warn,
                "用户库未打开，无法送入白板",
            );
            return;
        };
        let now = kz_store::now_iso();
        let n = store
            .board_get(board_id)
            .ok()
            .flatten()
            .map_or(0usize, |b| {
                b.data
                    .objects
                    .iter()
                    .filter(|o| matches!(o, kz_core::BoardObject::Card(_)))
                    .count()
            });
        let pos = kz_core::board::Pt {
            x: (n % 3) as f32 * 240.0,
            y: (n / 3) as f32 * 340.0,
        };
        match store.board_add_card(board_id, card_id, pos, 0.0, &now) {
            Ok(_) => self.toast.show(ctx, widgets::toast::Kind::Success, success),
            // T61 store 409 语义 → 用户口径一句话（内文含卡 id 的完整 Rule 文本不进 toast）。
            Err(kz_store::Error::Rule(msg)) if msg.contains("已在这块白板里") => {
                self.toast
                    .show(ctx, widgets::toast::Kind::Warn, "已在这块白板里");
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("送入失败：{e}")),
        }
    }

    /// 新建白板并送卡（T62 / 产品 66「新建白板」分支）：标题空 = store 下一默认名；
    /// sort_order = max+1（标签行新建同规，tabs.rs 接尾规则）；建板后落卡走
    /// [`Self::send_card_to_board`]（同一 store 出口，重复守卫天然生效）。
    fn create_board_with_card(&mut self, ctx: &egui::Context, title: String, card_id: &str) {
        let Some(store) = self.store.as_mut() else {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Warn,
                "用户库未打开，无法送入白板",
            );
            return;
        };
        let now = kz_store::now_iso();
        let title = title.trim();
        let title = if title.is_empty() {
            match store.board_next_default_title() {
                Ok(t) => t,
                Err(e) => {
                    self.toast.show(
                        ctx,
                        widgets::toast::Kind::Error,
                        format!("创建白板失败：{e}"),
                    );
                    return;
                }
            }
        } else {
            title.to_owned()
        };
        let sort_order = store
            .board_list()
            .map(|l| l.iter().map(|b| b.sort_order).max().unwrap_or(0) + 1)
            .unwrap_or(0);
        let board = kz_core::Board {
            id: kz_store::new_board_id(),
            title,
            data: kz_core::BoardData::default(),
            sort_order,
            created_at: now.clone(),
            updated_at: now,
        };
        let board_id = board.id.clone();
        if let Err(e) = store.board_insert(&board) {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("创建白板失败：{e}"),
            );
            return;
        }
        self.send_card_to_board(ctx, &board_id, card_id, "已放入新白板".to_owned());
    }

    /// 新建卡组入口统一走这里（虚线卡 / 快捷键 N / 首页功能列，T28 三入口）：
    /// 双筛 → 直接按筛选主盟国建（跳过浮层）；只筛主国 → 浮层预选主国（可换）；
    /// 无筛选 → 空浮层两步点选（需求方 2026-12-12 指令）。
    /// 连拍收尾（决策 #72）：统一编码落盘 + toast，返回结果文本（脚本通道要打印）。
    #[cfg(all(debug_assertions, feature = "dev-shot"))]
    fn flush_dev_burst(&mut self, ctx: &egui::Context, count_label: &str, count: usize) -> String {
        let route_dbg = format!("{:?}", self.route.current);
        let meta = dev_shot::ShotMeta {
            route: &route_dbg,
            mode: count_label,
            hit_count: count,
        };
        let (kind, msg) = match self.dev_burst.take() {
            Some(burst) => match burst.save(user_root().join("dev/shots"), &meta) {
                Ok(msg) => (widgets::toast::Kind::Success, msg),
                Err(e) => (widgets::toast::Kind::Error, format!("连拍失败：{e:#}")),
            },
            None => (
                widgets::toast::Kind::Error,
                "连拍失败：没有进行中的连拍".to_owned(),
            ),
        };
        self.toast.show(ctx, kind, msg.clone());
        msg
    }

    /// 新建卡组入口统一走这里（虚线卡 / 快捷键 N / 首页功能列，T28 三入口）：
    /// 双筛 → 直接按筛选主盟国建（跳过浮层）；只筛主国 → 浮层预选主国（可换）；
    /// 无筛选 → 空浮层两步点选（需求方 2026-12-12 指令）。
    /// 「双筛直建」判定只在这里有一份——卡组库虚线卡只上报点击，不自己判规则。
    fn open_deck_new(&mut self, ctx: &egui::Context) {
        let f_main = self.decks_page.filter_main;
        let f_ally = self.decks_page.filter_ally;
        if let (Some(m), Some(a)) = (f_main, f_ally) {
            // 快捷入口没有模式开关（那是浮层里的选择）→ 官方卡组。
            self.create_deck(ctx, m, a, kz_core::MODE_OFFICIAL, None);
        } else {
            let caps = self.diy_cap_defaults();
            self.deck_new.open_with(ctx.time(), f_main, f_ally, caps);
        }
    }

    /// T82b：DIY 上限设置默认值（新建表单回显源；读侧容错 u8_or，T82 设置页同款）。
    fn diy_cap_defaults(&self) -> (u8, u8) {
        use kz_core::settings::{keys, u8_or};
        let raw = |k: &str| {
            self.store
                .as_ref()
                .and_then(|s| s.setting_get(k).ok())
                .flatten()
        };
        (
            u8_or(raw(keys::DIY_MAIN_CAP).as_deref(), 28),
            u8_or(raw(keys::DIY_ALLY_CAP).as_deref(), 12),
        )
    }

    /// 打开某套卡组的编辑器（T35：新建后 / 卡组库双击；#84：记为「上次编辑」）。
    fn open_deck_edit(&mut self, ctx: &egui::Context, id: &str) {
        if !self.decks.iter().any(|d| d.id == id) {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "卡组不存在");
            return;
        }
        self.state.last_edited_deck = Some(id.to_owned());
        self.deck_edit.open(id);
        self.route.switch_to(pages::Page::DeckEdit, ctx.time());
    }

    /// T47 面板动作分发（一处判定）：编辑/复制代码/高亮/删除本轮接通；
    /// 克隆/封面 T48、出图接线随下一批（面板侧置灰）。
    fn handle_panel_action(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        action: pages::decks::PanelAction,
    ) {
        use pages::decks::PanelAction;
        match action {
            PanelAction::Edit => self.open_deck_edit(ctx, id),
            PanelAction::Highlight => {
                let on = self
                    .decks
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| !d.highlighted);
                if let Some(on) = on {
                    self.decks_page.highlight_request = Some((id.to_owned(), on));
                }
            }
            PanelAction::Delete => {
                let confirm_first = self
                    .store
                    .as_ref()
                    .and_then(|s| {
                        s.setting_get_typed::<bool>(kz_core::settings::keys::CONFIRM_DELETE_DECK)
                            .ok()
                    })
                    .unwrap_or(true);
                let name = self
                    .decks
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| d.name.clone());
                if let Some(name) = name {
                    if confirm_first {
                        self.pending_confirm = PendingConfirm::DeleteDeck;
                        self.confirm.ask(ctx.time(), format!("删除「{name}」？"));
                    } else {
                        self.delete_selected_deck(ctx);
                    }
                }
            }
            PanelAction::CopyCode => {
                let Some(d) = self.decks.iter().find(|d| d.id == id) else {
                    return;
                };
                // T80 / 产品 88：含 DIY 卡的卡组 → 码尾带 `|DIY|` 段（缺卡码原样保留）。
                let (official, diy) = kz_core::deck::split_entries(d, &self.data);
                match kz_core::deckcode::build_code_with_diy(
                    d.main_nation,
                    d.ally_nation,
                    &official,
                    &diy,
                    &self.data,
                ) {
                    Ok(code) => {
                        ctx.copy_text(code);
                        self.toast
                            .show(ctx, widgets::toast::Kind::Success, "已复制卡组码");
                    }
                    Err(e) => self.toast.show(
                        ctx,
                        widgets::toast::Kind::Error,
                        format!("生成卡组码失败：{e}"),
                    ),
                }
            }
            PanelAction::ExportImage => self.export_deck_image(ctx, id),
            PanelAction::Clone => self.clone_deck(ctx, id),
            PanelAction::Analyze => {
                // T71（产品 75）：带卡组进分析页——置选中 + 待载标记（进页帧载
                // 存档或播种默认，目标牌置第一张），签名 diff 自动出 12 张图。
                self.analysis.enter_with_deck(id);
                self.route.switch_to(pages::Page::Analysis, ctx.time());
            }
            PanelAction::Cover => {
                // T48 封面浮层（#102：确认后直接覆盖，不二次确认）；T80：DIY 行入列。
                if let Some(d) = self.decks.iter().find(|d| d.id == id).cloned() {
                    self.deck_cover.open(ctx.time(), &d, &self.data, &self.diy);
                }
            }
        }
    }

    /// T47 粘贴导入（产品 110 / 草图 G2）：读剪贴板 → `parse_deck_batch` 多码批量建组，
    /// 无浮层；违规内容警告但允许保存（产品 110 口径，接口 `decks/import` 维持 M5 契约）。
    /// 结果只发一条 toast（A6 F4：单槽同帧第二条会顶掉第一条——级别与文案在
    /// [`Self::paste_import_toast`] 集中选）。
    fn paste_import_from_clipboard(&mut self, ctx: &egui::Context) {
        let text = self.clipboard.get().unwrap_or_default();
        if text.trim().is_empty() {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "剪贴板为空");
            return;
        }
        let batches = kz_core::deckcode::parse_deck_batch(&text, &self.data);
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法导入");
            return;
        };
        let now = kz_store::now_iso();
        let (imported, failed, warned) =
            Self::paste_import_decks(store, &batches, &self.data, &now);
        self.refresh_decks(ctx);
        let (kind, msg) = Self::paste_import_toast(imported, &failed, warned);
        self.toast.show(ctx, kind, msg);
    }

    /// 粘贴导入落库核心（无 UI，测试直驱）：逐段建卡组写库。
    /// 返回（成功套数，失败明细，含不合规卡的成功套数）。
    fn paste_import_decks(
        store: &mut kz_store::Store,
        batches: &[kz_core::deckcode::DeckBatch],
        data: &kz_core::OfficialData,
        now: &str,
    ) -> (usize, Vec<String>, usize) {
        let mut names: Vec<String> = store
            .deck_list()
            .map(|l| l.iter().map(|d| d.name.clone()).collect())
            .unwrap_or_default();
        // 同名改名助手（拍板 2026-12-18）：与 zip 导入通道同走 kz-core
        // `packs::unique_name`——#97③「名 = 文本名称行」口径不变，只在重名时 (2) 起号。
        let mut taken: std::collections::BTreeSet<String> = names.iter().cloned().collect();
        let mut imported = 0usize;
        let mut failed: Vec<String> = Vec::new();
        let mut warned = 0usize;
        for (bi, b) in batches.iter().enumerate() {
            if !b.errors.is_empty() {
                failed.push(format!("第 {} 段解析失败", bi + 1));
                continue;
            }
            let (Some(main), Some(ally)) = (b.main, b.ally) else {
                failed.push(format!("第 {} 段缺主国/盟国", bi + 1));
                continue;
            };
            let name = match b.name.clone() {
                Some(n) => {
                    let n = kz_core::packs::unique_name(&n, &mut taken);
                    names.push(n.clone());
                    n
                }
                None => {
                    let n = kz_core::deck::next_default_import_name(&names);
                    names.push(n.clone());
                    taken.insert(n.clone());
                    n
                }
            };
            let mut deck = kz_core::Deck {
                id: kz_store::new_deck_id(),
                name,
                // T80：批含 DIY 段 = DIY 卡组（官方段照常；DIY 码含缺卡原样入表）。
                mode: if b.diy.is_empty() {
                    kz_core::MODE_OFFICIAL
                } else {
                    kz_core::MODE_DIY
                }
                .into(),
                main_nation: main,
                ally_nation: ally,
                hq_name: b.hq.clone(),
                cards: Default::default(),
                cover_card_id: None,
                highlighted: false,
                main_cap: None,
                ally_cap: None,
                ally_gold_allowed: None,
                created_at: now.to_owned(),
                updated_at: now.to_owned(),
            };
            // 产品 110：违规 = 警告但允许保存（problems 非空仍写库）。
            let problems = kz_core::deck::import_cards_into(&mut deck, &b.cards, data);
            // T80：`|DIY|` 段码入表（库内 / 库外都原样保留——缺卡由编辑器缺卡行提示）。
            for (code, n) in &b.diy {
                deck.add_card(code, *n);
            }
            if let Err(e) = store.deck_insert(&deck) {
                failed.push(format!("第 {} 段写入失败：{e}", bi + 1));
                continue;
            }
            if !problems.is_empty() {
                warned += 1;
            }
            imported += 1;
        }
        (imported, failed, warned)
    }

    /// 结果提示（单条，A6 F4 拍板 2026-12-18）：按结果选级别——全部失败 Error /
    /// 部分失败或含违规 Warn / 全部成功 Success；成功数与警告并进同一条文案
    /// （产品 110「违规给警告但允许保存」口径；措辞全部复用既有字）。
    fn paste_import_toast(
        imported: usize,
        failed: &[String],
        warned: usize,
    ) -> (widgets::toast::Kind, String) {
        let mut msg = format!("已从剪贴板导入 {imported} 套卡组");
        if !failed.is_empty() {
            msg.push_str(&format!("；{}", failed.join("、")));
        }
        if warned > 0 {
            msg.push_str(&format!("；{warned} 套含不合规卡，已按原样保存"));
        }
        let kind = if imported == 0 {
            widgets::toast::Kind::Error
        } else if !failed.is_empty() || warned > 0 {
            widgets::toast::Kind::Warn
        } else {
            widgets::toast::Kind::Success
        };
        (kind, msg)
    }

    // ===== T50 回收站 =====

    /// 条目重装（动作落库后浮层保持打开；无库 = 清空浮层列表）。
    /// 设置页「回收站」信息行同拍重读（T84：恢复 / 彻底删除后条数随数据变化）。
    fn trash_reload(&mut self) {
        let entries = self
            .store
            .as_ref()
            .map(|s| s.trash_list())
            .transpose()
            .ok()
            .flatten()
            .unwrap_or_default();
        self.deck_trash.reload(entries);
        self.settings_page.refresh_data_info(self.store.as_ref());
    }

    /// 恢复单条（T50；T61 起卡组/白板同出口）：写回原表 + 删 trash 行 + 刷新
    /// 卡组缓存与白板标签列表。
    pub fn trash_restore_one(&mut self, ctx: &egui::Context, id: &str) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        // 恢复前先取条目名（恢复后条目已出回收站；kind 无关——卡组/白板通用）。
        let name = store
            .trash_list()
            .ok()
            .and_then(|l| l.into_iter().find(|e| e.id == id))
            .map(|e| e.name);
        match store.trash_restore(id) {
            Ok(()) => {
                // 白板恢复后标签列表同步（页面缓存重读，工作副本不动）。
                self.board.reload_tabs(store);
                self.refresh_decks(ctx);
                self.trash_reload();
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已恢复 {}", name.as_deref().unwrap_or("条目")),
                );
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("恢复失败：{e}")),
        }
    }

    /// 彻底删除单条（T50，调用方先二次确认）。
    fn trash_purge_one(&mut self, ctx: &egui::Context, id: &str) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        match store.trash_purge(id) {
            Ok(()) => {
                self.trash_reload();
                self.toast
                    .show(ctx, widgets::toast::Kind::Success, "已彻底删除");
            }
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("彻底删除失败：{e}"),
            ),
        }
    }

    /// 全部恢复（T50 / #101④；T61 起含白板——报数按条目计）。
    fn trash_restore_everything(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        match store.trash_restore_all() {
            Ok(n) => {
                // 白板恢复后标签列表同步（页面缓存重读，工作副本不动）。
                self.board.reload_tabs(store);
                self.refresh_decks(ctx);
                self.trash_reload();
                self.toast
                    .show(ctx, widgets::toast::Kind::Success, format!("已恢复 {n} 项"));
            }
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("全部恢复失败：{e}"),
            ),
        }
    }

    /// 全部彻底删除（T50 / #101④，调用方先二次确认；T61 起含白板）。
    fn trash_purge_everything(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        match store.trash_purge_all() {
            Ok(n) => {
                self.trash_reload();
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已彻底删除 {n} 项"),
                );
            }
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("全部删除失败：{e}"),
            ),
        }
    }

    /// T48 克隆（产品 39）：复制卡表 + 高亮与全部字段，新 id + 克隆名序号。
    /// 落库逻辑 = [`kz_store::Store::deck_clone`]（与 T52 接口共用一份）。
    fn clone_deck(&mut self, ctx: &egui::Context, id: &str) {
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法克隆");
            return;
        };
        let now = kz_store::now_iso();
        match store.deck_clone(id, &now) {
            Ok(d) => {
                let name = d.name.clone();
                self.refresh_decks(ctx);
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已克隆为「{name}」"),
                );
            }
            Err(kz_store::Error::NotFound(_)) => {
                self.toast
                    .show(ctx, widgets::toast::Kind::Warn, "卡组不存在");
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("克隆失败：{e}")),
        }
    }

    /// T48 封面落库（#102：直接覆盖）：写 cover_card_id + 缓存回填 + toast。
    fn set_deck_cover(&mut self, ctx: &egui::Context, id: &str, card_id: &str) {
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，封面未保存");
            return;
        };
        let now = kz_store::now_iso();
        match store.deck_get(id) {
            Ok(Some(mut d)) => {
                d.cover_card_id = Some(card_id.to_owned());
                match store.deck_update(&d, &now) {
                    Ok(()) => {
                        if let Some(c) = self.decks.iter_mut().find(|c| c.id == id) {
                            *c = d;
                        }
                        self.toast
                            .show(ctx, widgets::toast::Kind::Success, "封面已更新");
                    }
                    Err(e) => self.toast.show(
                        ctx,
                        widgets::toast::Kind::Error,
                        format!("封面保存失败：{e}"),
                    ),
                }
            }
            Ok(None) => self
                .toast
                .show(ctx, widgets::toast::Kind::Warn, "卡组不存在"),
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("读卡组失败：{e}")),
        }
    }

    /// T47 面板「出图」（产品 36 / 决策 #95②）：rfd 选路径 → kz-media 合成卡组图 PNG。
    /// 渲染同步跑（~0.3–0.7s）——发生在模态保存框之后，与旧版同款体验；实机若超 1s
    /// 再议后台线程（挂账实机项）。
    fn export_deck_image(&mut self, ctx: &egui::Context, id: &str) {
        let Some(d) = self.decks.iter().find(|d| d.id == id) else {
            return;
        };
        let date = kz_store::now_iso();
        let file = kz_media::deck_image::image_file_name(&d.name, &date[..10.min(date.len())]);
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG 图片", &["png"])
            .set_file_name(&file)
            .save_file()
        else {
            return; // 用户取消
        };
        let png = match self.render_deck_png(d) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("生成卡组图失败：{e}"),
                );
                return;
            }
        };
        match std::fs::write(&path, png) {
            Ok(()) => self.toast.show(
                ctx,
                widgets::toast::Kind::Success,
                format!("已导出卡组图 {}", path.display()),
            ),
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("写入文件失败：{e}"),
            ),
        }
    }

    /// T51 zip 导出（产品 62 / #101⑤）：勾选浮层确认后 rfd 落 `卡组库-YYYY-MM-DD.zip`。
    /// 含图时渲染同步跑（release ~0.2s/套，藏在本浮层之后）——与 T47 出图同口径，
    /// 实机明显卡顿再议后台线程（挂账实机项）。
    fn export_zip(&mut self, ctx: &egui::Context, include_images: bool) {
        let Some(store) = self.store.as_ref() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法导出");
            return;
        };
        let date = kz_store::now_iso();
        let file = format!("卡组库-{}.zip", &date[..10.min(date.len())]);
        let Some(path) = rfd::FileDialog::new()
            .add_filter("zip 压缩包", &["zip"])
            .set_file_name(&file)
            .save_file()
        else {
            return; // 用户取消
        };
        let zip = store.pack_export(&self.data, include_images, |d| self.render_deck_png(d).ok());
        match zip {
            Ok(bytes) => match std::fs::write(&path, &bytes) {
                Ok(()) => self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已导出卡组库 {}", path.display()),
                ),
                Err(e) => self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("写入文件失败：{e}"),
                ),
            },
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("导出失败：{e}")),
        }
    }

    /// T51 zip 导入（产品 62）：rfd 选文件 → 备份 + 整包事务导入 → 结果浮层
    /// （设置键 import_result_popup 关时只 toast 摘要，#101⑤）。
    /// 卡组库导出分流（T82 / 产品 91）：EXPORT_DEFAULT = image / both 跳过勾选浮层
    /// 直接打含图 zip；code（默认档）保持现行行为——先开勾选浮层再导（M6 已验收
    /// 交互不破坏）。zip 恒含卡组码，both 与 image 在整库档不可区分（偏差记 T82 报告）。
    fn export_deck_zip_with_default(&mut self, ctx: &egui::Context) {
        let raw = self.store.as_ref().and_then(|s| {
            s.setting_get(kz_core::settings::keys::EXPORT_DEFAULT)
                .ok()
                .flatten()
        });
        match kz_core::settings::export_default_or(raw.as_deref()) {
            kz_core::settings::ExportDefault::Image | kz_core::settings::ExportDefault::Both => {
                self.export_zip(ctx, true)
            }
            kz_core::settings::ExportDefault::Code => self.pack_export.open(ctx.time()),
        }
    }

    /// 设置页出后处理（T82）：待落库键值走 `setting_set`（失败 toast 不静默），
    /// 各请求复用既有链路（T51 / T79 / T50）；「立即备份」T83 接入先出提示。
    fn settings_after_show(&mut self, ctx: &egui::Context) {
        for (key, value_json) in self.settings_page.take_writes() {
            match self.store.as_mut() {
                Some(store) => {
                    if let Err(e) = store.setting_set(&key, &value_json) {
                        self.toast.show(
                            ctx,
                            widgets::toast::Kind::Error,
                            format!("设置「{key}」保存失败：{e}"),
                        );
                    } else if key == kz_core::settings::keys::REDUCE_MOTION {
                        // 即时生效：缓存旗标同步，下一帧 anim 闸吃到新值（产品 90）。
                        self.reduce_motion =
                            kz_core::settings::bool_or(Some(value_json.as_str()), false);
                    } else if key == kz_core::settings::keys::PRECISE_INPUT {
                        // 即时生效（产品 90）：下一帧 NumField 簇按新值显隐（T82c）。
                        self.precise_input =
                            kz_core::settings::bool_or(Some(value_json.as_str()), true);
                    } else if key == kz_core::settings::keys::SHORTCUTS {
                        // 即时生效（T92 / 产品 103）：分发表整体重建，下一帧按新表
                        // 命中——旧键不再触发、新键触发。
                        self.hotkeys = widgets::hotkeys::table_from_json(&value_json);
                    } else if key == kz_core::settings::keys::TOPBAR_STATS {
                        // 即时生效（T84 / 产品 90）：勾选缓存同步，下一帧顶栏统计区
                        // 按新勾选渲染（读侧 topbar_stats_or 同源容错）。
                        let sel = kz_core::settings::topbar_stats_or(Some(value_json.as_str()));
                        for (i, k) in kz_core::settings::TOPBAR_STAT_KEYS.iter().enumerate() {
                            self.topbar_stats_shown[i] = sel.contains(k);
                        }
                    }
                }
                None => {
                    self.toast
                        .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，设置不落库")
                }
            }
        }
        // 快捷键改键成功 / 恢复默认（T92 / M-18 成功提示走 M-03）。
        if let Some(n) = self.settings_page.take_notice() {
            let kind = if n.warn {
                widgets::toast::Kind::Warn
            } else {
                widgets::toast::Kind::Success
            };
            self.toast.show(ctx, kind, n.msg);
        }
        // 导入与导出（T51 / T79 同链路）。
        if std::mem::take(&mut self.settings_page.deck_zip_import_request) {
            self.import_zip(ctx);
        }
        if std::mem::take(&mut self.settings_page.deck_zip_export_request) {
            self.export_deck_zip_with_default(ctx);
        }
        if std::mem::take(&mut self.settings_page.diy_zip_export_request) {
            self.export_diy_zip(ctx);
        }
        if std::mem::take(&mut self.settings_page.diy_zip_import_request) {
            self.import_diy_zip_from_dialog(ctx);
        }
        // 数据与备份（T83）：手动备份满 7 先确认；恢复先二次确认。回收站 = 既有
        // 浮层（T50 同链路，产品 95 不新画）。
        if std::mem::take(&mut self.settings_page.backup_request) {
            self.request_backup_now(ctx);
        }
        if let Some(name) = std::mem::take(&mut self.settings_page.restore_request) {
            self.open_restore_confirm(ctx, name);
        }
        if std::mem::take(&mut self.settings_page.open_trash_request) {
            // 无库 / 读失败闸（R5a 第 5 条 + A8 挂账对齐项，fix-B5 任务 5）：同函数
            // 备份 / 恢复都有 Warn，此处补齐——读失败同样不开空浮层（用户会把空
            // 浮层误读为「回收站为空」）。
            let Some(store) = self.store.as_ref() else {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Warn,
                    "用户库未打开，无法打开回收站",
                );
                return;
            };
            match store.trash_list() {
                Ok(entries) => self.deck_trash.open(ctx.time(), entries),
                Err(e) => self.toast.show(
                    ctx,
                    widgets::toast::Kind::Warn,
                    format!("回收站读取失败：{e}"),
                ),
            }
        }
    }

    /// 「立即备份」（T83 / 产品 92 前半）：手动类满 7（[`kz_store::BACKUP_KEEP`]）
    /// 先弹确认（草图态样「手动备份已满 7 份」：说明会移除最早一份），否则直接建。
    fn request_backup_now(&mut self, ctx: &egui::Context) {
        if self.store.is_none() {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法备份");
            return;
        }
        let oldest = self
            .settings_page
            .backups()
            .iter()
            .filter(|b| b.kind == kz_store::BackupKind::Manual)
            .nth(kz_store::BACKUP_KEEP - 1)
            .map(|b| b.name.clone());
        match oldest {
            Some(name) => {
                self.pending_confirm = PendingConfirm::BackupNow;
                self.confirm.ask_detail(
                    ctx.time(),
                    "手动备份已满 7 份",
                    "",
                    vec![format!("将先移除最早的一份 {name}，再生成新备份。")],
                    "继续备份",
                );
            }
            None => self.backup_now(ctx),
        }
    }

    /// 手动备份执行（同步——库份几 MB 级，T51 导出同步先例；完成刷列表 + toast）。
    fn backup_now(&mut self, ctx: &egui::Context) {
        let Some(store) = self.store.as_ref() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法备份");
            return;
        };
        let db = store.db_path().to_path_buf();
        let images = store.images_root().to_path_buf();
        let backups = crate::pages::settings::backups_dir_of(&db);
        match kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual) {
            Ok(item) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!(
                        "已备份：{}（{}）",
                        item.name,
                        if item.has_images {
                            "含图片"
                        } else {
                            "仅数据库"
                        }
                    ),
                );
                // 最近动态备份事件（T84）：手动备份成功记一条（对象 = 备份名）。
                self.state.recents.insert(
                    "backup".to_owned(),
                    state::RecentEntry {
                        object: Some(item.name),
                        kind: "备份".to_owned(),
                    },
                );
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("备份失败：{e}")),
        }
        // 成败都刷列表（失败也可能轮换过 / 列表展示要与磁盘一致）。
        self.settings_page.reload_backups(Some(&backups));
    }

    /// 「恢复」二次确认浮层（T83 / G9 / 草图态样「恢复备份」：将恢复到 XX + 恢复前
    /// 自动生成安全副本警示 + 取消 / 确认恢复）。
    fn open_restore_confirm(&mut self, ctx: &egui::Context, name: String) {
        // 行信息（类型 / 时间 / 含图片）从列表缓存取；缓存缺失（跨页陈旧）也能恢复，
        // 只是描述行退化为纯名字。
        let line = match self.settings_page.backups().iter().find(|b| b.name == name) {
            Some(b) => format!(
                "将恢复到 {}（{} · {} · {}）。",
                b.name,
                if b.kind == kz_store::BackupKind::Daily {
                    "每日"
                } else {
                    "手动"
                },
                crate::pages::settings::backup_time_short(&b.modified),
                if b.has_images {
                    "含图片"
                } else {
                    "仅数据库"
                }
            ),
            None => format!("将恢复到 {name}。"),
        };
        self.pending_confirm = PendingConfirm::RestoreBackup(name);
        self.confirm.ask_detail(
            ctx.time(),
            "恢复备份",
            "",
            vec![
                line,
                "恢复前会自动生成一份安全副本；当前数据中较新的改动会被备份时的状态覆盖。"
                    .to_owned(),
            ],
            "确认恢复",
        );
    }

    /// 恢复执行（T83 / 产品 92 后半）：关库 → 校验 + 安全副本 + 换库 + 图片加性
    /// 解包（kz-store `restore`，坏包在换库前拒绝）→ 重开库 → 全页缓存刷新。
    /// 恢复后回落首页（拍板）：白板 / 编辑器工作副本已随离页 flush + 重置
    /// （`leave_board_flush` 同模式），卡组 / DIY / 设置 / 回收站缓存这里重读。
    fn restore_backup(&mut self, ctx: &egui::Context, name: &str) {
        let Some(store) = self.store.as_ref() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法恢复");
            return;
        };
        let db = store.db_path().to_path_buf();
        let images = store.images_root().to_path_buf();
        let backups = crate::pages::settings::backups_dir_of(&db);
        // 冷启动每日备份线程可能仍在跑（含图片包可跑数秒）：先 join 收尾再换库——
        // 它持独立连接，Windows 下文件占用会让 restore 换名失败或备份撕裂（A6 挂账
        // 拍板 2026-12-18）。恢复是显式动作，阻塞等秒级可接受；句柄取走（None）后
        // 不会重复 join。
        if let Some(handle) = self.daily_backup_join.take() {
            let _ = handle.join();
        }
        // 换库前必须释放本进程连接（Connection 单写者约定 §2.3）：库句柄先出闸。
        self.store = None;
        let result = kz_store::restore(&db, &images, &backups, name);
        // 无论成败都重开库：失败路径库文件未动，重开即恢复现场；成功路径载入新库
        // （旧版本份恢复时自动迁移到最新 schema，open_user_db 同一入口）。
        match kz_store::open_user_db(&db, &backups) {
            Ok(report) => {
                self.store = Some(report.store);
                self.refresh_after_restore(ctx);
                match result {
                    Ok(r) => {
                        let safety_note = match &r.safety {
                            Some(s) => format!("安全副本 {s}"),
                            None => "当前库异常，未生成安全副本".to_owned(),
                        };
                        let mut msg = format!("已恢复到 {name}（{safety_note}）");
                        if r.images_included {
                            msg.push_str(&format!("，图片写回 {} 个", r.images_restored));
                        }
                        self.toast.show(ctx, widgets::toast::Kind::Success, msg);
                        // 最近动态备份事件（T84）：恢复完成记一条（对象 = 恢复到的份）。
                        self.state.recents.insert(
                            "backup".to_owned(),
                            state::RecentEntry {
                                object: Some(name.to_owned()),
                                kind: "恢复".to_owned(),
                            },
                        );
                        if let Some(err) = r.image_error {
                            // 库已换成功，图片失败显式报告（旧库 maintenance.py:115 口径）。
                            self.toast.show(
                                ctx,
                                widgets::toast::Kind::Warn,
                                format!("图片写回失败：{err}"),
                            );
                        }
                    }
                    Err(e) => self.toast.show(
                        ctx,
                        widgets::toast::Kind::Error,
                        format!("恢复失败：{e}（当前库未受影响）"),
                    ),
                }
            }
            Err(e) => {
                // A8 挂账（fix-B5 任务 2）：重开失败后 store 停 None、路由不切，设置页
                // 锚相等会让 `ensure_loaded` 永不触发、页面停在旧库缓存。回到「尚未加载」
                // 态，下一帧按 None 重读（值回默认、备份列表清空）——复用任务 1 的单一机制。
                self.settings_page.mark_unloaded();
                // 卡组 / DIY 页缓存同口径（fix-B7 补 fix-B5 任务 2 备注：store 停 None
                // 后 refresh_decks / refresh_diy_index 早退，旧库列表会一直挂在页上）
                // ——清空回落无库空态（与启动无库一致）；选中卡组指向已消失的旧库 id
                // 一并清除（成功路径 refresh_after_restore 同款）。
                self.decks = Vec::new();
                self.decks_page.selected = None;
                self.diy = Vec::new();
                self.diy_editor.mark_library_unloaded();
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("恢复后重开用户库失败：{e}"),
                );
            }
        }
    }

    /// 恢复后的缓存刷新：卡组缓存 + 选中态、DIY 索引与 DIY 页库视图、设置页全部值
    /// 与备份列表（卡组页 / DIY 页进页各读各的 store 数据，回落首页后天然重读）。
    fn refresh_after_restore(&mut self, ctx: &egui::Context) {
        self.refresh_decks(ctx);
        self.decks_page.selected = None;
        self.diy = load_diy_index(self.store.as_ref());
        if let Some(store) = self.store.as_ref() {
            self.diy_editor.refresh_library(store);
        }
        self.settings_page.reload(self.store.as_ref());
        self.settings_page.reload_backups(
            self.store
                .as_ref()
                .map(|s| crate::pages::settings::backups_dir_of(s.db_path()))
                .as_deref(),
        );
        // 换库 = 换设置（T84）：顶栏统计勾选 / 收起态 / 列表默认形式随新库重读
        // （同页值 reload 的 App 侧缓存面；缺行回落默认的读侧口径与启动装配同源）。
        let stats_raw = self
            .store
            .as_ref()
            .and_then(|s| s.setting_get(kz_core::settings::keys::TOPBAR_STATS).ok())
            .flatten();
        let stats_sel = kz_core::settings::topbar_stats_or(stats_raw.as_deref());
        for (i, k) in kz_core::settings::TOPBAR_STAT_KEYS.iter().enumerate() {
            self.topbar_stats_shown[i] = stats_sel.contains(k);
        }
        self.top_bar.expanded = !self
            .store
            .as_ref()
            .and_then(|s| {
                s.setting_get(kz_core::settings::keys::TOPBAR_COLLAPSED)
                    .ok()
            })
            .flatten()
            .is_some_and(|v| kz_core::settings::bool_or(Some(v.as_str()), false));
        if let Some(raw) = self
            .store
            .as_ref()
            .and_then(|s| s.setting_get(kz_core::settings::keys::CARDS_LIST_FORM).ok())
            .flatten()
        {
            self.cards
                .set_default_list_form(kz_core::settings::cards_list_form_or(Some(&raw)));
        }
        // T85 挂账清偿：恢复 = 设置键回滚——减少动效 / 精确输入 / 键位表三内存缓存
        // 同步重读（启动装配同款容错读：坏行 / 缺行回落默认；下一帧闸 / 分发表即吃新值）。
        let raw = self
            .store
            .as_ref()
            .and_then(|s| s.setting_get(kz_core::settings::keys::REDUCE_MOTION).ok())
            .flatten();
        self.reduce_motion = kz_core::settings::bool_or(raw.as_deref(), false);
        let raw = self
            .store
            .as_ref()
            .and_then(|s| s.setting_get(kz_core::settings::keys::PRECISE_INPUT).ok())
            .flatten();
        self.precise_input = kz_core::settings::bool_or(raw.as_deref(), true);
        let raw = self
            .store
            .as_ref()
            .and_then(|s| s.setting_get(kz_core::settings::keys::SHORTCUTS).ok())
            .flatten();
        self.hotkeys = raw
            .map(|v| widgets::hotkeys::table_from_json(&v))
            .unwrap_or_else(widgets::hotkeys::default_table);
        // 白板工作副本已随离页 flush + 重置（T55 口径）；恢复后回落首页（拍板）。
        self.route.switch_to(pages::Page::Home, ctx.time());
    }

    fn import_zip(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("zip 压缩包", &["zip"])
            .pick_file()
        else {
            return; // 用户取消
        };
        self.confirm_then_import_deck_zip(ctx, path);
    }

    /// fix-B8 导入确认闸（卡组包）：只读探测 zip 中央目录（不解压、不写库），
    /// 解压后总体积 > [`kz_store::IMPORT_CONFIRM_BYTES`]（1 GiB）先弹确认浮层，
    /// 确认 → [`Self::import_deck_zip_at`]；≤ 阈值或探测失败（错误仍由导入
    /// 执行段按旧口径报，浮层不吞）→ 直接导入，旧交互不变。
    fn confirm_then_import_deck_zip(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        if let Some(probe) = kz_store::pack_probe(&path)
            .ok()
            .filter(|p| kz_store::import_needs_confirm(p.total_bytes))
        {
            let (title, lines) = deck_import_confirm_text(&probe, &import_file_name(&path));
            self.pending_confirm = PendingConfirm::ImportDeckZip(path);
            self.confirm
                .ask_detail(ctx.time(), title, "", lines, "确认导入");
            return;
        }
        self.import_deck_zip_at(ctx, path);
    }

    /// 导入执行段（原 `import_zip` 主体，T51）：读文件 → 备份 + 整包事务导入。
    /// fix-B8 起由确认闸（[`Self::confirm_then_import_deck_zip`]）或浮层确认直接调。
    fn import_deck_zip_at(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Error,
                    format!("读取文件失败：{e}"),
                );
                return;
            }
        };
        let report = match self.store.as_mut() {
            Some(store) => {
                let now = kz_store::now_iso();
                let backups = user_root().join("backups");
                store.pack_import(&self.data, &bytes, &now, &backups)
            }
            None => {
                self.toast
                    .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，无法导入");
                return;
            }
        };
        match report {
            Ok(report) => {
                let popup = self
                    .store
                    .as_ref()
                    .and_then(|s| {
                        s.setting_get_typed::<bool>(kz_core::settings::keys::IMPORT_RESULT_POPUP)
                            .ok()
                    })
                    .unwrap_or(true);
                self.refresh_decks(ctx);
                let summary = format!(
                    "已导入 {} 套 · 跳过 {} · 错误 {}",
                    report.imported,
                    report.skipped.len(),
                    report.errors.len()
                );
                if popup {
                    self.pack_report.open(ctx.time(), report);
                } else {
                    self.toast.show(ctx, widgets::toast::Kind::Success, summary);
                }
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("导入失败：{e}")),
        }
    }

    /// 卡组 → PNG 字节（kz-api 第三册同款装配：core 规划 40 格 → 卡图字节/国家图标
    /// 路径 → kz-media 合成；字体链 = 自定义 → 系统微软雅黑 → 内嵌子集兜底，#95②）。
    /// T80：DIY 卡槽 = 库内码取缩略字节（`用户数据_user/diy/` 直读）、库外码（缺卡）
    /// 线框 + 主国图标；末行码含 `|DIY|` 段（产品 100/101）。
    fn render_deck_png(&self, deck: &kz_core::Deck) -> Result<Vec<u8>, String> {
        let core_slots = kz_core::deck_image::deck_image_slots(deck, &self.data);
        let owned: Vec<(Option<Vec<u8>>, Option<std::path::PathBuf>)> = core_slots
            .iter()
            .map(|s| match s {
                kz_core::DeckImageSlot::Card(id) => {
                    if let Some(card) = self.data.card(id) {
                        return (
                            self.card_images.read(&card.image_rel),
                            self.nation_icon_path(card.nation),
                        );
                    }
                    // DIY 分支（T80 / 决策 #96 判定走 mode，这里只管卡图）：库内码 = 缩略图
                    // 字节（thumb 缺失退插画），库外码 = 缺卡 → 线框 + 主国图标。
                    match self.diy.iter().find(|d| d.code == *id) {
                        Some(d) => (
                            self.read_diy_image_bytes(&d.thumb_rel),
                            self.nation_icon_path(d.nation),
                        ),
                        None => (None, self.nation_icon_path(deck.main_nation)),
                    }
                }
                kz_core::DeckImageSlot::Hq { nation, .. }
                | kz_core::DeckImageSlot::Blank { nation } => {
                    (None, self.nation_icon_path(*nation))
                }
            })
            .collect();
        let slots: Vec<kz_media::deck_image::ImageSlot<'_>> = core_slots
            .iter()
            .zip(&owned)
            .map(|(s, (image, icon))| match s {
                kz_core::DeckImageSlot::Card(_) => kz_media::deck_image::ImageSlot::Card {
                    image: image.as_deref(),
                    icon: icon.as_deref(),
                },
                kz_core::DeckImageSlot::Hq { label, .. } => {
                    kz_media::deck_image::ImageSlot::Frame {
                        icon: icon.as_deref(),
                        label,
                    }
                }
                kz_core::DeckImageSlot::Blank { .. } => kz_media::deck_image::ImageSlot::Frame {
                    icon: icon.as_deref(),
                    label: "",
                },
            })
            .collect();
        // 末行码 = 官方段 + `|DIY|` 段（T80 / 产品 88；空段省略与纯官方码一致）。
        let (entries, diy_codes) = kz_core::deck::split_entries(deck, &self.data);
        let code = kz_core::deckcode::build_code_with_diy(
            deck.main_nation,
            deck.ally_nation,
            &entries,
            &diy_codes,
            &self.data,
        )
        .unwrap_or_default();
        let subtitle = kz_core::deck::nation_line(deck.main_nation, deck.ally_nation, false);
        let fonts =
            kz_media::deck_image::resolve_fonts(None, DECK_IMG_FONT_REGULAR, DECK_IMG_FONT_BOLD);
        let spec = kz_media::deck_image::DeckImageSpec {
            title: &deck.name,
            subtitle: &subtitle,
            code: &code,
            slots: &slots,
        };
        kz_media::deck_image::render_png(
            &spec,
            &kz_media::deck_image::FontBytes {
                regular: &fonts.regular,
                bold: &fonts.bold,
            },
        )
        .map_err(|e| format!("卡组图渲染失败：{e}"))
    }

    /// DIY 缩略图字节直读（T80 卡组图 / 取证链；`thumb_rel` 已由 [`load_diy_index`]
    /// 绝对路径化——App.diy 为空或路径缺失 = None → 上层走线框兜底）。
    fn read_diy_image_bytes(&self, abs_rel: &str) -> Option<Vec<u8>> {
        if abs_rel.is_empty() {
            return None;
        }
        std::fs::read(abs_rel).ok()
    }

    /// 国家图标路径（`{词干}_k.png` → `_w` → 无后缀，旧版同序；kz-api 第三册同款）。
    fn nation_icon_path(&self, nation: kz_core::Nation) -> Option<std::path::PathBuf> {
        let stem = nation.icon_stem()?;
        ["_k", "_w", ""]
            .iter()
            .map(|s| self.icon_dir.join(format!("{stem}{s}.png")))
            .find(|p| p.is_file())
    }

    /// T47 / 产品 28：卡牌库「导出列表」——当前筛选结果 TSV 落文件（旧版口径：
    /// 11 列 + BOM + CRLF + 注入防护 + `卡牌列表-YYYY-MM-DD.tsv`；toast 报张数）。
    fn export_cards_list(&mut self, ctx: &egui::Context) {
        let path = self.window_hwnd.and_then(|_| {
            let date = kz_store::now_iso();
            rfd::FileDialog::new()
                .add_filter("TSV 表格", &["tsv"])
                .set_file_name(format!("卡牌列表-{}.tsv", &date[..10.min(date.len())]))
                .save_file()
        });
        #[cfg(test)]
        let path = path.or_else(|| self.cards_export_target.take());
        let Some(path) = path else {
            return;
        };
        let (tsv, n) = self.cards.export_list(&self.data, &self.diy);
        match std::fs::write(&path, tsv.as_bytes()) {
            Ok(()) => self.toast.show(
                ctx,
                widgets::toast::Kind::Success,
                format!("已导出 {n} 张卡牌的列表"),
            ),
            Err(e) => self.toast.show(
                ctx,
                widgets::toast::Kind::Error,
                format!("写入文件失败：{e}"),
            ),
        }
    }

    /// 当前编辑卡组转 DIY 的默认名（T98 / #91⑤）：原名是默认名形态 →
    /// 「{主国}DIY卡组 N」全库全局号；自定义名 → None（保留原名）。
    /// 判定用缓存原名——编辑器里刚改过的名视作自定义，转 DIY 不覆盖。
    fn editor_diy_default_name(&self) -> Option<String> {
        let id = self.deck_edit.deck_id()?;
        let cached = self.decks.iter().find(|d| d.id == id)?;
        if !kz_core::deck::is_default_name(&cached.name, cached.main_nation) {
            return None;
        }
        let names: Vec<String> = self.decks.iter().map(|d| d.name.clone()).collect();
        Some(kz_core::deck::next_default_diy_name(
            &names,
            cached.main_nation,
        ))
    }

    /// 编辑器落库（T36/T38）：写 user.db + 回填缓存；失败 toast 并保留 dirty。
    /// 返回 true = 已落库（保存并退出据此决定是否回卡组库）。
    fn persist_editor_deck(&mut self, ctx: &egui::Context, deck: &kz_core::Deck) -> bool {
        let Some(store) = self.store.as_mut() else {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "用户库未打开，改动未保存");
            return false;
        };
        let now = kz_store::now_iso();
        match store.deck_update(deck, &now) {
            Ok(()) => {
                // 回填缓存时同步库侧时间戳：抄旧副本会让缓存与库立刻不一致（重排/比较全失真）。
                if let Some(d) = self.decks.iter_mut().find(|d| d.id == deck.id) {
                    *d = deck.clone();
                    d.updated_at = now;
                }
                self.deck_edit.mark_saved();
                true
            }
            Err(e) => {
                self.toast
                    .show(ctx, widgets::toast::Kind::Error, format!("保存失败：{e}"));
                // 计时重排：页面开着就会在 800ms 后自动重试（否则 dirty 卡住不再保存）。
                self.deck_edit.retry_save_later(ctx.time());
                false
            }
        }
    }

    /// 创建卡组：写库 + 缓存刷新 + 进编辑器（product-spec 35 / T35 入口）。
    /// `mode` = 浮层里选的模式（`MODE_OFFICIAL` / `MODE_DIY`）；盟国 = 主国是硬性规则，
    /// 与接口 `decks_create` 同一守卫（`validate_deck::AllyEqMain` 只能事后提示，不能拦写入）。
    /// `caps` = 浮层 DIY 上限（主国 / 盟国；仅 DIY 模式取用）——T82b 路线 B：随卡组存档
    /// （旧库 decks 表 main_cap/ally_cap/ally_gold_allowed 同款三列，M3 起已有，零迁移），
    /// 官方卡组恒 None（#30 固定规则）。
    fn create_deck(
        &mut self,
        ctx: &egui::Context,
        main: kz_core::Nation,
        ally: kz_core::Nation,
        mode: &'static str,
        caps: Option<(u8, u8)>,
    ) {
        if main == ally {
            self.toast
                .show(ctx, widgets::toast::Kind::Warn, "盟国不能与主国相同");
            return;
        }
        // T82b：盟国金卡放行 = 创建时读设置存档（旧库该键未接线属死键，本版按任务口径生效）。
        let ally_gold = if mode == kz_core::MODE_DIY {
            let raw = self
                .store
                .as_ref()
                .and_then(|s| s.setting_get(kz_core::settings::keys::DIY_ALLY_GOLD).ok())
                .flatten();
            Some(kz_core::settings::bool_or(raw.as_deref(), false))
        } else {
            None
        };
        let Some(store) = self.store.as_mut() else {
            self.toast.show(
                ctx,
                widgets::toast::Kind::Warn,
                "用户库未打开，无法创建卡组",
            );
            return;
        };
        // 默认名走 store（唯一出口：与接口 decks_create 同一套递增规则）；
        // DIY 模式 = 「{主国}DIY卡组 N」全库全局号（T98 / #91⑤）。
        let name = if mode == kz_core::MODE_OFFICIAL {
            store.deck_next_default_name(main)
        } else {
            store.deck_next_default_diy_name(main)
        };
        let name = match name {
            Ok(n) => n,
            Err(e) => {
                self.toast
                    .show(ctx, widgets::toast::Kind::Error, format!("创建失败：{e}"));
                return;
            }
        };
        let (main_cap, ally_cap) = if mode == kz_core::MODE_DIY {
            let (cm, ca) = caps.unwrap_or((28, 12));
            (Some(u16::from(cm)), Some(u16::from(ca)))
        } else {
            (None, None)
        };
        let now = kz_store::now_iso();
        let deck = kz_core::Deck {
            id: kz_store::new_deck_id(),
            name,
            mode: mode.into(),
            main_nation: main,
            ally_nation: ally,
            hq_name: None,
            cards: Default::default(),
            cover_card_id: None,
            highlighted: false,
            main_cap,
            ally_cap,
            ally_gold_allowed: ally_gold,
            created_at: now.clone(),
            updated_at: now,
        };
        match store.deck_insert(&deck) {
            Ok(()) => {
                self.refresh_decks(ctx);
                // 刚建的卡组 = 上一次的卡组（首页动态列，T33）。
                self.state.recents.insert(
                    "decks".to_owned(),
                    state::RecentEntry {
                        object: Some(deck.name.clone()),
                        kind: "卡组".to_owned(),
                    },
                );
                self.open_deck_edit(ctx, &deck.id);
                self.toast.show(
                    ctx,
                    widgets::toast::Kind::Success,
                    format!("已创建 {}", deck.name),
                );
            }
            Err(e) => self
                .toast
                .show(ctx, widgets::toast::Kind::Error, format!("创建失败：{e}")),
        }
    }

    /// 退出路径的编辑器 flush（save_on_exit 首步；不写 state.json，测试可直调）。
    pub fn flush_editor_on_exit(&mut self) {
        if let Some(draft) = self.deck_edit.draft_for_exit() {
            if let Some(store) = self.store.as_mut() {
                if let Err(e) = store.deck_update(&draft, &kz_store::now_iso()) {
                    // 失败留痕走 tracing（A6 审计 F3：eprintln 在 release 无控制台 =
                    // 什么都没有；与同文件每日备份失败 warn 同口径）。
                    tracing::warn!(error = %e, "退出时编辑器落库失败");
                }
            }
        }
    }

    /// 退出路径的白板 flush（T55：dirty 工作副本关窗前落一次；失败只打日志不阻断退出）。
    pub fn flush_board_on_exit(&mut self) {
        if let Some(store) = self.store.as_mut() {
            let now = kz_store::now_iso();
            if let Some(mut board) = self.board.board_for_save() {
                board.updated_at = now.clone();
                if let Err(e) = store.board_update(&board, &now) {
                    tracing::warn!(error = %e, "退出时白板落库失败");
                }
            }
        }
    }

    /// 退出落盘（T22-①，决策 #56⑤：上次退出页 / 各页最后位置 / 动态列对象名）。
    /// state.json 是体验加速器（state.rs 模块注释）：写失败只打日志，绝不阻断退出。
    /// sw 后端退出（CloseRequested / ViewportCommand::Close / exiting 兜底）时调用。
    pub fn save_on_exit(&mut self) {
        // 编辑器未落库改动（含未提交名称）：关窗路径最后 flush 一次（失败不阻断退出）。
        self.flush_editor_on_exit();
        // 白板未落库改动（T55）：同款关窗兜底。
        self.flush_board_on_exit();
        // 编辑器不持久化（决策 #84）：退出时在编辑器 → 记卡组库，重启回落卡组库。
        let page = self.route.current.nav_page();
        self.state.last_page = Some(page.key().to_owned());
        // 第二屏轮播中图所属页（#56）= 上次会话最后所在的功能页；整会话未离开首页 → 维持旧值。
        if let Some(p) = pages::Page::ALL.iter().find(|p| **p == page) {
            self.state.last_function_page = Some(p.key().to_owned());
        }
        let path = state::AppState::state_path();
        if let Err(e) = self.state.save(&path) {
            tracing::warn!(error = %e, "state.json 落盘失败（不影响退出）");
        }
    }

    /// 退出保存窗口尺寸（T84 / WINDOW_SIZE 键）：sw 后端正常退出路径调用，传
    /// **逻辑像素**（DPI 变化不破记忆）；最大化时不写（还原态尺寸仍走上次记忆，
    /// 不把满屏尺寸固化为普通窗）。写失败只打日志，绝不阻断退出（state.json 同口径）。
    pub fn save_window_size_on_exit(&mut self, logical_w: f32, logical_h: f32) {
        if self.window_size_saved {
            return; // CloseRequested 与 exiting 兜底双路径，只落一次
        }
        self.window_size_saved = true;
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let w = (logical_w.round() as u32).max(1);
        let h = (logical_h.round() as u32).max(1);
        if let Err(e) =
            store.setting_set(kz_core::settings::keys::WINDOW_SIZE, &format!("[{w}, {h}]"))
        {
            tracing::warn!(error = %e, "窗口尺寸保存失败（不影响退出）");
        }
    }
}

#[cfg(test)]
#[test]
fn export_filtered_cards_from_button() {
    use egui_kittest::{kittest::Queryable, Harness};

    let target = std::env::temp_dir().join(format!(
        "kz-卡牌列表-{}-{}.tsv",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时间")
            .as_nanos()
    ));
    let path = target.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 794.0))
        .with_step_dt(0.1)
        .with_max_steps(80)
        .build_ui_state(
            move |ui, state: &mut Option<App>| {
                let app = state.get_or_insert_with(|| {
                    let mut app = build_app_ctx(
                        ui.ctx(),
                        load_official().expect("官方卡牌"),
                        false,
                        Some(".kittest-no-media".into()),
                        state::AppState {
                            last_page: Some("cards".into()),
                            ..Default::default()
                        },
                        None,
                    );
                    app.cards_export_target = Some(path.clone());
                    app
                });
                app.ui(ui);
            },
            None,
        );
    h.run();
    let app = h.state_mut().as_mut().expect("卡牌库");
    let total = app.cards.hit_count(&app.data, &app.diy);
    app.cards.filter.costs.insert(5);
    h.run();
    let app = h.state_mut().as_mut().expect("筛选结果");
    let hits = app.cards.hit_count(&app.data, &app.diy);
    assert!(hits > 0 && hits < total);
    h.get_by_label("导出列表").click();
    h.run();
    let text = std::fs::read_to_string(&target).expect("导出 TSV");
    std::fs::remove_file(target).expect("清理测试文件");
    let mut rows = text.strip_prefix('\u{feff}').expect("BOM").split("\r\n");
    assert_eq!(
        rows.next().expect("表头"),
        kz_core::export::LIST_HEADERS.join("\t")
    );
    assert_eq!(rows.clone().count(), hits);
    for row in rows {
        assert_eq!(row.split('\t').count(), 11);
        assert!(row.starts_with("5\t"));
    }
}

/// A6 挂账拍板（2026-12-18）恢复/每日备份并发的回归测试：restore_backup 必须先
/// join 冷启动每日备份线程（不管在跑多久），返回前线程已收尾——否则 Windows 下
/// 备份线程的独立连接占着库文件，restore 换名失败或备份撕裂。注入一条慢线程作
/// 「在跑的每日备份」，断言 restore 返回时它已完成（标记文件已落）+ 换库生效。
#[cfg(test)]
mod restore_backup_join {
    use super::*;

    /// 空数据集 App（不加载真实 data/——restore 链路只碰用户库与缓存刷新）。
    fn empty_data() -> OfficialData {
        kz_core::OfficialData::build(Vec::new(), Vec::new(), Vec::new()).expect("空数据集应可构建")
    }

    fn deck(id: &str, name: &str) -> kz_core::Deck {
        kz_core::Deck {
            id: id.into(),
            name: name.into(),
            mode: kz_core::MODE_OFFICIAL.into(),
            main_nation: kz_core::Nation::SovietUnion,
            ally_nation: kz_core::Nation::UnitedStates,
            hq_name: None,
            cards: Default::default(),
            cover_card_id: None,
            highlighted: false,
            main_cap: None,
            ally_cap: None,
            ally_gold_allowed: None,
            created_at: "2026-12-18T00:00:00Z".into(),
            updated_at: "2026-12-18T00:00:00Z".into(),
        }
    }

    #[test]
    fn restore_waits_for_daily_backup_thread_then_swaps_db() {
        // 独立临时目录（单元测试无 CARGO_TARGET_TMPDIR；nextest 每测试独立进程）。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("kz-b4a-restore-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = dir.join("user.db");
        let mut store = kz_store::Store::open(&db).expect("开临时用户库");
        store
            .deck_insert(&deck("d1", "备份里的卡组"))
            .expect("样例 1");
        let images = store.images_root().to_path_buf();
        let backups = crate::pages::settings::backups_dir_of(&db);
        // 恢复目标（只含 d1）+ 当日日备（让 build_app_ctx 拉起的真线程判重直接
        // 退出，不与注入线程抢跑——本测试专测 join 时序）。
        let target = kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Manual)
            .expect("建恢复目标");
        kz_store::create_backup(&db, &images, &backups, kz_store::BackupKind::Daily)
            .expect("建当日日备以静默真线程");
        // 备份之后再写第二套：恢复成功 = 它被换掉。
        store
            .deck_insert(&deck("d2", "备份之后新写的"))
            .expect("样例 2");

        let ctx = egui::Context::default();
        let mut app = build_app_ctx(
            &ctx,
            empty_data(),
            false,
            Some(std::path::PathBuf::from("kz-b4a-no-media")),
            state::AppState::default(),
            Some(store),
        );
        // 注入「仍在跑的每日备份线程」：300ms 后落标记（替换真句柄——真的那份已
        // 被日备判重静默，收尾即退）。
        let marker = dir.join("backup-thread-done");
        let marker_in_thread = marker.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::fs::write(marker_in_thread, b"done").expect("落标记");
        });
        app.daily_backup_join = Some(handle);

        // 恢复：返回时注入线程必须已收尾（join 生效），库内容回到备份时点。
        app.restore_backup(&ctx, &target.name);

        assert!(
            marker.exists(),
            "restore 返回时每日备份线程还没收尾：恢复没有先 join（A6 挂账）"
        );
        assert_eq!(
            app.decks.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec!["d1"],
            "恢复后卡组应回到备份时点（d2 被换掉）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// B4b（2026-12-18）：导入导出流程与浮层关闭的回归测试（A6 F4 / #97③ / R5a 第 2、5 条）。
/// 粘贴导入的 UI 入口读系统剪贴板（测试不碰真实剪贴板），落库与提示经
/// [`App::paste_import_decks`] / [`App::paste_import_toast`] 两个无 UI 函数直驱；
/// 「只有一条 toast」由调用点单次 show 保证（循环内不发警告条）。
#[cfg(test)]
mod b4b_paste_and_trash {
    use super::*;

    fn empty_data() -> OfficialData {
        kz_core::OfficialData::build(Vec::new(), Vec::new(), Vec::new()).expect("空数据集应可构建")
    }

    fn deck(id: &str, name: &str, mode: &str) -> kz_core::Deck {
        kz_core::Deck {
            id: id.into(),
            name: name.into(),
            mode: mode.into(),
            main_nation: kz_core::Nation::SovietUnion,
            ally_nation: kz_core::Nation::UnitedStates,
            hq_name: None,
            cards: Default::default(),
            cover_card_id: None,
            highlighted: false,
            main_cap: None,
            ally_cap: None,
            ally_gold_allowed: None,
            created_at: "2026-12-18T00:00:00Z".into(),
            updated_at: "2026-12-18T00:00:00Z".into(),
        }
    }

    /// 有名有国家的合法批（空数据集下 0 张卡 = 空卡组，正常入库）。
    fn batch(name: Option<&str>) -> kz_core::deckcode::DeckBatch {
        kz_core::deckcode::DeckBatch {
            name: name.map(str::to_owned),
            main: Some(kz_core::Nation::SovietUnion),
            ally: Some(kz_core::Nation::UnitedStates),
            hq: None,
            cards: Vec::new(),
            diy: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn bad_batch() -> kz_core::deckcode::DeckBatch {
        kz_core::deckcode::DeckBatch {
            errors: vec!["bad".to_owned()],
            ..kz_core::deckcode::DeckBatch::default()
        }
    }

    fn temp_store(tag: &str) -> (std::path::PathBuf, kz_store::Store) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kz-b4b-{tag}-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = kz_store::Store::open(&dir.join("user.db")).expect("开临时用户库");
        (dir, store)
    }

    const NOW: &str = "2026-12-18T00:00:00Z";

    /// A6 F4：全部失败 → 一条 Error（修前末尾恒 Success，失败明细混在成功提示里）。
    #[test]
    fn paste_import_all_failed_is_error() {
        let data = empty_data();
        let (_dir, mut store) = temp_store("all-fail");
        let (imported, failed, warned) =
            App::paste_import_decks(&mut store, &[bad_batch()], &data, NOW);
        assert_eq!(imported, 0);
        assert_eq!(warned, 0);
        let (kind, msg) = App::paste_import_toast(imported, &failed, warned);
        assert!(
            matches!(kind, widgets::toast::Kind::Error),
            "全部失败应为 Error"
        );
        assert!(msg.contains("第 1 段解析失败"), "应含失败明细：{msg}");
        assert!(!msg.contains("已按原样保存"), "无违规不应提违规：{msg}");
    }

    /// A6 F4：部分失败 → 单条 Warn，文案同时含成功数与失败明细（修前恒 Success，
    /// 且同帧两条互相顶掉）。单条 = 函数只产出一个（级别, 文案）对，调用点只 show 一次。
    #[test]
    fn paste_import_partial_failure_is_single_warn_with_counts() {
        let data = empty_data();
        let (_dir, mut store) = temp_store("partial");
        let (imported, failed, warned) =
            App::paste_import_decks(&mut store, &[batch(Some("好套")), bad_batch()], &data, NOW);
        assert_eq!(imported, 1);
        assert_eq!(failed.len(), 1);
        let (kind, msg) = App::paste_import_toast(imported, &failed, warned);
        assert!(
            matches!(kind, widgets::toast::Kind::Warn),
            "部分失败应为 Warn"
        );
        assert!(msg.contains("已从剪贴板导入 1 套卡组"), "应含成功数：{msg}");
        assert!(msg.contains("第 2 段解析失败"), "应含失败明细：{msg}");
    }

    /// 需求方拍板 2026-12-18：文本通道卡组名与 zip 通道同走 kz-core `packs::unique_name`
    /// ——#97③「名 = 文本名称行」口径不变，只在重名时 (2) 起号。
    #[test]
    fn paste_import_same_name_twice_second_gets_paren_two() {
        let data = empty_data();
        let (_dir, mut store) = temp_store("same-name");
        App::paste_import_decks(&mut store, &[batch(Some("同名套"))], &data, NOW);
        App::paste_import_decks(&mut store, &[batch(Some("同名套"))], &data, NOW);
        let mut names: Vec<String> = store
            .deck_list()
            .expect("列卡组")
            .iter()
            .map(|d| d.name.clone())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["同名套".to_owned(), "同名套 (2)".to_owned()],
            "第二次同名导入应得 (2)"
        );
    }

    /// R5a 第 2 条：导出浮层「官方卡组 N 套」只数官方（DIY 会被跳过，不应计入）。
    #[test]
    fn official_deck_count_skips_diy_decks() {
        let decks = vec![
            deck("d1", "官方套", kz_core::MODE_OFFICIAL),
            deck("d2", "DIY 套", kz_core::MODE_DIY),
        ];
        assert_eq!(official_deck_count(&decks), 1, "DIY 卡组不应计入官方数");
    }

    /// R5a 第 5 条：无库「打开回收站」→ Warn、不开浮层（对齐同函数备份 / 恢复的闸）。
    #[test]
    fn open_trash_without_store_warns_and_stays_closed() {
        let ctx = egui::Context::default();
        let mut app = build_app_ctx(
            &ctx,
            empty_data(),
            false,
            Some(std::path::PathBuf::from("kz-b4b-no-media")),
            state::AppState::default(),
            None,
        );
        app.settings_page.open_trash_request = true;
        app.settings_after_show(&ctx);
        assert!(!app.deck_trash.active(), "无库不应打开回收站浮层");
        assert_eq!(app.toast.last_text(), Some("用户库未打开，无法打开回收站"));
    }
}

/// fix-B8（2026-12-18）：导入确认浮层文案纯函数（阈值判断本体在 kz-store 已测，
/// 这里锁 GUI 侧文案拼装——需求方批草图字段：文件名、套数 / 卡数与预设数、
/// 解压后约体积；清点不出给「未能清点」+ 截断原因行）。
#[cfg(test)]
mod b8_import_confirm_text {
    use super::*;

    #[test]
    fn human_bytes_units_and_precision() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1024), "1.0 KB");
        assert_eq!(human_bytes(5 << 20), "5.0 MB");
        assert_eq!(human_bytes(1 << 30), "1.00 GiB");
        // 需求口径：> 1 GiB 才确认（判断本体 kz-store 已测），这里锁显示精度。
        assert_eq!(human_bytes((1 << 30) + (512 << 20)), "1.50 GiB");
    }

    #[test]
    fn deck_confirm_text_lists_file_decks_and_size() {
        let probe = kz_store::PackProbe {
            total_bytes: (3 << 30) + (512 << 20),
            deck_count: Some(12),
            deck_note: None,
        };
        let (title, lines) = deck_import_confirm_text(&probe, "大战役全家桶.zip");
        assert_eq!(title, "导入卡组包");
        assert_eq!(
            lines,
            vec![
                "文件：大战役全家桶.zip".to_owned(),
                "卡组：12 套".to_owned(),
                "解压后约：3.50 GiB".to_owned(),
            ]
        );
    }

    #[test]
    fn diy_confirm_text_lists_cards_templates_and_size() {
        let probe = kz_store::DiyZipProbe {
            total_bytes: 1 << 30,
            card_count: Some(48),
            card_note: None,
            template_count: Some(6),
            template_note: None,
        };
        let (title, lines) = diy_import_confirm_text(&probe, "试作包.zip");
        assert_eq!(title, "导入 DIY 包");
        assert_eq!(
            lines,
            vec![
                "文件：试作包.zip".to_owned(),
                "卡牌：48 张".to_owned(),
                "预设：6 条".to_owned(),
                "解压后约：1.00 GiB".to_owned(),
            ]
        );
    }

    #[test]
    fn unreadable_counts_report_notes_truncated() {
        let probe = kz_store::PackProbe {
            total_bytes: 2 << 30,
            deck_count: None,
            deck_note: Some(
                "decks.json 解压后 20000000 字节，超过清点上限 16777216 字节，未数卡组套数"
                    .to_owned(),
            ),
        };
        let (_title, lines) = deck_import_confirm_text(&probe, "怪包.zip");
        assert_eq!(lines[1], "卡组：未能清点");
        let note = &lines[2];
        assert!(note.starts_with("· decks.json 解压后"));
        assert!(note.ends_with('…'), "超长原因行应截断加省略号：{note}");
        assert!(note.chars().count() <= 28, "原因行超面板一行宽：{note}");
        // 短原因不截断。
        let (_t, lines2) = deck_import_confirm_text(
            &kz_store::PackProbe {
                total_bytes: 2 << 30,
                deck_count: None,
                deck_note: Some("zip 缺少 decks.json".to_owned()),
            },
            "怪包.zip",
        );
        assert_eq!(lines2[2], "· zip 缺少 decks.json");
    }
}
