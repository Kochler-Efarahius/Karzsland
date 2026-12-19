---
id: 17
date: 2026-12-09
status: superseded
superseded-by: 54
---

# 17 · 渲染后端 = wgpu；glow 后备

> 一句话用途：初版定 wgpu 渲染 + glow 后备，后被 #54 取代。

## 决定

~~渲染后端 = wgpu；glow 仅作后备~~

## 理由

**被 #54 取代**（glow 正式启用；本条为预留口径来源）

## 放弃的方案

直选 glow（后成现实）

## 原文（被取代前的表述）

~~渲染后端 = wgpu（eframe 0.38 默认）；glow 仅作驱动异常后备（一行 feature 切换）~~。理由：cargo info 实查 eframe 0.38 default 已含 wgpu，跟随默认减少配置漂移。放弃的方案：直选 glow（OpenGL 保守路线）。（注：#54 将 glow 正式启用，本条成为「glow 预留口径」的来源；现行见 #54。）
