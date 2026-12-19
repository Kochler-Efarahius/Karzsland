---
id: 97
date: 2026-12-14
status: accepted
superseded-by:
---

# 97 · T46 导出接口三口径

> 一句话用途：定卡组导出单端点 + format 参数等三项接口口径。

## 决定

**T46 接口三项口径（需求方答复）**：①卡组导出 = **单端点 + `format` 参数**（`GET /api/v1/decks/{id}/export?format=code|text|image`；码/文本回 JSON `ExportDto`，图片直接 `image/png` 字节）；②导入失败 = **`400 import_rejected` + `details[]` 逐行原因**（错误体新增可选字段，不写库）；③导入成功后卡组名 = **文本里的名称行**（trim 后 1–100 字），没有才用「{主国}卡组 N」——导出→导入闭环。

## 理由

需求方 2026-12-14 对 T46 开工前三问的答复；契约第三册与 9 例契约测试已落档（[API 契约](../tech/api-contract.md)）。

## 放弃的方案

三个独立端点（前端要写三处）；导入失败回 200 + `ok:false`（与全站错误体不一致）；导入忽略名称行（导出→导入丢名字，旧版行为）。

