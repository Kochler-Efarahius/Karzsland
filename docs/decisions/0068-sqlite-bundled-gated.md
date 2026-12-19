---
id: 68
date: 2026-12-12
status: accepted
superseded-by:
---

# 68 · rusqlite bundled 门控

> 一句话用途：定 rusqlite bundled 仅桌面（非 android）门控静态引入。

## 决定

**SQLite 引入方式 = rusqlite 0.43 bundled 按 target 门控**：桌面（非 android）bundled 静态携带零系统依赖；android 依赖段无 bundled，走系统自带 libsqlite3——免 NDK C 工具链交叉编译，apk 零增量（合 #67 磁盘占用小）。实测：全量 bundled 在 `cargo check --target aarch64-linux-android` 失败（cc 找不到 clang，本机无 NDK）；门控后通过。边界：`cargo check` 不做最终链接，android 真机构建（M11+ 移动壳）时由 NDK sysroot 提供 libsqlite3.so

## 理由

T24 任务卡验收条款即要求安卓 check 通过（规划 #45 复审通过）；本机无 NDK 实测（T24 验收（`archive/2026-12-19-restructure/acceptance/m03-deck-basics/T24-用户库骨架.md`））

## 放弃的方案

全量 bundled（须装 NDK ~1GB 才能过 check，android apk 再多 ~1MB）、桌面也非 bundled（引入系统 sqlite 依赖，破坏零系统依赖口径）

