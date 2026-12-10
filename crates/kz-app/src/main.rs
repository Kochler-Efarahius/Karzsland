//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! T95 lib 化后本文件只留进程启动；App 渲染路径在 lib（app.rs），kittest 快照测试跑同一份。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use kz_app::app::{build_app, load_official};

fn main() -> eframe::Result {
    let start = std::time::Instant::now();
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
        // with_preheat = true：启动屏全量预热卡图（headless 测试走 false 直进主界面）。
        Box::new(move |cc| Ok(Box::new(build_app(cc, data, true)))),
    )
}

// bin 侧 egui 引用（ViewportBuilder 用）——类型与 lib 侧同版本，直接 re-export 用。
use eframe::egui;
