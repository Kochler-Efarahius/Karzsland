---
id: 132
date: 2026-12-20
status: accepted
superseded-by:
---

# 132 · kz-store 的 diy.rs 拆目录模块

> 一句话用途：定 kz-store 的 diy.rs（3,649 行）拆成 crud / files / zip 目录模块，纯搬运零行为变化。

## 决定

- `crates/kz-store/src/diy.rs`（3,649 行，占 crate 六成）拆成 `kz-store/src/diy/`：`crud.rs`（五表 CRUD 与事务）、`files.rs`（文件落盘）、`zip.rs`（zip 导入导出与探测）、`mod.rs`（入口 + 三项共享判定谓词 + 再导出），另有仅测试构建的 `test_support.rs`（共享夹具）。
- 纯搬运：函数体 / 测试体 / 注释逐字保留，对外 `kz_store::diy::…` 路径不变；跨子模块共享的私有项最小提升到 `pub(super)`（生产代码 5 处，测试夹具 4 项同口径）。
- `db.rs` 的迁移与 v5 建表不动。

## 理由

单文件 3,649 行占整个 crate 六成，CRUD、落盘、zip 三类职责混在一起，任何改动都要在巨型文件里定位；拆后各子模块 90–1,900 行、单一职责，可独立导航。

## 放弃的方案

- 不拆：单文件占 crate 六成，后续 DIY 开发全在巨型文件上进行。
- 拆成独立 crate：方法都是 `impl Store`，拆 crate 要重构连接所有权，改动面配不上收益。
- 按测试 / 生产分文件：职责仍混杂，只是把行数换个文件摆。

## 落地情况

5f27a5c：五文件 3,719 行（mod 131 / crud 1,375 / files 264 / zip 1,859 / test_support 90），原文 3,471 个非空行多重集比对全部命中；nextest 702/702、clippy 0、fmt 0，exe 同口径 +2,048 B。
