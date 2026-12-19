---
id: 133
date: 2026-12-20
status: accepted
superseded-by:
---

# 133 · 渲染器 sw 独立成 kz-sw

> 一句话用途：定先解渲染器对页面的反向回调、再把 sw 搬成零 kz 依赖的 kz-sw，附成对交替性能门禁。

## 决定

- 先在 kz-app 内解开渲染器对页面的反向回调：白板导出、关启动页、toast 改由应用层（`kz-app/src/shell/`）在帧后处理做，渲染器只提供纹理表只读访问与帧结果。
- 再把 `sw/` 整体搬成独立 crate `kz-sw`：零 kz 依赖（不依赖 App / pages / widgets / style / state / runtime / splash，编译器守住）；winit 事件循环与 `App` 构造留 `kz-app/src/shell/`；kz-sw 只提供建窗、帧调度、光栅化、统计、内存光栅出口。
- 清屏色、窗口类名、图标由应用层传入。
- HTTP 侧 PNG 导出仍返回 501；渲染器独立后是否放开，未决，另立任务再拍。
- 性能门禁：与重构前基线成对交替实测（新旧探针同时段交替各 ≥3 完整场景），cards / decks / diy 三页 P50 帧间隔与 draw_ms 劣化不超过 5%，不过不合入；P95 / P99 / worst 只作参考。

## 理由

底层渲染器反向调用页面导出函数是层次倒置，此前只能靠评审守；独立成 crate 后由编译器守住边界，软渲染后端可被无头与移动场景单独复用。

## 放弃的方案

- 保持现状：层次倒置留死角，渲染器与页面永远双向耦合。
- sw 下沉 kz-media：#108 已放弃（大动作且 kz-media 要依赖 epaint，理由相同）。
- 直接搬 crate 不先解回调：编译不过（sw 引用 app 内部符号）。
- 只对历史基线数字不做交替实测：单次测量噪声 46–62%，绝对数字对比判不了 5% 门禁。

## 落地情况

解回调 = b923e93（15 文件，sw 零 app 符号）；搬 crate = 16cbf31（23 路径，`kz-sw → {egui, egui-winit, winit, softbuffer, rayon}`）；三方交替五轮六项比值 0.957–1.034 全过。

## 修订记录

- 2026-12-20 · #136：本文「HTTP 侧 PNG 导出仍返回 501；渲染器独立后是否放开，未决」已决——白板离屏渲染链（画布绘制 + 导出编排 + 设计 tokens）下沉 kz-sw 后放开为正式实现；「不依赖任何 kz crate」的边界同步修订为 `kz-sw → {kz-core, kz-media, kz-render, image}`（屏显帧渲染路径仍零 kz 依赖）。状态不变（accepted）。
