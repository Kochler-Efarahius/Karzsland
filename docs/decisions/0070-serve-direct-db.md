---
id: 70
date: 2026-12-13
status: accepted
superseded-by:
---

# 70 · 无头接口直读写用户库

> 一句话用途：定无头接口直接读写用户库（接口第二册，serve 自开连接）。

## 决定

**接口第二册（T32）：无头接口直接读写用户库**。①`karzsland serve` 启动时经 kz-store `open_user_db` 自开连接（启动安全副本 / 坏库自愈与界面同一份纪律），`ApiState.store = Arc<Mutex<Store>>`，处理函数在锁内同步读写、不放 await；②9 个端点：卡组列表 / 新建 / 详情 / PATCH 改名·高亮 / DELETE 软删 / 加 1 张卡，设置全量读 / 单键读 / PUT 整键覆盖——**全部走 kz-store 既有出口**（`deck_add_card` / `setting_set` / `deck_next_default_name` / `deck_delete`），接口层不写第二份规则；③请求体只收 `application/json` 且 `deny_unknown_fields`；新增错误码 `rule_rejected`(409) / `unsupported_media_type`(415) / `store_unavailable`(503) / `store_error`(500)；没接用户库的装配下第二册一律 503、第一册不受影响；④卡组库排序规则挪进 kz-core（`sort_for_library`），界面与接口共用。契约以 `接口契约_api-contract.md` 第二册为准。**属任务卡落地，待需求方过目；其中两处口径待拍板**：接口建卡组是否限主国为 5 大国（现不限）、软删卡组的名字是否可被复用（现为复用）

## 理由

架构手册 §2 允许 `kz-api → kz-store`；tech-design §9.4 第 2 册即「decks 增删改查、高亮、软删；settings 读写」；T31 已把加卡收口到唯一出口；plan「每个领域做完时同步补它的 /api/v1 路由和契约测试」

## 放弃的方案

接口只读、卡组写入只能走界面（serve 是无头模式，没有界面可写，第二册无从落地）；接口层自带一套规则校验（与 kz-core 两份规则，必然漂移）；async 数据库层 / 连接池（新依赖，单机毫秒级读写无收益）；全局单例 Store（测试没法隔离出临时用户库）；接口列表自排一份顺序（与界面两份排序规则，久了不一致）

