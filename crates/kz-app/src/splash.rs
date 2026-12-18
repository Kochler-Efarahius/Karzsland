//! T100：主线程等待库、创建首帧期间，独立线程负责慢启动提示。
use crate::{app, style, sw};
use std::{
    ptr::{null, null_mut},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    Graphics::Gdi::{CreateBitmap, DeleteObject, UpdateWindow},
    System::{
        SystemInformation::GetSystemTimeAsFileTime,
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
    UI::WindowsAndMessaging::*,
};

pub fn process_start() -> Instant {
    fn ticks(t: FILETIME) -> u64 {
        u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
    }
    let [mut created, mut exit, mut kernel, mut user, mut now] = [FILETIME::default(); 5];
    // SAFETY: 伪句柄无需关闭，时间结构均由本线程独占。
    unsafe {
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        ) == 0
        {
            return Instant::now();
        }
        GetSystemTimeAsFileTime(&mut now);
    }
    let t = Instant::now();
    t.checked_sub(Duration::from_nanos(
        ticks(now)
            .saturating_sub(ticks(created))
            .saturating_mul(100),
    ))
    .unwrap_or(t)
}

const LIMIT: Duration = Duration::from_millis(300);
static STAGE: Mutex<Option<&str>> = Mutex::new(Some("正在加载卡牌"));
static SIGNAL: Condvar = Condvar::new();

pub fn stage(text: &'static str) {
    if let Ok(mut state) = STAGE.lock() {
        if state.is_some() {
            *state = Some(text);
            SIGNAL.notify_one();
        }
    }
}

pub fn finish() {
    if let Ok(mut state) = STAGE.lock() {
        *state = None;
        SIGNAL.notify_one();
    }
}

pub struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        finish();
    }
}

pub fn watch(start: Instant) -> Guard {
    std::thread::spawn(move || {
        let Ok(state) = STAGE.lock() else { return };
        let Ok((state, _)) = SIGNAL.wait_timeout_while(
            state,
            (LIMIT + Duration::from_nanos(1)).saturating_sub(start.elapsed()),
            |s| s.is_some(),
        ) else {
            return;
        };
        if !due(start.elapsed(), state.is_none()) {
            return;
        }
        drop(state);
        show(start);
    });
    Guard
}

fn due(elapsed: Duration, ready: bool) -> bool {
    elapsed > LIMIT && !ready
}

const W: i32 = 640;
const H: i32 = 512;
fn paint(text: &str) -> Vec<u8> {
    let ctx = egui::Context::default();
    style::install(&ctx, app::dev_fonts());
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(W as f32, H as f32),
        )),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(220.);
                ui.label(egui::RichText::new("Karzsland").font(style::brand()));
                ui.add_space(24.);
                ui.label(
                    egui::RichText::new(text)
                        .font(style::label())
                        .color(style::MUTED),
                );
            });
        });
    });
    let prims = ctx.tessellate(out.shapes, 1.);
    let mut rgba = sw::rasterize_prims_rgba(
        &sw::TexMap::new(),
        out.textures_delta,
        prims,
        W as u32,
        H as u32,
        1.,
    );
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 0;
    }
    rgba
}

fn show(start: Instant) {
    // SAFETY: 只在本线程创建和销毁静态位图窗口，位图替换或窗口销毁后释放。
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            windows_sys::w!("STATIC"),
            null(),
            WS_POPUP | 14,
            (GetSystemMetrics(SM_CXSCREEN) - W) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - H) / 2,
            W,
            H,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut last = None;
        let mut bitmap = null_mut();
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let Ok(state) = STAGE.lock() else { break };
            let Some(text) = *state else { break };
            if Some(text) == last {
                let _wait = SIGNAL.wait_timeout(state, Duration::from_millis(16));
                continue;
            }
            drop(state);
            let pixels = paint(text);
            let Ok(state) = STAGE.lock() else { break };
            if !due(start.elapsed(), state.is_none()) {
                break;
            }
            if *state != Some(text) {
                continue;
            }
            let next = CreateBitmap(W, H, 1, 32, pixels.as_ptr().cast());
            if next.is_null() {
                break;
            }
            SendMessageW(hwnd, STM_SETIMAGE, IMAGE_BITMAP as usize, next as isize);
            if last.is_none() {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
                tracing::info!(
                    elapsed_ms = start.elapsed().as_millis() as u64,
                    "启动页首次提交"
                );
            } else {
                DeleteObject(bitmap);
            }
            last = Some(text);
            bitmap = next;
        }
        DestroyWindow(hwnd);
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threshold_and_ready_race() {
        for (ms, visible) in [(299, false), (300, false), (301, true)] {
            assert_eq!(due(Duration::from_millis(ms), false), visible);
            assert!(!due(Duration::from_millis(ms), true));
        }
    }
    #[test]
    fn offline_splash_contains_title_and_stage() {
        let frame = paint("正在加载卡牌");
        assert_eq!(frame.len(), (W * H * 4) as usize);
        for rows in [210..252, 252..305] {
            assert!(frame
                .chunks_exact(W as usize * 4)
                .skip(rows.start)
                .take(rows.len())
                .any(|row| row.chunks_exact(4).any(|p| p[0] < 150)));
        }
    }
}
