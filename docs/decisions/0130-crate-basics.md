---
id: 130
date: 2026-12-19
status: accepted
superseded-by:
---

# 130 · crate 基础项四件

> 一句话用途：定 crate 整理的基础项四件：删 kz-ffi、依赖上提、pages 归位、演示程序移 examples。

## 决定

- 删占位 `kz-ffi`（lib 12 行纯注释、零依赖）：移动端预留说明并入 `clients/INDEX.md`，移动端方向不变，桥接 crate 等开工再立。
- 依赖版本上提 `[workspace.dependencies]`：≥2 个 crate 用到的才上提（serde / serde_json / thiserror / tracing / zip / egui 六项），版本与特性逐字不变；版本基线仍以 #20 为准。
- `pages/` 根下 9 个单文件模块归位成目录模块（`<名>.rs` → `<名>/mod.rs`），模块路径与 `use` 全不变。
- 演示程序 `official_baseline` 移到 `crates/kz-core/examples/`：examples 不进正式产物、不属于 lib，仍在 workspace 构建与门禁内。

## 理由

四件都是低风险的机械整理：删死代码、消除重复版本声明、统一模块形态、给演示程序正确落点；一起定案、分次提交，可以逐件过全量门禁并单独回退。

## 放弃的方案

- 演示程序放 `tools/`：Rust 程序没有构建配置，脱离 workspace 门禁。
- 一次性大提交：无法单独回退、无法定位回归。

## 落地情况

删 kz-ffi = d92734d（锁文件同步 2668556）；examples = 39d6c3a；pages 归位 = 8386976；依赖上提 = 55fe15d；每件全量门禁通过，exe 字节数逐字节相同（12,967,424 B）。
