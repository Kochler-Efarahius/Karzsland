---
id: 8
date: 2026-12-09
status: superseded
superseded-by: 130
---

# 8 · 移动端预留 kz-ffi 占位

> 一句话用途：曾定预留 kz-ffi（UniFFI）移动桥与 clients/{android,ios} 目录占位，后被 #130 取代（占位 crate 删除）。

## 决定

~~移动端预留 kz-ffi（UniFFI）+ clients/{android,ios} 占位~~

## 理由

**被 #130 取代**：kz-ffi 只有 12 行纯注释、零依赖，占位 crate 没有保护作用；移动端预留说明并入 `clients/INDEX.md`，桥接 crate 等 v2 开工时再立，不提前占位。

## 放弃的方案

eframe 直跑移动端、Tauri Mobile

## 原文（被取代前的表述）

> 一句话用途：预留 kz-ffi（UniFFI）移动桥与 clients/{android,ios} 目录占位。

移动端预留 kz-ffi（UniFFI）+ clients/{android,ios} 占位

理由：用户要求预留位置

放弃的方案：eframe 直跑移动端、Tauri Mobile
