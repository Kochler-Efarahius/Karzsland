"""P0：在 target 下创建独立源码副本并插入计时探针。正常发布代码不变。"""
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "target" / "perf-probe"
TARGET.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(dir=TARGET, prefix="source-"))
BUILD = TARGET / "build"  # 由 Cargo 创建并管理，源码副本不在此目录内。
for name in ["Cargo.toml", "Cargo.lock"]:
    shutil.copyfile(ROOT / name, WORK / name)
shutil.copytree(ROOT / "crates", WORK / "crates", ignore=shutil.ignore_patterns("tests"))
APP = WORK / "crates" / "kz-app" / "src"


def inject(path, anchor, extra):
    file = APP / path
    text = file.read_text(encoding="utf8")
    if text.count(anchor) != 1:
        raise RuntimeError(f"需更新探针位置 {path} {anchor}")
    file.write_text(text.replace(anchor, anchor + "\n" + extra), encoding="utf8")


# 558b557（M11）把启动日志 tracing::info! 改成多行，原单行锚点失配；锚点取其收尾片段。
inject("main.rs", '"启动"\n            );',
       'println!("DB_READY {}", start.elapsed().as_micros());')
inject("sw/mod.rs", "struct SwApp {", """
    bench_n: usize,
    bench_limit: usize,
    samples: Vec<(u128, u128, [f32; 5])>,
""")
inject("sw/mod.rs", "next_repaint: None,", """
    bench_n: 0,
    bench_limit: std::env::var("KZ_SAMPLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
    samples: Vec::with_capacity(600),
""")
inject("sw/frame.rs", "let mut raw = self.egui_state.take_egui_input(&self.window);", """
    let before = [self.seg.ui, self.seg.tex, self.seg.tess, self.seg.mesh, self.seg.present];
    if self.bench_limit > 0 && self.bench_n > 0 {
        let pos = self.window.inner_size();
        raw.events.push(egui::Event::PointerMoved(egui::pos2(
            pos.width as f32 * 0.5 / self.egui_ctx.pixels_per_point(),
            pos.height as f32 * 0.5 / self.egui_ctx.pixels_per_point())));
        raw.events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, if self.bench_n % 80 < 40 { -32.0 } else { 32.0 }),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Default::default(),
        });
    }
""")
inject("sw/frame.rs", "self.seg.present += seg_t0.elapsed().as_secs_f32() * 1000.0;", """
    {
        let stamp = self.main_start.elapsed().as_micros();
        let draw = t0.elapsed().as_micros();
        if self.bench_n == 0 {
            println!("READY {} {} {} {} {}", stamp, self.app.route.current.key(), w, h, ppp);
            let _ = std::io::stdout().flush();
        }
        self.bench_n += 1;
        if self.bench_limit > 0 {
            let after = [self.seg.ui, self.seg.tex, self.seg.tess, self.seg.mesh, self.seg.present];
            self.samples.push((stamp, draw, std::array::from_fn(|i| after[i] - before[i])));
            if self.bench_n >= self.bench_limit {
                for (end, duration, [ui, tex, tess, mesh, present]) in &self.samples {
                    println!("STAGES {ui:.4} {tex:.4} {tess:.4} {mesh:.4} {present:.4}");
                    println!("FRAME {end} {duration}");
                }
                println!("SUMMARY {} {} {} {} {} {} {}", self.seg.ui, self.seg.tex,
                    self.seg.tess, self.seg.mesh, self.seg.present,
                    self.app.media.grid_len(), self.app.media.icon_len());
                let _ = std::io::stdout().flush();
                self.exit(el);
                return;
            }
            self.window.request_redraw();
        }
    }
""")
# M11 起资源检查要求非 dev 布局的 exe 旁有 assets/——构建成功后复制进探针目录。
ASSETS = ROOT / "crates" / "kz-app" / "assets"
if ASSETS.exists():
    shutil.copytree(ASSETS, BUILD / "release" / "assets", dirs_exist_ok=True)

# Cargo 有时会沿用上一次临时源码目录的指纹。只清理探针目录里的本地包，保留依赖。
if BUILD.exists():
    subprocess.run(["cargo", "clean", "--frozen", "--release", "--target-dir", str(BUILD),
                    "-p", "kz-core", "-p", "kz-store", "-p", "kz-media", "-p", "kz-app"],
                   cwd=WORK, check=True)
subprocess.run(["cargo", "build", "--frozen", "--release", "-p", "kz-app",
                "--target-dir", str(BUILD)], cwd=WORK, check=True)
