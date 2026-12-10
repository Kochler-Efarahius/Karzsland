//! T95 · kittest 快照测试（决策 #50 通道 A）。
//!
//! 基线口径：
//! - 数据 = 官方数据快照（data/，决策 #5 冻结）：更新 data/ 后基线随之更新；
//! - 字体 = dev_fonts 本机思源黑体（KARZS_FONT_DIR 可覆盖）：T08 子集落地后基线一并更新；
//! - 黄金文件入库 = 测试资产（决策 #55②）；diff/new 临时产物 gitignore；
//! - 改布局 → `UPDATE_SNAPSHOTS=true cargo nextest run -p kz-app` 重新生成后逐张过目。
//!
//! 渲染：kittest wgpu renderer（仅测试构建；主渲染器 = glow，#54——快照验的是
//! 布局与内容骨架，不是 glow 产物色彩，两者一致性由 T94 实机取证通道互补核对）。

use std::path::{Path, PathBuf};

use egui_kittest::{kittest::Queryable, Harness, SnapshotOptions};
use kz_app::app::{build_app_with, load_official};
use kz_app::pages::cards::{CardMode, CardView};

/// 快照落点锚死 crate 内（cwd 相对路径会被 workspace 根劫走）。
fn opts() -> SnapshotOptions {
    SnapshotOptions::new()
        .output_path(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots"))
}

/// 1440×900 标准窗（T96 并排核验口径）+ 真数据 + 免预热 + 卡图指向空路径（瓦片全
/// 灰底：headless 下卡图异步加载时序不定会让基线抖动，灰底 = 确定性布局骨架）。
fn harness_1440() -> Harness<'static, kz_app::app::App> {
    let data = load_official().expect("测试加载官方数据失败");
    Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_eframe(move |cc| {
            build_app_with(
                cc,
                data,
                false,
                Some(PathBuf::from(".kittest-no-media")),
            )
        })
}

/// 卡牌库 · 官方网格（默认态）。
#[test]
fn cards_grid_official() {
    let mut h = harness_1440();
    h.run();
    h.snapshot_options("cards_grid_official", &opts());
}

/// 卡牌库 · 官方列表（舒展形式）。
#[test]
fn cards_list_official() {
    let mut h = harness_1440();
    h.state_mut().cards.set_view(CardView::List);
    h.run();
    h.snapshot_options("cards_list_official", &opts());
}

/// 卡牌库 · 混合模式（DIY 数据源 M9 前为空：网格与官方一致，顶栏计数后缀变）。
#[test]
fn cards_grid_mixed() {
    let mut h = harness_1440();
    h.state_mut().cards.set_mode(CardMode::Mixed);
    h.run();
    h.snapshot_options("cards_grid_mixed", &opts());
}

/// 卡牌库 · DIY 模式空态（产品文档 14：空态 + 入口，M9 填充）。
#[test]
fn cards_grid_diy_empty() {
    let mut h = harness_1440();
    h.state_mut().cards.set_mode(CardMode::Diy);
    h.run();
    h.snapshot_options("cards_grid_diy_empty", &opts());
}

/// 侧栏无障碍基线：左筛选栏组题经 accesskit 可达（T95 步骤 3 的断言面）。
/// 组题在树中的形态 = role Label + value 文本（egui label 不带 label 字段，
/// 探树实测 2026-12-10），故按 value 断言。
#[test]
fn sidebar_groups_reachable_by_label() {
    let mut h = harness_1440();
    h.run();
    let values: Vec<String> = h
        .get_all_by_label_contains("")
        .filter_map(|n| n.value())
        .collect();
    for group in ["兵种", "费用", "国家", "稀有度", "套装", "现役状态", "卡池", "关系"] {
        assert!(
            values.iter().any(|v| v.contains(group)),
            "侧栏组题「{group}」在 accesskit 树中不可达——检查组题渲染是否退化为纯 painter 文本"
        );
    }
}
