---
id: 19
date: 2026-12-09
status: accepted
superseded-by:
---

# 19 · 用户库 = SQLite 整存整取

> 一句话用途：定用户库 = rusqlite bundled SQLite，卡组 cards_json 整存整取。

## 决定

用户库 = SQLite（rusqlite bundled），卡组内容 cards_json 列整存整取；表结构以 tech-design §9.2 全量表为准

## 理由

v1 无跨卡组查询

## 放弃的方案

规范化子表、redb/sled

