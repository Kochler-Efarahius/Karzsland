//! 窗口胶水：#55④ 初始高钳制（外框 ≤ 主屏工作区）+ 工作区查询 + Win32 HWND。

use super::*;

// ── #55④ 窗口初始高钳制（2026-12-13 口径修正）──
// 旧口径「首帧 InnerSize(屏逻辑高 − 40)」的缺陷：−40 只算任务栏没算标题栏/边框装饰，
// 1.25 缩放下外框 862 > 工作区 825.6，底边被任务栏盖 ≈36 逻辑像素（补记六十五真机截图
// 实证，且 release 无窗口句柄可校验）。现口径 = **窗口外框总高 ≤ 主屏工作区**：
// 建窗后、显示前用 winit 真值（outer − inner = 装饰）算目标客户区，无写死余量；
// 非 Windows 不钳（原口径同）。

/// 钳制算术（纯函数供测试）：目标客户区高 = 工作区 − 装饰，宽不动，600 逻辑下限。
pub(super) fn clamp_target_inner_h(
    work_h: u32,
    frame_delta: u32,
    cur_w: u32,
    scale: f64,
) -> (u32, u32) {
    let min_px = (600.0 * scale) as u32;
    let target = work_h.saturating_sub(frame_delta).max(min_px);
    (cur_w.max(1), target)
}

/// 建窗后、显示前调用：外框超工作区才钳高（大屏 900 放得下的常态不动）；
/// 位置一律归位工作区内居中——OS 默认落点可能压任务栏（本机实测底缘超出 32 物理 px）。
pub(super) fn clamp_initial_height(window: &Window) {
    let Some((wl, wt, wr, wb)) = work_area_px() else {
        return;
    };
    let (ww, wh) = ((wr - wl) as u32, (wb - wt) as u32);
    let outer = window.outer_size();
    let inner = window.inner_size();
    let delta = outer.height.saturating_sub(inner.height);
    if outer.height > wh {
        let (w, h) = clamp_target_inner_h(wh, delta, inner.width, window.scale_factor());
        println!(
            "[kz] 窗口初始高钳制：外框 {}px > 工作区 {}px → 客户区 {}px（#55④）",
            outer.height, wh, h
        );
        // winit 0.30：set_inner_size 更名 request_inner_size（窗口线程上同步生效）。
        let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
    }
    // 居中用最终外框尺寸（钳高生效后再读一次）。
    let outer = window.outer_size();
    let x = wl + (ww as i32 - outer.width as i32).max(0) / 2;
    let y = wt + (wh as i32 - outer.height as i32).max(0) / 2;
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}

/// 主屏工作区 rect（SPI_GETWORKAREA，任务栏已扣除，物理像素）。
/// 非 Windows / 调用失败 → None 不钳不挪。
#[cfg(target_os = "windows")]
pub(super) fn work_area_px() -> Option<(i32, i32, i32, i32)> {
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    let mut rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut Rect as *mut core::ffi::c_void,
            0,
        )
    };
    (ok != 0 && rect.bottom > rect.top).then_some((rect.left, rect.top, rect.right, rect.bottom))
}

#[cfg(target_os = "windows")]
const SPI_GETWORKAREA: u32 = 0x0030; // SystemParametersInfoW action

#[cfg(target_os = "windows")]
extern "system" {
    fn SystemParametersInfoW(
        action: u32,
        uiparam: u32,
        pvparam: *mut core::ffi::c_void,
        finit: u32,
    ) -> i32;
}

/// winit Window → Win32 HWND（取证双后端共用，dev-shot 双门编译）。
#[cfg(all(debug_assertions, feature = "dev-shot"))]
pub(super) fn window_hwnd(w: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = w.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
        _ => None,
    }
}

#[cfg(test)]
mod clamp_tests {
    use super::clamp_target_inner_h;

    #[test]
    fn clamps_outer_to_work_area_at_125_percent() {
        // 本机实况：inner 900 逻辑 = 1125 物理，装饰 40 物理，工作区 1032 → 客户区 992。
        let (w, h) = clamp_target_inner_h(1032, 40, 1800, 1.25);
        assert_eq!((w, h), (1800, 992));
    }

    #[test]
    fn saturates_at_min_logical_height() {
        // 极小工作区被装饰吃光余量 → 压到 600 逻辑下限。
        let (_, h) = clamp_target_inner_h(10, 40, 1800, 1.25);
        assert_eq!(h, 750);
    }
}
