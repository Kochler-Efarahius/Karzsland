//! 数据分析页（T67 三栏骨架 + T68 参数面板 + T69 十二张图）——样机 10 的复刻：
//! 左栏卡组列表或组内选牌（与卡牌库同宽）｜中栏参数面板（380px）｜右栏图表两列网格。文件分工：
//! - [`params`]：左栏 + 中栏五节（A1–A8，T68 平移）；
//! - [`charts`]：自绘 line/bar 图表组件 + 十二张接线（A9–A11，T66 结论 =
//!   painter 直画零依赖）；
//! - 本文件：页面壳 / 计算接入 / M-16 过渡 / 放大（产品 78）。
//!
//! T70 计算接入（后台化）：每帧把「面板参数 + 目标 y/c + 卡组」折成签名
//! （[`AnalysisPage::compute_sig`]），变化即内存装配（`to_compute_params` /
//! `to_deck_spec`）→ 提交工作线程（[`compute_worker`]，std mpsc 通道回包）→
//! 帧首 [`AnalysisPage::poll_compute`] 采纳 → 十二张图 + KPI 28 条读数刷新
//! （产品 75「点卡即算」、79「带入并重新计算」、78 放大改 t* / 切先后手实时
//! 重算，同一通道）；计算在途界面照常响应（产品 80「计算不卡界面」），状态行
//! 右侧「取消」钮 = 任务 id 失配丢弃（[`AnalysisPage::cancel_compute`]）。
//! 错误路径（无目标牌）= 状态行灰字提示，不 panic（compute 返回 Result）。
//!
//! M-16（图表换数据、t* 竖线移动 → 折线和读数过渡到新值，不做逐点描线）：
//! 数据代数 `gen` 变化 → egui `animate_value_with_time` 驱动 0–1 进度
//! （小档 180ms cubic_out，动画中自动重绘、到位自动停），十二张的输入按进度
//! 插值（[`charts::lerp_inputs`]），t* 竖线从旧值滑到新值
//! （[`AnalysisPage::build_disp`]）；数组长度不一致（结构性变化）直接落新值。
//!
//! 放大（产品 78）：卡右上角「＋」→ 该图铺满图表面板（同一套自绘、更大 rect，
//! T66 要点 5 简化口径），头部行可改 t*（NumField）、切先手 / 后手（seg），
//! 「−」复原。全直角黑白灰；tokens 只用 style.rs 现有值（图表网格 / 中灰两值
//! 见 charts.rs 留审说明）。

use std::sync::mpsc::{channel, Receiver, Sender};

use kz_core::{Deck, HandSide, OfficialData};
use kz_media::CardMedia;

use crate::pages::Page;
use crate::style;
use crate::widgets::{anim, browse, num_field};

mod charts;
mod params;
mod persist;

pub use params::{PanelParams, PanelTarget, KPI_ROWS};
pub(crate) use persist::SavedState;

/// 图表网格间距（A.css `.kz-kpis` gap:24px）。
const GRID_GAP: f32 = 24.0;
/// A9 状态行高（一行 12.5px）与下距（A.css `.aw-st{margin-bottom:16px}`）。
const STATUS_H: f32 = 18.0;
const STATUS_GAP: f32 = 16.0;
/// 参数落库防抖（T71，产品 81）：与编辑器 / 白板自动保存同款 800ms——持续改动
/// 期间不落库，停手 0.8s 后写 `analysis_states`。
const SAVE_DEBOUNCE: f64 = 0.8;

/// 计算结果（后台通道；`Err` = 引擎拒算（如无目标牌），图表落占位文案）。
type ComputeResult = Result<kz_core::analysis::ComputeOutput, kz_core::analysis::AnalysisError>;

/// 工作线程任务：(任务 id, 签名, 引擎参数, 牌组解析)。全 owned 数据（Send），
/// 计算是纯 CPU 纯函数、零共享——线程间只走通道，无锁。
type ComputeJob = (
    u64,
    u64,
    kz_core::ComputeParams,
    kz_core::analysis::DeckSpec,
);

/// 工作线程回包：(任务 id, 签名, 结果, 耗时 ms)。
type ComputeMsg = (u64, u64, ComputeResult, f32);

/// 计算工作线程主循环（单线程常驻；页面销毁 = 发送端全 drop → recv 断开 →
/// 线程自然退出，参照 kz-media worker 池的通道生命周期口径）。recv 后先排干
/// 积压任务只留最新（latest-wins：连续改参数不积压 CPU），再同步算完发回。
/// 取消不在工作线程侧实现：纯 CPU 纯函数无法安全硬中断，由界面侧按任务 id
/// 失配丢弃（[`AnalysisPage::cancel_compute`]），在途线程跑完自然消亡。
fn compute_worker(rx: Receiver<ComputeJob>, tx: Sender<ComputeMsg>) {
    while let Ok(job) = rx.recv() {
        // latest-wins：只算排队里最新的一份。
        let mut latest = job;
        while let Ok(later) = rx.try_recv() {
            latest = later;
        }
        let (id, sig, params, spec) = latest;
        let t0 = std::time::Instant::now();
        let out = kz_core::analysis::compute(&spec, &params);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        if tx.send((id, sig, out, ms)).is_err() {
            break; // 接收端已销毁（页面 drop）。
        }
    }
}

