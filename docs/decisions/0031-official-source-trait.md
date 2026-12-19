---
id: 31
date: 2026-12-09
status: accepted
superseded-by:
---

# 31 · 官方源 trait 预留扩展

> 一句话用途：预留 OfficialSource trait，v1 实现 LocalFiles，未来可换官方 API。

## 决定

**官方 API 预留**：kz-store 定义 `trait OfficialSource`，v1 实现 LocalFiles；未来 = OfficialApi + `karzsland sync` 显式子命令；运行时零外网不破

## 理由

需求方问「官方出 API 能否接上」

## 放弃的方案

运行时后台同步

