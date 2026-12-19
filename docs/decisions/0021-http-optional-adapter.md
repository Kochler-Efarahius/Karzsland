---
id: 21
date: 2026-12-09
status: accepted
superseded-by:
---

# 21 · HTTP 降级为可选适配层

> 一句话用途：定 HTTP 为可选适配器：默认零监听，serve 显式无头才起 axum。

## 决定

**HTTP 降级为可选适配器**：GUI 默认零监听，进程内直调；`karzsland serve` 显式无头才起 axum（端口 KARZS_PORT）；agent 接入首选进程内库调用

## 理由

「尽可能不依赖 127.0.0.1:8787 遗留」

## 放弃的方案

「Web 服务是骨架」架构、GUI 默认内嵌监听

