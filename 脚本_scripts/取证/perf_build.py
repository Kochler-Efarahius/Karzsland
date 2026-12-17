"""P0：在 target 下创建独立源码副本并插入计时探针。正常发布代码不变。"""
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "target" / "perf-probe"
TARGET.mkdir(parents=True, exist_ok=True)
WORK = Path(tempfile.mkdtemp(dir=TARGET, prefix="source-"))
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


inject("main.rs", "let start = Instant::now();", 'kz_app::sw::BENCH_START.set(start).ok();')
inject("main.rs", 'tracing::info!(cards = data.cards.len(), "启动");',
       'println!("DB_READY {}", start.elapsed().as_micros());')
inject("sw/mod.rs", "mod window;", """
pub static BENCH_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
""")
inject("sw/mod.rs", "struct SwApp {", """
    bench_n: usize,
    bench_limit: usize,
    samples: Vec<(u128, u128)>,
""")
inject("sw/mod.rs", "spawn_at: Instant::now(),", """
    bench_n: 0,
    bench_limit: std::env::var("KZ_SAMPLE").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
    samples: Vec::with_capacity(600),
""")
inject("sw/frame.rs", "let mut raw = self.egui_state.take_egui_input(&self.window);", """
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
    if self.app.preheat.is_none() {
        let stamp = BENCH_START.get().expect("test clock").elapsed().as_micros();
        let draw = t0.elapsed().as_micros();
        if self.bench_n == 0 {
            println!("READY {} {} {} {} {}", stamp, self.app.route.current.key(), w, h, ppp);
            let _ = std::io::stdout().flush();
        }
        self.bench_n += 1;
        if self.bench_limit > 0 {
            self.samples.push((stamp, draw));
            if self.bench_n >= self.bench_limit {
                for (end, duration) in &self.samples {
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
subprocess.run(["cargo", "build", "--frozen", "--release", "-p", "kz-app",
                "--target-dir", str(TARGET)], cwd=WORK, check=True)