/// 十二张图的输入快照（主口径；M-16 过渡的单位）。字段映射 = 旧库
/// analysis.js `chartDefs()`（Python compute 输出 → 图，键名见 build_from_output）。
/// pub 只读给测试 / T70（T68 `params_scroll` 同款口径）。
#[derive(Debug, Clone, Default)]
pub struct ChartInputs {
    /// 累计达标率 S_t（下标 0 = 回合 1）。
    pub s: Vec<f64>,
    /// 单回合达标率 f_t。
    pub f: Vec<f64>,
    /// 风险率 h_t。
    pub h: Vec<f64>,
    /// 条件剩余 R_t。
    pub r: Vec<f64>,
    /// 序列长（x 域）。
    pub z_d: usize,
    /// 期望完成回合 E[D]（A9 状态行「跨度」读数）。
    pub e_d: f64,
    /// t*（回显钳制值）。
    pub tstar: u32,
    /// 分位点 q（读数行）。
    pub q: f64,
    /// 分位 / 尾部 CTE 五值：t_q / t50 / t70 / t90 / CTE（回合）。
    pub quant: [f64; 5],
    /// 瓶颈 β_i（None → 0 占柱位）。
    pub beta: Vec<f64>,
    /// β 类别（目标名）。
    pub beta_labels: Vec<String>,
    /// 调度策略 G_π 三值：不调度 / 旧·全留 / 新·留 c（E_D 差，回合）。
    pub strat: [f64; 3],
    /// 换牌 / 压缩边际（换入 1..n + 压缩；ΔE[D]，回合）。
    pub margin: Vec<f64>,
    /// 边际类别。
    pub margin_labels: Vec<String>,
    /// 起手分布前 8 概率 A_k。
    pub hand: Vec<f64>,
    /// 起手类别「(k₁,k₂,…)」。
    pub hand_labels: Vec<String>,
    /// 检索对比（基线 / 检索两条 S 序列；未启用 = None）。
    pub retrieval: Option<(Vec<f64>, Vec<f64>)>,
    /// 多路线并集 S^any（未启用 = None）。
    pub union: Option<Vec<f64>>,
    /// 效率四值：η_D / η_Z* / 1/(1+C_b) / 1/(1+C_b^phys)。
    pub eff: [f64; 4],
    /// 检索回合 t_s（读数行）。
    pub ts: u32,
    /// 有有效计算结果（false = 图区「暂无数据」）。
    pub ok: bool,
}

