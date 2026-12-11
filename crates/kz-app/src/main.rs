//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! 渲染后端 = 软渲染（决策 #66，glow/eframe 已删）：进程启动 → 数据加载 → sw 事件循环。
//! T95 lib 化后 App 渲染路径在 lib（app.rs），kittest 快照测试跑同一份。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use kz_app::app::load_official;
use std::time::Instant;

fn main() -> Result<(), winit::error::EventLoopError> {
    let start = Instant::now();
    // T06：`karzsland serve` 无头接口（决策 #21/#28/#58①）——永不弹窗，
    // 失败只走 stderr + 退出码，与 GUI 路径零交集。
    if std::env::args().nth(1).as_deref() == Some("serve") {
        serve_or_exit();
    }
    let data = load_official().expect("官方数据加载失败：检查 KARZS_DATA_DIR 或 data/ 位置");
    println!(
        "Karzsland 卡兹大陆 v{} — 数据加载 {:?}（{} 卡）",
        env!("CARGO_PKG_VERSION"),
        start.elapsed(),
        data.cards.len()
    );
    kz_app::sw::run(data)
}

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
