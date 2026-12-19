---
id: 125
date: 2026-12-19
status: accepted
superseded-by:
---

# 125 · 决策记录升级 ADR 目录

> 一句话用途：定决策记录从单张大表升级为 ADR 目录：一条决策一个文件 + INDEX 通览表。

## 决定

- `docs/decisions/NNNN-slug.md` 一条决策一个文件，`INDEX.md` 是唯一入口（通览表一行一条：编号 / 日期 / 标题 / 状态 / 文件）。
- front matter 四键：`id`（等于文件名编号）、`date`、`status`（accepted / superseded / rejected）、`superseded-by`（仅 superseded 非空，可多个编号）。
- 编号永不复用；废止不删文件，改 `status: superseded` 并填取代者，正文文末加「原文（被取代前的表述）」保留原表述。
- 正文结构固定：一句话用途 → 决定 → 理由 → 放弃的方案；每条必须带「放弃的方案」。
- 引用写法不变：`决策 #N`，裸 `#N` 指决策，已知坑一律写 `坑 #N`（坑编号在 docs/gotchas.md，两套编号区分开）。
- 校验脚本加决策目录断言组（decisions）：编号连续、四键、状态、INDEX 一一对应。

## 理由

170 KB 的单张大表 agent 读一次就占满上下文，且无法给单条决策标状态；一条一文件后每条 1–2 KB，按编号即取即用，INDEX 只做路由。

## 放弃的方案

- 单表加状态列：170 KB 单表超预算，agent 读一次就占满上下文。
- 按里程碑分表：跨里程碑的决策无处安放，编号容易冲突。

## 落地情况

拆分（原表 120 条 + INDEX，决定/理由/放弃方案逐字一致）= 09e6108；decisions 断言组 = 9b38766。