impl ChartInputs {
    /// 从 compute 输出提取主口径图数据（旧库 chartDefs 口径）。
    fn build_from_output(out: &kz_core::analysis::ComputeOutput) -> Self {
        let side = out.params.primary;
        let ser = out.series.get(side);
        let kpi = out.kpi.get(side);
        // 旧库 tAt：S 首个 ≥ qv 的回合（1 起）；到尾未达 = Z_D。
        let t_at = |qv: f64| -> f64 {
            ser.s
                .iter()
                .position(|&v| v >= qv)
                .map_or(ser.s.len() as f64, |i| i as f64 + 1.0)
        };
        let margins = out.margins.get(side);
        let strat = out.strategies.get(side);
        let base_ed = strat.new.e_d;
        let mut hand = Vec::new();
        let mut hand_labels = Vec::new();
        for h in out.hands.get(side).iter().take(8) {
            hand.push(h.p);
            hand_labels.push(format!(
                "({})",
                h.k.iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        // 检索：基线与检索序列同长（同 z_d 生成）；钳到公共长（防御）。
        let retrieval = out.retrieval.series.as_ref().and_then(|per| {
            let rs = per.get(side);
            let search = rs.search.as_ref()?;
            let len = rs.baseline.len().min(search.len()).saturating_sub(1);
            Some((rs.baseline[1..=len].to_vec(), search[1..=len].to_vec()))
        });
        let mut margin: Vec<f64> = margins
            .swaps
            .iter()
            .map(|s| s.delta.unwrap_or(0.0))
            .collect();
        let mut margin_labels: Vec<String> = (0..margins.swaps.len())
            .map(|i| format!("换入 {}", i + 1))
            .collect();
        // 压缩恒占一柱（旧库：thin 缺席 → 0）。
        margin.push(margins.thin.map_or(0.0, |t| t.delta));
        margin_labels.push("压缩".to_owned());
        Self {
            s: ser.s.clone(),
            f: ser.f.clone(),
            h: ser.h.clone(),
            r: ser.r.clone(),
            z_d: kpi.z_d,
            e_d: kpi.e_d_completion,
            tstar: out.params.tstar,
            q: out.params.q,
            quant: [
                f64::from(kpi.t_q as u32),
                t_at(0.5),
                t_at(0.7),
                t_at(0.9),
                kpi.cte,
            ],
            beta: margins
                .bottlenecks
                .iter()
                .map(|b| b.beta.unwrap_or(0.0))
                .collect(),
            beta_labels: margins
                .bottlenecks
                .iter()
                .map(|b| {
                    out.targets
                        .get(b.i)
                        .map_or_else(|| format!("目标 {}", b.i + 1), |t| t.label.clone())
                })
                .collect(),
            strat: [strat.none.e_d - base_ed, strat.old.e_d - base_ed, 0.0],
            margin,
            margin_labels,
            hand,
            hand_labels,
            retrieval,
            union: out.routes.as_ref().map(|r| {
                let s = r.series.get(side);
                s.get(1..).unwrap_or(&[]).to_vec()
            }),
            eff: [
                kpi.eta_d,
                kpi.eta_z_star,
                1.0 / (1.0 + kpi.cb),
                1.0 / (1.0 + kpi.cb_phys),
            ],
            ts: out.retrieval.ts.unwrap_or(0),
            ok: true,
        }
    }
}

/// 数据分析页状态：选中 / 折叠 / 参数为页内存态；参数面按卡组落库（T71，产品 81）。
pub struct AnalysisPage {
    /// 左栏选中卡组 id。None = 进页自动选首套（样机首行 `on`）；
    /// 指向已删卡组时同样兜底回首套。T71 起由入口带卡组置位。
    pub selected: Option<String>,
    /// 中栏五节折叠态（true = 展开；默认全开 = 样机形态）。
    pub open: [bool; params::SECTION_N],
    /// 页内跳转请求：空态「从卡组库导入」/ 左栏「选择其他卡组」→ 卡组库。
    pub requested_page: Option<Page>,
    /// A3 引导行展开态（样机「怎么调参数 · 展开」，默认收起）。
    pub guide_open: bool,
    explanation_open: bool,
    /// 面板参数（内存态；变更 800ms 防抖落库——产品 81）。
    pub params: PanelParams,
    /// 目标牌行（节 3）。
    pub targets: Vec<PanelTarget>,
    /// 主口径目标下标（产品 79「点目标牌 → y 和 c 带入该卡」的选中位）。
    pub active_target: Option<usize>,
    /// 路线数（1–6；routes 形状随之同步）。
    pub routes_n: u32,
    /// 「清空导入」门（T71，产品 81 后半 / 82）：置位后整区显示 T67 空态入口
    /// （即使还有卡组）——回到「没导入」形态；重新从卡组库「数据分析」进 = 清门。
    /// 会话级内存态（重启后自然回三栏 + 默认播种）。
    cleared: bool,
    /// 已保存状态签名（None = 无存档 / 刚播种默认——默认不写库，改了才落）。
    last_saved_sig: Option<u64>,
    /// 防抖到点时刻（签名变化时置 now + 0.8s；持续改动后移——白板 touch 同式）。
    save_due: Option<f64>,
    /// 已按哪套卡组播种（切换卡组时重播）。
    seeded_for: Option<String>,
    /// 左栏列表滚动偏移（[`browse::scroll_region`] 自绘滚动）。
    list_scroll: f32,
    /// Some 表示已进入卡组，组内卡表与卡组列表各自保留滚动位置。
    cards_scroll: Option<f32>,
    /// 中栏参数滚动偏移（pub 只读给测试；写入走滚轮）。
    pub params_scroll: f32,
    /// 右栏图表滚动偏移（pub 只读给测试；写入走滚轮）。
    pub charts_scroll: f32,
    // ===== T69：计算 + 图表 =====
    /// 最近一次计算结果（同步；签名变化即重算）。pub 只读给测试 / T70。
    pub result: Option<ComputeResult>,
    /// 已算状态签名（参数 / 目标 / 卡组任一变化 → 重算）。
    result_sig: u64,
    /// 当前图数据（M-16 过渡的终点）。pub 只读给测试 / T70。
    pub cur: ChartInputs,
    /// 过渡起点数据（上一份；到位后保留到下次重算）。
    prev: Option<Box<ChartInputs>>,
    /// 数据代数（重算一次 +1；M-16 进度锚）。
    gen: u64,
    /// t* 过渡起点（上一份结果的回显；竖线 / 交点从它滑到新值）。
    prev_tstar: u32,
    /// 放大中的图下标（None = 两列网格常态；产品 78）。
    pub zoom: Option<usize>,
    /// 最近一次计算耗时 ms（工作线程回包带上；A9 状态行右侧显示）。
    pub last_ms: f32,
    // ===== T70：后台计算 + 取消（产品 80）=====
    /// 计算回包接收端（帧首 [`Self::poll_compute`] 排空）。
    rx: Option<Receiver<ComputeMsg>>,
    /// 任务发送端（首次提交懒起工作线程；None = 线程未启动）。
    tx: Option<Sender<ComputeJob>>,
    /// 在途任务 (任务 id, 签名)。取消 = 置 None → 回包因 id 失配丢弃。
    in_flight: Option<(u64, u64)>,
    /// 任务 id 计数器（每次提交 +1；取消语义的判定锚）。
    job_seq: u64,
    /// 已取消的签名：取消后参数未再变则不自动重发（「取消」为最终意志），
    /// 任一参数再变即失效（新提交会清掉）。
    cancelled_sig: Option<u64>,
}

impl Default for AnalysisPage {
    fn default() -> Self {
        Self {
            selected: None,
            open: [true; params::SECTION_N],
            requested_page: None,
            guide_open: false,
            explanation_open: false,
            params: PanelParams::default(),
            targets: Vec::new(),
            active_target: None,
            routes_n: 1,
            cleared: false,
            last_saved_sig: None,
            save_due: None,
            seeded_for: None,
            list_scroll: 0.0,
            cards_scroll: None,
            params_scroll: 0.0,
            charts_scroll: 0.0,
            result: None,
            result_sig: 0,
            cur: ChartInputs::default(),
            prev: None,
            gen: 0,
            prev_tstar: 0,
            zoom: None,
            last_ms: 0.0,
            rx: None,
            tx: None,
            in_flight: None,
            job_seq: 0,
            cancelled_sig: None,
        }
    }
}

impl AnalysisPage {
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        decks: &[Deck],
        data: &OfficialData,
        diy: &[kz_core::DiyCard],
        media: &mut CardMedia,
        mut store: Option<&mut kz_store::Store>,
    ) {
        // 空态（产品 82）：无卡组，或「清空导入」后回到没导入形态——整区
        // 「从卡组库导入」入口，三栏骨架不出。
        if decks.is_empty() || self.cleared {
            self.show_empty(ui);
            return;
        }
        // 选中兜底：无选中 / 指向不在列表的卡组（被删）→ 首套（样机首行选中语义）。
        let first = decks[0].id.clone();
        let valid = self
            .selected
            .as_deref()
            .is_some_and(|id| decks.iter().any(|d| d.id == id));
        if !valid {
            self.selected = Some(first);
            self.cards_scroll = None;
        }
        // 参数播种 / 恢复：选中卡组变化（含首帧与「数据分析」带卡组进）→
        // 有存档恢复、无存档默认播种 + 目标牌置第一张（产品 75）。
        self.ensure_seeded(decks, data, diy, store.as_deref());
        // 帧首排空计算回包（后台结果在此上屏；界面帧永不等计算——产品 80）。
        self.poll_compute(ui.ctx());
        // 计算接入（产品 75「点卡即算」/ 79「带入并重新计算」——签名 diff
        // 统一触发，提交工作线程）。
        let deck = decks
            .iter()
            .find(|d| self.selected.as_deref() == Some(d.id.as_str()));
        let m_default = deck.map_or(60, |d| u32::from(d.total_count()) + 1);
        // routes 随目标数先同步再取签名（滞后一帧会让签名连跳、重复提交）。
        self.resync_routes();
        let sig = self.compute_sig(m_default);
        self.submit_compute(sig, m_default);
        // 参数落库（产品 81）：签名 ≠ 已存档签名 → 800ms 防抖到点写库。
        if let Some(s) = store.as_deref_mut() {
            self.flush_save(s, ui.ctx().time(), sig);
        }

        self.deck_list_panel(ui, decks, data, diy, store);
        self.params_panel(ui, deck, media);
        self.charts_panel(ui);
        // 本帧新提交了后台任务（提交发生在帧中，帧首的 poll_paint 追不到）：
        // 这里补一次即时重绘，否则渲染循环会当「稳态」睡死、漏掉回包（实测坑，
        // kittest run() 与 egui 按需重绘同理）。
        if self.is_computing() {
            ui.ctx().request_repaint();
        }
    }

    /// 卡组库「数据分析」入口（产品 75，T47 面板按钮接线）：置选中 + 清
    /// 「清空导入」门——进页帧 [`Self::ensure_seeded`] 载存档（无则播种默认），
    /// 目标牌置第一张（= 自动点第一张目标牌），签名 diff 自动出 12 张图。
    pub fn enter_with_deck(&mut self, deck_id: &str) {
        self.selected = Some(deck_id.to_owned());
        self.cards_scroll = Some(0.0);
        self.params_scroll = 0.0;
        self.cleared = false;
        self.zoom = None;
    }

    /// 「清空导入」（产品 81 后半）：删该卡组的参数行（幂等）+ 页面回空态
    /// （[`Self::cleared`] 门 = 整区 T67 空态入口）。内存参数面一并复位 +
    /// 重播种标记清零——重进该卡组（「数据分析」）按已删行重新播种默认；
    /// 「清空」本身不设墓碑（清空后重开 = 重新默认导入，偏差留审见验收文档）。
    fn clear_import(&mut self, store: Option<&mut kz_store::Store>) {
        if let Some(id) = self.selected.clone() {
            if let Some(store) = store {
                let _ = store.analysis_state_delete(&id);
            }
        }
        self.cleared = true;
        self.save_due = None;
        self.last_saved_sig = None;
        self.seeded_for = None;
        self.params = PanelParams::default();
        self.targets.clear();
        self.active_target = None;
        self.routes_n = 1;
        self.zoom = None;
    }

    /// 参数落库（产品 81）：签名 ≠ 已存档签名才计时，800ms 防抖到点整行覆盖；
    /// 写失败重排（离页 / 关窗再 flush 兜底不设——防抖丢失窗口 ≤0.8s，验收文档
    /// 记偏差）。序列化失败视为不可存（不写、不重排）。
    fn flush_save(&mut self, store: &mut kz_store::Store, now: f64, sig: u64) {
        if self.last_saved_sig == Some(sig) {
            self.save_due = None;
            return;
        }
        if self.save_due.is_none() {
            self.save_due = Some(now + SAVE_DEBOUNCE);
            return;
        }
        if now < self.save_due.unwrap_or(now) {
            return;
        }
        let Some(deck_id) = self.selected.clone() else {
            return;
        };
        let json = serde_json::to_string(&SavedState::from_panel(
            &self.params,
            &self.targets,
            self.routes_n,
        ));
        match json {
            Ok(json)
                if store
                    .analysis_state_put(&deck_id, &json, &kz_store::now_iso())
                    .is_ok() =>
            {
                self.last_saved_sig = Some(sig);
                self.save_due = None;
            }
            _ => self.save_due = Some(now + SAVE_DEBOUNCE), // 写失败重排（下轮再试）
        }
    }

    /// 空态（产品 82）：三栏区域整体显示「从卡组库导入」入口。
    /// 文案口径对齐卡组库空态（「还没有卡组」+ 中性说明 + 黑色主按钮）。
    fn show_empty(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(160.0);
                ui.label(egui::RichText::new("还没有卡组").font(style::label_strong()));
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("先导入或新建一套卡组，再来分析。")
                        .font(style::label())
                        .color(style::DIM),
                );
                ui.add_space(24.0);
                let btn = egui::Button::new(
                    egui::RichText::new("从卡组库导入")
                        .font(style::label_strong())
                        .color(style::ON_INK),
                )
                .fill(style::INK)
                .corner_radius(0.0);
                if ui.add_sized([120.0, 28.0], btn).clicked() {
                    self.requested_page = Some(Page::Decks);
                }
            });
        });
    }

    /// 计算签名：影响 compute 输出的全部面板态（参数 + 目标 y/c 序 + 卡组缺省 M）。
    fn compute_sig(&self, deck_m_default: u32) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        deck_m_default.hash(&mut h);
        let p = &self.params;
        // 元组 Hash 实现到 12 元为止——拆两组。
        (
            p.m,
            p.x_s,
            p.h_s,
            p.k,
            p.b,
            p.q.to_bits(),
            p.tstar,
            p.cursor,
            p.t1,
            p.t2,
            p.ts,
            p.j,
        )
            .hash(&mut h);
        (p.retrieval_enabled, p.routes_enabled).hash(&mut h);
        match p.strategy {
            kz_core::Strategy::None => 0u8,
            kz_core::Strategy::Old => 1,
            kz_core::Strategy::New => 2,
        }
        .hash(&mut h);
        match p.primary {
            HandSide::First => 0u8,
            HandSide::Second => 1,
        }
        .hash(&mut h);
        for t in &self.targets {
            t.code.hash(&mut h);
            (t.y, t.c).hash(&mut h);
        }
        p.routes.hash(&mut h);
        h.finish()
    }

    /// 是否有计算在途（A9 状态行「计算中…」+「取消」钮的显示条件；测试直读）。
    pub fn is_computing(&self) -> bool {
        self.in_flight.is_some()
    }

    /// 帧首采纳：排空回包通道，任务 id 与在途一致才落五件套（prev_tstar /
    /// prev / gen+1 / cur / result，M-16 通道零改动）；id 失配（已取消 / 已被
    /// 更新提交顶替）= 静默丢弃。在途期间请求即时重绘让结果一就绪即上屏。
    fn poll_compute(&mut self, ctx: &egui::Context) {
        let mut inbox = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                inbox.push(msg);
            }
        }
        for (id, sig, out, ms) in inbox {
            if self.in_flight.is_some_and(|(fid, _)| fid == id) {
                self.in_flight = None;
                self.adopt(sig, out, ms);
            }
        }
        if self.in_flight.is_some() {
            // 计算在途：请求即时重绘让结果一就绪即上屏（egui 静止零重绘的例外
            // 窗口；kittest run() 只认 delay=0 的即时重绘，用 after 会提前“稳态”
            // 漏采结果——实测坑）。计算完成即停，稳态零重绘语义不变。
            ctx.request_repaint();
        }
    }

    /// 提交重算（签名由 [`Self::show`] 统一算好传入——落库防抖用同一份，避免双算）。
    /// 已算 / 在途同签名 / 取消后未改参数 → 不重发。线程懒起一次、通道不可用
    /// 时退化为同步算（保持旧语义，不 panic）。
    fn submit_compute(&mut self, sig: u64, deck_m_default: u32) {
        if self.result_sig == sig
            || self.in_flight.is_some_and(|(_, s)| s == sig)
            || self.cancelled_sig == Some(sig)
        {
            return;
        }
        self.job_seq += 1;
        let id = self.job_seq;
        if self.tx.is_none() {
            // 懒起唯一工作线程（计算纯函数零共享；页面销毁时通道断开线程自退）。
            let (tx_job, rx_job) = channel();
            let (tx_res, rx_res) = channel();
            if let Ok(_handle) = std::thread::Builder::new()
                .name("analysis-compute".into())
                .spawn(move || compute_worker(rx_job, tx_res))
            {
                self.tx = Some(tx_job);
                self.rx = Some(rx_res);
            }
            // 线程起不来（极端环境）：tx/rx 不落地 → 走下方同步退化路径。
        }
        let mut sent = false;
        if let Some(tx) = self.tx.as_ref() {
            let params = self.to_compute_params(deck_m_default);
            let spec = self.to_deck_spec(deck_m_default);
            sent = tx.send((id, sig, params, spec)).is_ok();
        }
        if sent {
            self.in_flight = Some((id, sig));
            self.cancelled_sig = None;
        } else {
            // 同步退化（T69 语义）：同帧装配 → compute → 采纳。
            let params = self.to_compute_params(deck_m_default);
            let spec = self.to_deck_spec(deck_m_default);
            let t0 = std::time::Instant::now();
            let out = kz_core::analysis::compute(&spec, &params);
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            self.adopt(sig, out, ms);
        }
    }

    /// 采纳回包（M-16 五件套 + 耗时；T69 `sync_compute` 的落账段原样搬来）。
    fn adopt(&mut self, sig: u64, out: ComputeResult, ms: f32) {
        self.last_ms = ms;
        self.result_sig = sig;
        // M-16：现显示数据降为过渡起点；t* 记旧值（竖线滑移起点）。
        self.prev_tstar = self.cur.tstar;
        self.prev = Some(Box::new(std::mem::take(&mut self.cur)));
        self.gen += 1;
        self.cur = match &out {
            Ok(o) => ChartInputs::build_from_output(o),
            Err(_) => ChartInputs::default(),
        };
        self.result = Some(out);
    }

    /// 取消在途计算（产品 80「点取消能中断」）。口径 = **任务 id 失配丢弃**：
    /// kz-core compute 是纯 CPU 纯函数，OS 线程无法安全硬杀；取消只清在途标记
    /// ——状态立即回空闲可改参数重发，在途线程跑完自然消亡，回包因 id 失配
    /// 不采纳。引擎级硬中断需改 kz-core 签名（17/17 金样红线），差距留审。
    fn cancel_compute(&mut self) {
        if let Some((_, sig)) = self.in_flight.take() {
            self.cancelled_sig = Some(sig);
        }
    }

    /// M-16 显示帧：十二张图输入（prev→cur 插值）+ t* 显示值（旧→新滑移）。
    /// 进度 = 小档 180ms cubic_out（egui animate 驱动：动画中自动重绘，到位停）。
    /// 减少动效（产品 106）：描线 / 滑移进度直接到位（直接显示终态数据）。
    fn build_disp(&self, ctx: &egui::Context) -> (ChartInputs, f32) {
        let p = if self.gen == 0 || anim::reduce_motion(ctx) {
            1.0
        } else {
            let raw = ctx.animate_value_with_time(
                egui::Id::unique("an_data_gen"),
                self.gen as f32,
                style::MOTION_SMALL.open_dur,
            );
            (style::MOTION_SMALL.open_ease)((raw - (self.gen as f32 - 1.0)).clamp(0.0, 1.0))
        };
        let t_disp =
            self.prev_tstar as f32 + (self.params.tstar as f32 - self.prev_tstar as f32) * p;
        (
            charts::lerp_inputs(self.prev.as_deref(), &self.cur, p),
            t_disp,
        )
    }

    /// KPI 概览行值（28 条；映射 = 旧库 analysis.js `kpiRows()` 同口径）。
    /// 无结果 / 无值 → None（调用方落 —）。
    fn kpi_value(&self, i: usize) -> Option<String> {
        let out = self.result.as_ref()?.as_ref().ok()?;
        let side = out.params.primary;
        let k = out.kpi.get(side);
        let ser = out.series.get(side);
        let margins = out.margins.get(side);
        let strat = out.strategies.get(side);
        // S 首个 ≥ qv 的回合（1 起；到尾未达 = Z_D，旧库 tAt 口径）。
        let t_at = |qv: f64| -> u32 {
            ser.s
                .iter()
                .position(|&v| v >= qv)
                .map_or(ser.s.len() as u32, |idx| idx as u32 + 1)
        };
        // h_t*：t* 处风险率（越界钳尾，旧库同口径）。
        let h_tstar = (!ser.h.is_empty()).then(|| {
            let idx = (out.params.tstar as usize)
                .saturating_sub(1)
                .min(ser.h.len() - 1);
            ser.h[idx]
        });
        let peak = ser
            .f
            .iter()
            .enumerate()
            .fold(
                (0usize, 0.0_f64),
                |(bi, bv), (idx, &v)| {
                    if v > bv {
                        (idx, v)
                    } else {
                        (bi, bv)
                    }
                },
            )
            .0
            + 1;
        let best_swap = margins
            .swaps
            .iter()
            .filter_map(|s| s.delta)
            .reduce(f64::max);
        let beta_max = margins
            .bottlenecks
            .iter()
            .filter_map(|b| b.beta)
            .reduce(f64::max);
        let g_old = strat.old.e_d - strat.new.e_d;
        let s = charts::fmt_pct;
        let n = charts::fmt_num;
        let signed = charts::fmt_signed;
        Some(match i {
            0 => s(k.s_tstar),
            1 => s(k.s_cursor),
            2 => n(k.e_d_completion),
            3 => s(k.miss),
            4 => k.t_q.to_string(),
            5 => n(k.cte),
            6 => s(k.s_nat),
            7 => t_at(0.5).to_string(),
            8 => t_at(0.7).to_string(),
            9 => t_at(0.9).to_string(),
            10 => peak.to_string(),
            11 => h_tstar.map(n).unwrap_or_else(|| "—".to_owned()),
            12 => k.z_d.to_string(),
            13 => n(k.eta_d),
            14 => n(k.eta_z_star),
            15 => n(k.cb),
            16 => n(k.cb_phys),
            17 => n(k.e_zphys),
            18 => n(k.e_d),
            19 => n(k.sigma),
            20 => n(k.cv),
            21 => signed(out.delta.e_d),
            22 => best_swap.map(signed).unwrap_or_else(|| "—".to_owned()),
            23 => margins
                .thin
                .map(|t| signed(t.delta))
                .unwrap_or_else(|| "—".to_owned()),
            24 => beta_max.map(s).unwrap_or_else(|| "—".to_owned()),
            25 => signed(g_old),
            26 => s(f64::from(out.y) / f64::from(out.m.max(1))),
            27 => out
                .hands
                .get(side)
                .first()
                .map(|h| s(h.p))
                .unwrap_or_else(|| "—".to_owned()),
            _ => String::new(),
        })
    }

    /// A9 状态行（`.aw-st`）：「已计算 · 先手 S{t*} = …% · 跨度 … 回合」；
    /// 错误 = 灰字提示（compute 的 Result 错误面）。读数取 M-16 显示帧。
    /// T70（产品 80）：计算在途 = 左「计算中…」+ 右「取消」钮（id 失配丢弃
    /// 口径，见 [`AnalysisPage::cancel_compute`]）；空闲 = 右侧耗时
    /// 「{ms} ms」（T69 记的 last_ms 上 UI）。
    fn status_line(&mut self, ui: &mut egui::Ui, disp: &ChartInputs, t_disp: f32) {
        let (rect, resp) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), STATUS_H),
            egui::Sense::hover(),
        );
        let p = ui.painter();
        let cy = rect.center().y;
        let mut x = rect.left();
        let mut info = String::from("状态行");
        if self.is_computing() {
            // 计算中：左「计算中…」，右「取消」钮（点击回空闲，结果丢弃）。
            info.push_str(" 计算中…");
            let g = p.layout_no_wrap("计算中…".to_owned(), style::label_strong(), style::INK);
            p.galley(egui::pos2(x, cy - g.size().y * 0.5), g, style::INK);
            const CANCEL_W: f32 = 56.0;
            const CANCEL_H: f32 = 20.0;
            let brect = egui::Rect::from_min_max(
                egui::pos2(rect.right() - CANCEL_W, cy - CANCEL_H * 0.5),
                egui::pos2(rect.right(), cy + CANCEL_H * 0.5),
            );
            let btn = ui.interact(brect, ui.scope_id().with("an_cancel"), egui::Sense::click());
            p.rect_stroke(
                brect,
                0.0,
                egui::Stroke::new(
                    1.0,
                    if btn.hovered() {
                        style::INK
                    } else {
                        style::LINE
                    },
                ),
                egui::StrokeKind::Inside,
            );
            p.text(
                brect.center(),
                egui::Align2::CENTER_CENTER,
                "取消",
                style::label_strong(),
                if btn.hovered() {
                    style::INK
                } else {
                    style::MUTED
                },
            );
            btn.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, "取消计算")
            });
            if btn.clicked() {
                self.cancel_compute();
                info.push_str(" 已取消");
            }
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, info.clone())
            });
            return;
        }
        match self.result.as_ref() {
            Some(Ok(out)) => {
                let side = match out.params.primary {
                    HandSide::First => "先手",
                    HandSide::Second => "后手",
                };
                let sv = charts::fmt_pct(charts::interp_at(&disp.s, t_disp));
                let ev = charts::fmt_num(disp.e_d);
                let segs: [(String, egui::FontId, egui::Color32); 3] = [
                    ("已计算 · ".to_owned(), style::label(), style::DIM),
                    (
                        format!("{side} S{} = {sv}", self.params.tstar),
                        style::label_strong(),
                        style::INK,
                    ),
                    (format!(" · 跨度 {ev} 回合"), style::label(), style::DIM),
                ];
                for (text, font, color) in segs {
                    let g = p.layout_no_wrap(text.clone(), font, color);
                    let w = g.size().x;
                    p.galley(egui::pos2(x, cy - g.size().y * 0.5), g, color);
                    x += w;
                    info.push(' ');
                    info.push_str(&text);
                }
            }
            Some(Err(e)) => {
                let msg = e.to_string();
                p.text(
                    egui::pos2(x, cy),
                    egui::Align2::LEFT_CENTER,
                    &msg,
                    style::label(),
                    style::DIM,
                );
                info.push(' ');
                info.push_str(&msg);
            }
            None => {}
        }
        // 耗时（产品 80「计算不卡界面」的体感锚：T69 记的 last_ms 上 UI）。
        if self.last_ms > 0.0 {
            let ms = format!(" · {:.1} ms", self.last_ms);
            let g = p.layout_no_wrap(ms.clone(), style::label(), style::DIM);
            p.galley(
                egui::pos2(rect.right() - g.size().x, cy - g.size().y * 0.5),
                g,
                style::DIM,
            );
            info.push_str(" 耗时");
            info.push_str(&ms);
        }
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, info.clone())
        });
    }

    /// 右栏（A9–A11）：状态行 + 十二张两列网格；放大态 = 单图铺满面板。
    fn charts_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            // `.aw-r` padding:20px var(--m) 24px 24px（右 32）。
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 24,
                    right: 32,
                    top: 20,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    let zoom = self.zoom.filter(|i| *i < charts::CHART_DEFS.len());
                    if self.zoom != zoom {
                        self.zoom = zoom;
                    }
                    match zoom {
                        Some(idx) => self.zoom_view(ui, idx),
                        None => self.grid_view(ui),
                    }
                });
        });
    }

    /// 两列网格（A11）：十二张卡（A10）。
    fn grid_view(&mut self, ui: &mut egui::Ui) {
        let (disp, t_disp) = self.build_disp(ui.ctx());
        self.status_line(ui, &disp, t_disp);
        ui.add_space(STATUS_GAP);
        let mut scroll = self.charts_scroll;
        browse::scroll_region(
            ui,
            egui::Id::unique(("scroll", "analysis_charts")),
            &mut scroll,
            false,
            false,
            |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let card_w = (ui.available_width() - GRID_GAP) / 2.0;
                let rows = charts::CHART_DEFS.len().div_ceil(2);
                for r in 0..rows {
                    // 一行两卡：allocate 在默认 top_down 布局里会竖排，
                    // 行内必须显式左到右（decks.rs 网格同式）。
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for c in 0..2 {
                            let i = r * 2 + c;
                            if i >= charts::CHART_DEFS.len() {
                                break;
                            }
                            if c == 1 {
                                ui.add_space(GRID_GAP);
                            }
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::Vec2::new(card_w, charts::CARD_H),
                                egui::Sense::hover(),
                            );
                            let def = &charts::CHART_DEFS[i];
                            let read = charts::chart_read(i, &disp, self.params.tstar);
                            let plus =
                                charts::chart_card(ui, rect, def.title, def.badge, &read, true);
                            // 卡级无障碍名（读屏 / kittest 定位读数；Role::Label 存 value）。
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::accesskit::Role::Label,
                                    true,
                                    format!("图卡 {} {} {read}", def.title, def.badge),
                                )
                            });
                            charts::draw_chart(ui, charts::card_body_rect(rect), i, &disp, t_disp);
                            if plus.is_some_and(|p| p.clicked()) {
                                self.zoom = Some(i);
                            }
                        }
                    });
                    ui.add_space(GRID_GAP);
                }
            },
        );
        self.charts_scroll = scroll;
    }

    /// 放大态（产品 78）：单图铺满图表面板；头行改 t*（NumField）、切先后手
    /// （seg）实时重算（签名 diff 通道），「−」复原。
    fn zoom_view(&mut self, ui: &mut egui::Ui, idx: usize) {
        let (disp, t_disp) = self.build_disp(ui.ctx());
        let def = &charts::CHART_DEFS[idx];
        let read = charts::chart_read(idx, &disp, self.params.tstar);
        // 头区两行（同卡头骨架：标题 + F 徽标 + 读数；右上「−」）。
        let head_h = charts::CARD_TITLE_H + charts::CARD_READ_GAP + charts::CARD_READ_H;
        let (hr, _) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), head_h),
            egui::Sense::hover(),
        );
        let p = ui.painter_at(hr);
        let title_cy = hr.top() + charts::CARD_TITLE_H * 0.5;
        let mx = hr.right() - charts::ZOOM_BTN_W * 0.5;
        {
            let bg = p.layout_no_wrap(def.badge.to_owned(), style::label_xs(), style::DIM);
            let badge_w = bg.size().x;
            let badge_h = bg.size().y;
            p.galley(
                egui::pos2(
                    mx - charts::ZOOM_BTN_W * 0.5 - 6.0 - badge_w,
                    title_cy - badge_h * 0.5,
                ),
                bg,
                style::DIM,
            );
            let tg = crate::widgets::browse::elided(
                ui,
                def.title,
                style::label_strong(),
                style::INK,
                (mx - charts::ZOOM_BTN_W * 0.5 - 6.0 - badge_w - hr.left()).max(40.0),
            );
            p.galley(
                egui::pos2(hr.left(), title_cy - tg.size().y * 0.5),
                tg,
                style::INK,
            );
            let read_cy =
                hr.top() + charts::CARD_TITLE_H + charts::CARD_READ_GAP + charts::CARD_READ_H * 0.5;
            p.text(
                egui::pos2(hr.left(), read_cy),
                egui::Align2::LEFT_CENTER,
                &read,
                style::label_strong(),
                style::INK,
            );
        }
        // 「−」复原（产品 78）。
        let mrect = egui::Rect::from_center_size(
            egui::pos2(mx, title_cy),
            egui::Vec2::new(charts::ZOOM_BTN_W, 16.0),
        );
        let minus = ui.interact(mrect, ui.scope_id().with("an_unzoom"), egui::Sense::click());
        p.text(
            egui::pos2(mx, title_cy),
            egui::Align2::CENTER_CENTER,
            "−",
            style::label_strong(),
            if minus.hovered() {
                style::INK
            } else {
                style::DIM
            },
        );
        minus.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::accesskit::Role::Button,
                true,
                format!("复原 {}", def.title),
            )
        });
        // 控件行：t* + 先手 / 后手（编辑 → 签名 diff → 下帧重算；与中栏同字段）。
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(24.0);
            // NumField 必须钉进定宽格子：滑杆 = available − 簇宽，散在通栏上会把
            // 后面的 seg 挤出面板（egui 溢出扩 ui——T68 坑；格子高 = grid2 CELL_H 同值）。
            ui.allocate_ui_with_layout(
                egui::Vec2::new(220.0, 50.0),
                egui::Layout::top_down(egui::Align::TOP),
                |ui| {
                    num_field::u32_field(
                        ui,
                        "an_zt",
                        "关键回合（t*）",
                        &mut self.params.tstar,
                        1,
                        30,
                    );
                },
            );
            let mut side = match self.params.primary {
                HandSide::First => 0,
                HandSide::Second => 1,
            };
            // seg 钉进 top_down 格子，垂直让位到 NumField 的输入行（探针实测
            // 滑杆行心 y ≈ 格顶 + 62 → 让位 49px）。前缀带「放大」：与中栏
            // 面板的同款 seg（隐藏但节点仍在）区分，kittest 可定位。
            ui.allocate_ui_with_layout(
                egui::Vec2::new(150.0, 78.0),
                egui::Layout::top_down(egui::Align::TOP),
                |ui| {
                    ui.add_space(49.0);
                    params::seg(ui, "放大 先后手", &["先手", "后手"], &mut side);
                },
            );
            self.params.primary = if side == 0 {
                HandSide::First
            } else {
                HandSide::Second
            };
        });
        ui.add_space(8.0);
        // 图区铺满余幅。
        let body = ui.available_rect_before_wrap();
        let (brect, _) = ui.allocate_exact_size(
            egui::Vec2::new(body.width(), body.height()),
            egui::Sense::hover(),
        );
        charts::draw_chart(ui, brect, idx, &disp, t_disp);
        if minus.clicked() {
            self.zoom = None;
        }
    }
}
