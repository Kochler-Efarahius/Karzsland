---
id: 50
date: 2026-12-10
status: accepted
superseded-by:
---

# 50 · 视觉取证双通道定档

> 一句话用途：定视觉取证双通道 = kittest headless 快照 + 手动截图取证。

## 决定

**视觉取证双通道**：A = kittest headless 快照（egui_kittest，仅 dev-dependency），开工前核对与 egui 0.38 版本配对；B = 进程内取证钩子（F11 + `KARZS_DEV_SHOT`，debug-only，GetWindowRect + DPI-aware BitBlt + image 编 PNG + meta.json 落 `用户数据_user/dev/shots/`，不引 windows crate）；T94 先行、T95 在 M1 收口后

## 理由

外部 PowerShell 取证链 6 环节案发 5 坑；kittest 三合一；零 HTTP 零网络

## 放弃的方案

kz-api 加 HTTP 端点（违反 #21）、进程内 PrintWindow（坑 #24）、纯外部 UIA

## 修订记录（2026-12-20）

- 被 #127 修订：正文中的 `用户数据_user/dev/shots/` 落点改为现口径——取证产物落 `local/shots/`（不入库），开发机用户数据在 `local/userdata/`；双通道机制本身不变。

