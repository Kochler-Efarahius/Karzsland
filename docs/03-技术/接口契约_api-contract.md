---
最后核对：2026-12-11（第一册 = T06）
状态：✅ 唯一事实来源（接口演进先改本文档再改代码；契约测试 = crates/kz-api/tests/contract.rs）
---

# 接口契约 · 第一册（基础与卡牌，T06）

## 通用约定

| 项 | 约定 |
|---|---|
| 启动 | `karzsland serve`（需 `cargo build -p kz-app --features serve`，决策 #58①）；**默认 GUI 构建零监听**（决策 #21，netstat 实证 2026-12-11） |
| 端口 | `KARZS_PORT`（默认 8787，与旧库一致）；**只绑 127.0.0.1** |
| Host 校验 | Host 头必须 127.0.0.1 / localhost，否则 403（防 DNS rebinding） |
| 请求体上限 | 8MB |
| 请求日志 | stdout `[serve] GET /path → 200（耗时）` |
| 机器可读文档 | `GET /api/v1/openapi.json`（utoipa 派生，OpenAPI 3.1）；人读 = `GET /swagger-ui/`（离线资产，零外网） |
| 错误体 | 统一 `{"error":{"code","message"}}`；code ∈ `bad_request` / `not_found` / `data_error` / `forbidden` |
| 字段词表 | 与卡牌库 UI 同源中文标签（国家「苏联」、稀有度「金卡」、类别「官方」）；字段名 snake_case，`card_type` 显式命名（不走 jsonl 的 `type`） |
| 数据源 | 只读 `data/`（`官方导出_official/cards.jsonl` + `relations.jsonl`、`AI索引_ai-index/hqs.json` + `counts.json`）；`KARZS_DATA_DIR` 可指 |

## GET /api/v1/health

`{"status":"ok"}` → 200。活性探测。

## GET /api/v1/meta

```json
{"official_version":"2026-12","counts":{"cards":1745,"relations":403,"buildable":1612},
 "hq_defaults":{"苏联":"布良斯克","英国":"亚历山大",…}}
```
`hq_defaults` = 国家 → 默认总部占位名（决策 #30：总部只是占位符，无 HQ 接口）。

## GET /api/v1/stats

`{"by_nation":{…},"by_rarity":{…},"by_pool":{…},"by_cost_bucket":{"0":43,…}}`。
费用桶 = kz-core `cost_bucket`（12+ 并桶；衍生物无费用不计入）。

## GET /api/v1/cards（列表）

| 参数 | 说明 |
|---|---|
| `search` | 卡名/英文名/正文，大小写不敏感 |
| `invert` | `1`/`true` = 反选（整组变排除） |
| `category` | `全部\|单位\|指令\|反制` |
| `branches` | 英文兵种类型，逗号分隔（组内 OR，下同） |
| `costs` | 费用桶数字，逗号分隔 |
| `nations` / `rarities` / `series` / `status` / `pools` / `relations` | 各维度所选值，逗号分隔；`pools` ∈ `可构筑\|老兵\|衍生物`；`relations` ∈ `从属\|老兵\|衍生物` |
| `sort` | `cost`（默认）\|`name`\|`release` |
| `limit` / `offset` | 默认 100 / 0；limit 上限 1000（超出截断） |

响应：`{"total":命中总数,"offset":N,"count":本页数,"items":[CardDto…]}`。
**未知参数值 = 400**（不静默）。DIY/混合模式随 M9 接入（机制：`FilterState::matches_entry` 已就绪）。

CardDto 字段：`id, name, official_name, english, nation, cost, action_cost, attack, defense, rarity, card_type, series, category, variant, pool, keywords[], triggers[], effects[], targets[], import_code, text_flat, image_rel, buildable`。

## GET /api/v1/cards/{id}（详情）

`{"card":CardDto,"relations":[{"relation_type":"衍生物","direction":"来源","card":CardDto}…]}`。
`direction` ∈ `来源`（本卡由谁派生）/`去向`（本卡派生出谁）；id 不存在 = 404。

## GET /api/v1/cards/random?n=N

不重复抽 **可构筑** 官方卡（1612 张域），n 默认 1、上限 100。响应 `{"items":[CardDto…]}`。

## curl 实证记录（2026-12-11，KARZS_PORT=8799）

```
$ curl -s :8799/api/v1/health                      → {"status":"ok"} [200]
$ curl -s :8799/api/v1/meta | head -c 400          → {"official_version":"2026-12","counts":{"cards":1745,"relations":403,"buildable":1612},"hq_defaults":{…5 国}}
$ curl -s ":8799/api/v1/cards?search=T-34&limit=2" → {"total":18,"offset":0,"count":2,"items":[{"id":"siberian_transfer",…}]}
$ curl -s :8799/api/v1/cards/v1_flying_bomb        → relations=[("来源","衍生物","reich_research")]
$ curl -s ":8799/api/v1/cards/random?n=2"          → [("panzer_iv_f2",6,true),("40th_cavalry_regiment",3,true)]
$ curl -s :8799/api/v1/cards/nonexistent_id        → {"error":{"code":"not_found","message":"资源不存在：卡 nonexistent_id"}} [404]
$ curl -s ":8799/api/v1/cards?rarities=gold"       → {"error":{"code":"bad_request","message":"参数错误：rarities 未知值「gold」"}} [400]
$ curl -H "Host: evil.example.com" :8799/…         → 403（Host 校验）
$ curl -s :8799/swagger-ui/                        → 200（HTML）；/api/v1/openapi.json → OpenAPI 3.1 文档
```

契约测试 12 例（`cargo nextest run -p kz-api`）：计数基线 1745/403/1612、搜索命中、双维叠加、反选、排序分页不重叠、未知值 400 统一体、详情关系解析、404、随机不重复且全 buildable、openapi/swagger 可达。

## 后续册（随领域里程碑追加）

- 第二册（M3/M6）：卡组 CRUD / 卡组库操作 / 回收站
- 第三册（M7+）：测评白板；M8 数据分析只读端点；M9 DIY 制卡
