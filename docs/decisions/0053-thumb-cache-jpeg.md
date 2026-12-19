---
id: 53
date: 2026-12-10
status: accepted
superseded-by:
---

# 53 · 缩略图缓存定 JPEG

> 一句话用途：定缩略图缓存格式 = JPEG（QOI 试验后按实测回退）。

## 决定

**缩略图缓存格式 = JPEG**：QOI 试验（预热持平 / 缓存 190MB vs 34.6MB / 解码 -43%）后按实测回退 JPEG；换格式必须带哨兵校验（坑 #31）；image 0.25 树内自带 QOI 可随时切回

## 理由

需求方看实测表拍板（0.2s 浏览口径本已达标，体积优先）

## 放弃的方案

保留 QOI、turbojpeg、raw/WebP/PNG、debug 口径做性能结论

