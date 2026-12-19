---
id: 66
date: 2026-12-12
status: accepted
superseded-by:
---

# 66 · 渲染走 softbuffer 软渲染

> 一句话用途：定渲染走 softbuffer（GDI）+ 自写扫描线光栅化器 A 路线。

## 决定

**渲染后端走软渲染 A 路线**：softbuffer（GDI BitBlt 零驱动）+ 自写扫描线光栅化器（egui tessellation → CPU 光栅 → present），S0 spike 三数字通过（私有 12MB = glow 116MB 的 10% / 首帧 38ms / 41fps 无裁剪有明确优化路径）→ S1 真机迁移（App 解耦 eframe、事件驱动、IME 出口、重心插值）；**S3 复测四数字通过后 sw 为唯一后端、删 glow/eframe 依赖**（需求方预拍板「exe 更小、维护面窄」），feature 门控 `sw` 过渡期保留双后端互不触碰

## 理由

需求方看 S0 三数字拍板「60fps 够用 + 长期内存收益」；100MB 内存目标 glow 路径超额无望

## 放弃的方案

纹理半载 B/C 调优（116MB 仍超标）、wgpu 重启（#17 预留口径，依赖树体积背道而驰）、维持 glow

