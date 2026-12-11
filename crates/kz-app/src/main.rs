//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! T95 lib 化后本文件只留进程启动；App 渲染路径在 lib（app.rs），kittest 快照测试跑同一份。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use kz_app::app::{build_app, load_official};

fn main() -> eframe::Result {
    let start = std::time::Instant::now();
    // T06：`karzsland serve` 无头接口（决策 #21/#28/#58①）——永不弹窗，
    // 失败只走 stderr + 退出码，与 GUI 路径零交集。
    if std::env::args().nth(1).as_deref() == Some("serve") {
        serve_or_exit();
    }
    #[cfg(feature = "sw")]
    if std::env::args().nth(1).as_deref() == Some("swtest") {
        let _ = kz_app::sw::run_swtest();
        return Ok(());
    }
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

/// `serve` 子命令（永不返回）。端口 `KARZS_PORT`（默认 8787，与旧库一致）。
#[allow(clippy::needless_return)]
fn serve_or_exit() -> ! {
    #[cfg(feature = "serve")]
    {
        let port: u16 = std::env::var("KARZS_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(8787);
        let data_dir = kz_app::app::data_root();
        println!(
            "[serve] 数据 = {}（KARZS_DATA_DIR 可改）",
            data_dir.display()
        );
        match kz_api::run_serve(&data_dir, port) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("[serve] 失败：{e}");
                std::process::exit(1);
            }
        }
    }
    #[cfg(not(feature = "serve"))]
    {
        eprintln!("karzsland serve：本构建未启用 serve——cargo run -p kz-app --features serve -- serve");
        std::process::exit(2);
    }
}
