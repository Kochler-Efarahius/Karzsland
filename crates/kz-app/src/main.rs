//! karzsland · egui 桌面壳（界面沿用旧库「方案 A」实物设计，决策 #34）。
//! 渲染后端 = 软渲染（决策 #66，glow/eframe 已删）：启动时并行加载数据和创建窗口。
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
    // T26：日志先行（决策 #22 删除留痕 + 排错），serve 分流之后装——无头路径不写日志。
    let user_root = kz_app::app::user_root();
    kz_app::logging::init(&user_root.join("logs"));
    std::thread::scope(|scope| {
        let startup = scope.spawn(|| {
            // A6 审计 F2：加载失败不再 expect 崩线程——release 无控制台、panic 不进
            // 日志，双击 exe 即静默退出。改为日志留痕 + rfd 可见报错 + 非零码退出。
            let data = match load_official() {
                Ok(d) => d,
                Err(e) => {
                    tracing::error!(error = %e, "官方数据加载失败");
                    eprintln!("[kz] 官方数据加载失败：{e:#}");
                    let _ = rfd::MessageDialog::new()
                        .set_title("卡兹大陆")
                        .set_level(rfd::MessageLevel::Error)
                        .set_description(format!(
                            "官方数据加载失败：{e:#}\n\n请检查 data/ 目录是否完整，或用 KARZS_DATA_DIR 指定数据目录位置。"
                        ))
                        .show();
                    std::process::exit(1);
                }
            };
            println!(
                "Karzsland 卡兹大陆 v{} — 数据加载 {:?}（{} 卡）",
                env!("CARGO_PKG_VERSION"),
                start.elapsed(),
                data.cards.len()
            );
            // T26 数据安全基线：启动滚动安全副本 ×3 + 坏库自愈（决策 #22）。
            // 开库失败且无副本可救 → 降级 None（卡组功能缺失但界面可用，错误进日志）。
            let report = match kz_store::open_user_db(
                &user_root.join("user.db"),
                &user_root.join("backups"),
            ) {
                Ok(r) => Some(r),
                Err(e) => {
                    tracing::error!(error = %e, "用户库无法打开且无安全副本可恢复");
                    eprintln!("[kz] 用户库无法打开且无安全副本可恢复：{e}");
                    None
                }
            };
            tracing::info!(cards = data.cards.len(), "启动");
            (data, report)
        });
        kz_app::sw::run(start, startup)
    })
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
        // 第二册（T32）起 decks / settings 端点读写用户库——与界面同一个文件。
        let user_dir = kz_app::app::user_root();
        println!(
            "[serve] 数据 = {}（KARZS_DATA_DIR 可改）",
            data_dir.display()
        );
        // 第三册（T46）：卡组图导出资源（国家图标 + 兜底字体目录）由 bin 交给接口层。
        let assets = kz_api::ServeAssets {
            icon_dir: &kz_app::app::icon_dir(),
            font_dir: &kz_app::app::font_dir(),
        };
        match kz_api::run_serve(&data_dir, &user_dir, port, assets) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("[serve] 失败：{e}");
                std::process::exit(1);
            }
        }
    }
    #[cfg(not(feature = "serve"))]
    {
        eprintln!(
            "karzsland serve：本构建未启用 serve——cargo run -p kz-app --features serve -- serve"
        );
        std::process::exit(2);
    }
}
