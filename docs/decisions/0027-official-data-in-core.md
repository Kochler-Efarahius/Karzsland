---
id: 27
date: 2026-12-09
status: accepted
superseded-by:
---

# 27 · 官方数据解析归属 kz-core

> 一句话用途：定官方数据模型与解析在 kz-core 纯函数，kz-store 只管 IO。

## 决定

**官方数据读取归属**：模型与解析在 kz-core（`load_official_from_reader` 纯函数零 std::fs）；kz-store 只开句柄 + user.db + 副本

## 理由

api-sans-io 规则；golden 测试用 Cursor 免造文件

## 放弃的方案

解析放 store（IO 与解析耦合）

