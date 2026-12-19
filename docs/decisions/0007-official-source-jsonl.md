---
id: 7
date: 2026-12-09
status: accepted
superseded-by:
---

# 7 · 官方数据 jsonl+卡图唯一事实源

> 一句话用途：定官方数据事实源 = cards.jsonl + 卡图，启动一次性载入内存。

## 决定

官方数据以 cards.jsonl + 卡图为唯一事实源，启动载入内存

## 理由

1745 张几 MB 级，内存检索零压力

## 放弃的方案

沿用 kards.sqlite 只读 SQL 查询

