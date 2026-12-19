---
id: 123
date: 2026-12-19
status: accepted
superseded-by:
---

# 123 · 代码范围：顺带整理 crate 结构

> 一句话用途：定仓库重构连带做 crate 结构整理 8 项，按 5a–5d 四批推进、每批一次提交。

## 决定

- 本次重构连带做 crate 整理 8 项：删 kz-ffi、依赖版本上提 workspace、pages 单文件模块归位、演示程序移 examples、拆 diy.rs、拆 kz-render、解渲染器反向回调、拆 kz-sw；各项明细见 #130–#133。
- 推进方式 = 5a–5d 四批，每批一次提交 + 全量门禁（fmt / 全量 nextest / clippy / release check+build / 两道文档校验），不过不合入。
- 目标依赖图：kz-core → 无；kz-render → 无（零 egui、零 kz）；kz-store → kz-core；kz-media → egui 纹理池（仅 dev 依赖 kz-render 造夹具）；kz-sw → 不得依赖 kz-app 的任何类型；kz-api → core/store/media/render；kz-app → 全部并持有主循环与 App 构造。

## 理由

只动路径层的话，crate 内 3,000+ 行的巨型文件与「接口层依赖 GUI 纹理池」「底层渲染器反向调用页面」两处层次倒置都会原样留下，重构收益打折；趁引用改写一次做完，回归面（77 张黄金快照 + 3,889 行白板页测试）与全量门禁都在手边，逐批可回退。

## 放弃的方案

- 只动路径层不整理 crate：巨型文件与层次倒置继续留着，事后单独排期成本更高（#99 的 C 轮已挂账未排）。

## 落地情况

5a 四件 = d92734d、2668556、39d6c3a、8386976、55fe15d；5b kz-render = 575ce45；5c diy.rs 拆分 = 5f27a5c；5d 解回调 = b923e93、搬 kz-sw = 16cbf31。
