---
id: 1
date: 2026-12-09
status: accepted
superseded-by:
---

# 1 · GUI = egui 全 Rust 原生

> 一句话用途：定 GUI 技术栈 = egui/eframe 纯 Rust 原生，不用 Web 壳。

## 决定

UI 用 egui 全 Rust 原生（eframe）

## 理由

启动最快、内存最省、单一 cargo 构建链

## 放弃的方案

Leptos WASM（WebView2 内存 120–200MB）、Tauri、浏览器形态、Edge 方案

