---
id: 54
date: 2026-12-10
status: accepted
superseded-by:
---

# 54 · 轻量化 = glow + 依赖瘦身

> 一句话用途：定 eframe 换 glow 后端 + kz-media 依赖瘦身轻量化。

## 决定

**产物轻量化：eframe 换 glow + kz-media 依赖瘦身**：eframe default-features=false 只留 accesskit/clipboard/default_fonts/glow；image 只留 jpeg+png；zip 砍全部压缩后端。exe 17.88→8.02MB（-55%）、首帧 816→268ms

## 理由

需求方看实测表拍板「全部落地」；glow 即 #17 预留口径正式启用

## 放弃的方案

保留 wgpu、砍 egui default_fonts（豆腐兜底未做，暂缓）、opt-level z/panic abort（暂缓）、UPX 壳

