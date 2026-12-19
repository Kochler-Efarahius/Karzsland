---
最后核对：2026-12-17（第一册 = T06；第二册 = T32；第三册 = T46；第 4 册 = T52；第 5 册 = T61；第 6 册 = T71；第 7 册 = T81；**第 8 册 = T85**——八册交叉核对见第 8 册尾）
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
| 错误体 | 统一 `{"error":{"code","message"}}`；code ∈ `bad_request` / `not_found` / `data_error` / `forbidden`；第二册增 `rule_rejected` / `unsupported_media_type` / `store_unavailable` / `store_error`（见第二册通用约定） |
| 字段词表 | 与卡牌库 UI 同源中文标签（国家「苏联」、稀有度「金卡」、类别「官方」）；字段名 snake_case，`card_type` 显式命名（不走 jsonl 的 `type`） |
| 数据源 | 只读 `data/`（`official/cards.jsonl` + `relations.jsonl`、`ai-index/hqs.json` + `counts.json`）；`KARZS_DATA_DIR` 可指 |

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

# 接口契约 · 第二册（卡组与设置，T32）

## 通用约定（在第一册之上追加）

| 项 | 约定 |
|---|---|
| 用户库 | `userdata/user.db`（旧名 `用户数据_user` 存在则沿用；`KARZS_USER_DIR` 可改根，与界面同一个文件）。接口只经 kz-store 读写——加卡规则、设置校验、默认名称、软删与界面是**同一份出口**；界面与 serve 同时开着也安全（SQLite WAL + busy_timeout 串行） |
| 没接用户库 | `ApiState.store = None` 的装配下，本册端点一律 `503 store_unavailable`（第一册端点不受影响） |
| 写端点的请求体 | 只收 `Content-Type: application/json`，否则 `415 unsupported_media_type`；请求体里有不认识的字段 = `400`（不静默，同第一册「未知参数值 = 400」）。本接口不带 CORS（跨站预检 `OPTIONS` = 405），JSON 请求体跨站又必先过预检——浏览器里的别的网页改不了数据 |
| 新增错误码 | `rule_rejected`(409) / `unsupported_media_type`(415) / `store_unavailable`(503) / `store_error`(500) |
| 时间 | `created_at` / `updated_at` = ISO8601 UTC，秒级（`2026-12-13T02:50:00Z`） |

## 卡组对象（DeckDto）

卡组**只有一种形状**：列表项 = 详情。

```json
{"id":"d0000…","name":"苏联卡组 1","mode":"official",
 "main_nation":"苏联","ally_nation":"美国","hq_name":null,"cover_card_id":null,
 "highlighted":false,"main_cap":null,"ally_cap":null,"ally_gold_allowed":null,
 "total":3,"cards":[{"card_id":"7Z","count":3}],"violations":[],
 "created_at":"2026-12-13T02:50:00Z","updated_at":"2026-12-13T02:50:00Z"}
```

| 字段 | 说明 |
|---|---|
| `mode` | `official`（DIY 卡组随 M9） |
| `hq_name` | 自定义总部占位名；`null` = 用 `GET /api/v1/meta` 里 `hq_defaults[main_nation]` |
| `cover_card_id` | 自选封面卡；`null` = 界面按卡组序号从主国卡池取 |
| `main_cap` / `ally_cap` / `ally_gold_allowed` | 自定义上限；`null` = 规则默认（主 39 / 盟 12 / 盟国禁金） |
| `total` | 卡表总张数（不含总部占位） |
| `cards` | 卡 id → 张数，按卡 id 排序 |
| `violations` | kz-core `validate_deck` 给出的中文违规说明；空数组 = 合规 |

## 端点

### GET /api/v1/decks（列表）

`{"total":N,"items":[DeckDto…]}`。全部**未删除**卡组；顺序与卡组库界面一致：高亮在前，其余按更新时间新→旧。不分页（卡组数量是个位数到几十）。

### POST /api/v1/decks（新建）

请求 `{"main_nation":"苏联","ally_nation":"美国","name":"我的第一套"}`。

| 字段 | 说明 |
|---|---|
| `main_nation` / `ally_nation` | 必填，中文国名（词表同第一册） |
| `name` | 可省；缺省 = 自动编号「{主国}卡组 N」（与界面新建同一规则）。给了则去掉首尾空白后不能为空 |

→ `201` + DeckDto。
`400 bad_request`：国名不认识 / 「中立」不能当主国或盟国 / 盟国与主国相同 / 名字为空。

接口只校验数据不变量，**不限制主国必须是 5 大国**（界面的新建对话框有限制；规则引擎对任意两国都成立）。**不收紧**（决策 #74，2026-12-13：DIY 会带来全新的主国；界面新建浮层暂限 5 大国，随 M9 放开）。

### GET /api/v1/decks/{id}（详情）

→ `200` + DeckDto；不存在或已删除 = `404`。

### PATCH /api/v1/decks/{id}（改名 / 高亮）

请求 `{"name":"新名字","highlighted":true}`——两个字段都可省，**省了 = 不动**；一个都没给 = `400`。

→ `200` + DeckDto（`updated_at` 刷新）。`400` 名字为空；`404` 不存在或已删除。

### DELETE /api/v1/decks/{id}（软删）

→ `204` 无正文。卡组进回收站（恢复 / 清空随第四册）；不存在或已删除 = `404`。被删卡组的名字**会被**自动编号复用（界面 / 存储 / 接口三处现状一致；回收站恢复时的撞名怎么处理随第四册，需求方 2026-12-13 拍板维持复用，决策 #76）。

### POST /api/v1/decks/{id}/cards（加 1 张卡）

请求 `{"card_id":"…"}` → `200` + DeckDto。走 kz-store `deck_add_card`（kz-core `can_add` 把关）：

- `404 not_found`：卡组或卡不存在；
- `409 rule_rejected`：`message` = 中文原因（不属于主国/盟国/中立、同名上限 N 张、盟国金卡、不可构筑（衍生物/老兵）、主卡/盟国卡已满）。**整次不写库**。

减卡 / 改张数属于编辑器（M4），本册不含。

### GET /api/v1/settings（全部设置）

`{"settings":{键:值,…}}`。kz-core 键表的键都在，库里没写过的给缺省值；库里多出来的键（更新版本的程序写入）原样带出。

键表：T82 起按 kz-core `settings::ALL_KEYS` 全表（19 键）——`export_default` / `confirm_delete_deck` / `confirm_delete_card` / `confirm_delete_board` / `topbar_stats` / `topbar_collapsed` / `precise_input` / `reduce_motion` / `cards_list_form` / `quickbar` / `diy_cap` / `diy_main_cap` / `diy_ally_cap` / `diy_ally_gold` / `serve_enabled` / `font_path` / `window_size` / `shortcuts` / `import_result_popup`（缺省值与含义见 kz-core `settings.rs`；新键零改动即通——列表/单键读写遍历 `ALL_KEYS`，契约测试按键表全量断言）。

### GET /api/v1/settings/{key}（单个设置）

`{"key":"confirm_delete_deck","value":true}`；未知键 = `404`。

### PUT /api/v1/settings/{key}（整键覆盖）

请求 `{"value":false}` → `200` + `{"key":"confirm_delete_deck","value":false}`。
值的形状由 kz-core `validate_value` 把关：不符 = `400`（`message` = 原因）；未知键 = `404`。

接口只写库、不通知界面：界面是否立刻体现，取决于它什么时候读这个键。

## 契约测试

`crates/kz-api/tests/contract.rs` 第二册 9 例（`cargo nextest run -p kz-api` → 21/21）：新建→列表→详情、新建入参拒绝（国名 / 中立 / 盟国 = 主国 / 空名字 / 不认识的字段 / 坏 JSON，且不落库）、改名与高亮置顶、软删后 404 且名号复用、加卡过规则（同名上限 409、国家不符 409、卡不存在 404、不落库）、设置缺省值与读写校验、非 JSON 请求体 415、没接用户库 503、openapi 含新路径。

## curl 实证记录（2026-12-13，KARZS_PORT=8799）

环境：`cargo build -p kz-app --features serve`（调试版）；用户库指向 `%TEMP%\kz-t32-serve*` 隔离目录，**没碰真档**（真档 `user.db` 与 `backups/` 的修改时间在取证前后不变）；取证脚本只留本地。真档上跑 = `KARZS_PORT=8799 karzsland serve`。

```
[serve] 数据就绪：1745 卡 / 403 关系（官方库版本 2026-12）
[serve] 用户库 = %TEMP%\kz-t32-serve\user.db（KARZS_USER_DIR 可改根）
[serve] 监听 http://127.0.0.1:8799/（接口 = /api/v1/*，文档 = /swagger-ui）

$ GET  /api/v1/decks                                   → 200 {"total":0,"items":[]}
$ POST /api/v1/decks {"main_nation":"苏联","ally_nation":"美国"}
                                                       → 201 {"id":"d…","name":"苏联卡组 1","mode":"official","main_nation":"苏联",
                                                              "ally_nation":"美国","hq_name":null,"cover_card_id":null,"highlighted":false,
                                                              "main_cap":null,"ally_cap":null,"ally_gold_allowed":null,"total":0,"cards":[],
                                                              "violations":[],"created_at":"2026-12-12T19:23:30Z","updated_at":"2026-12-12T19:23:30Z"}
$ POST /api/v1/decks {"main_nation":"英国","ally_nation":"日本","name":"英日快攻"}
                                                       → 201 {"name":"英日快攻",…}
$ POST /api/v1/decks {"main_nation":"苏联","ally_nation":"苏联"}
                                                       → 400 {"error":{"code":"bad_request","message":"参数错误：ally_nation 不能与 main_nation 相同"}}
$ POST /api/v1/decks（Content-Type: text/plain）        → 415 {"error":{"code":"unsupported_media_type",…}}
$ curl -H "Host: evil.example.com" -X POST /api/v1/decks
                                                       → 403 {"error":{"code":"forbidden","message":"Host 不在允许列表（127.0.0.1/localhost）"}}（GET 同）
$ curl -X OPTIONS /api/v1/decks（Origin: https://evil.example.com，Access-Control-Request-Method: POST）
                                                       → 405，allow: GET,HEAD,POST，无 CORS 头（跨站预检过不了）
$ PATCH /api/v1/decks/{id} {"name":"主力"}              → 200 {"name":"主力",…}
$ PATCH /api/v1/decks/{英日快攻} {"highlighted":true}    → 200 {"highlighted":true,…}；此后 GET /api/v1/decks 第一项 = 英日快攻
$ PATCH /api/v1/decks/{id} {"highlited":true}           → 400 {"error":{"code":"bad_request","message":"参数错误：请求体不符合接口形状（… unknown field `highlited`, expected `name` or `highlighted` …）"}}
$ POST /api/v1/decks/{id}/cards {"card_id":"war_production"}（连打 5 次）
                                                       → 200 total=1 / 2 / 3 / 4；第 5 次 → 409 {"error":{"code":"rule_rejected","message":"规则拒绝：同名上限 4 张"}}
$ POST /api/v1/decks/{英日快攻}/cards {"card_id":"war_production"}
                                                       → 409 {"error":{"code":"rule_rejected","message":"规则拒绝：不属于主国/盟国/中立"}}
$ POST /api/v1/decks/no_such_deck/cards                → 404 {"error":{"code":"not_found","message":"资源不存在：卡组 no_such_deck"}}
$ POST /api/v1/decks/{id}/cards {"card_id":"no_such_card"} → 404 {"error":{"code":"not_found","message":"资源不存在：卡 no_such_card"}}
$ GET  /api/v1/settings                                → 200 {"settings":{…10 个键，缺省值}}
$ PUT  /api/v1/settings/confirm_delete_deck {"value":false}
                                                       → 200 {"key":"confirm_delete_deck","value":false}
$ PUT  /api/v1/settings/confirm_delete_deck {"value":"yes"}
                                                       → 400 {"error":{"code":"bad_request","message":"参数错误：confirm_delete_deck 必须是 bool"}}
$ GET|PUT /api/v1/settings/no_such_key                 → 404 {"error":{"code":"not_found","message":"资源不存在：设置键 no_such_key"}}
$ DELETE /api/v1/decks/{id}                            → 204（无正文）；再 GET → 404；再 DELETE → 404
$ DELETE「苏联卡组 1」后 POST 苏联/美国                   → 201 "苏联卡组 1"（名号复用）
$ GET  /api/v1/openapi.json                            → paths 含 /api/v1/decks、/decks/{id}、/decks/{id}/cards、/settings、/settings/{key}
请求日志（stdout）：[serve] POST /api/v1/decks → 201（1.2653ms）…
```

取证时踩到的一点：**脚本不能用 fetch 改 Host 头**（Fetch 规范里 `Host` 是禁止脚本设置的头，Node 的 fetch 会悄悄改回真实地址）——那次拿到 201 是因为假 Host 根本没发出去，不是校验失效。验证 Host 校验一律用 `curl -H`。

# 接口契约 · 第三册（导入导出，T46）

> 口径（需求方 2026-12-14 拍板）：单端点 + `format` 参数；导入失败 = `400 import_rejected` + `details` 逐行；
> 导入成功后卡组名用文本里的名称行（导出→导入闭环，决策 #95①/#96）。

## 通用约定（在第二册之上追加）

| 项 | 约定 |
|---|---|
| 导出形状 | 一个端点 `GET /api/v1/decks/{id}/export?format=code\|text\|image`（缺省 `code`）。`code` / `text` 回 JSON `ExportDto`；`image` 直接回 `image/png` 字节（不是 JSON 包装） |
| 导入形状 | 一个端点 `POST /api/v1/decks/import`，`content` 自动识别：纯卡组码（`%%…`）或文本卡表（含 `%%` 行时该行只做表头/兜底补充） |
| 逐行问题 | 失败**不写库**；`{"error":{"code":"import_rejected","message":"导入内容有 N 处问题","details":["第 6 行无法匹配卡：…"]}}`。`details` 只在非空时出现（错误体新增可选字段，向后兼容） |
| 新增错误码 | `import_rejected`(400) / `image_unavailable`(503) |
| 导出排序 | 规范序（决策 #95①）：费用升序 → 卡名 → id；文本按国家分段、段内保持该序。与卡组图/清单默认排序同口径 |
| 图片资源 | 装配了 `ImageAssets`（卡图根 + 国家图标目录 + 字体）才有图片端点；`karzsland serve` 由 bin 传入（`KARZS_ICON_DIR` / `KARZS_FONT_DIR` 可改） |

## ExportDto

```json
{"format":"code","content":"%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;"}
```

| 字段 | 说明 |
|---|---|
| `format` | `code` / `text` |
| `content` | 卡组码（`build_code`，区内大小写不敏感字典序）或文本卡表（`format_text`，首行卡组名） |

## 端点

### POST /api/v1/decks/import（导入）

请求 `{"content":"…"}`（`deny_unknown_fields`；空内容 / 超过 200000 字符 = `400 bad_request`）。

→ `201` + DeckDto（`violations` 非空 = 内容违规但仍允许保存，产品 60 口径）。
`400 import_rejected`：`details` 逐行原因（卡名匹配不到、未知国名、未知 HQ、卡组码坏、缺主/盟国、主 = 盟）。
`503 store_unavailable`：没接用户库。

规则：

- 名称：文本首行名称行（trim 后 1–100 字）就用；没有或超长 → 自动编号「{主国}卡组 N」。
- HQ：只有文本明确写 `HQ:` 才落库；纯卡组码导入保持 `null`（= 跟随主国默认总部）。
- 卡表：`kz-core::parse_text` 的解析结果整表写入（**不过** `can_add`——导入允许违规，违规由 `violations` 报告）。

### GET /api/v1/decks/{id}/export?format=code|text|image（导出）

| format | 成功响应 |
|---|---|
| `code`（缺省） | `200` + `ExportDto{format:"code"}` |
| `text` | `200` + `ExportDto{format:"text"}`（首行 = 卡组名；末行 = 卡组码；单个结尾换行） |
| `image` | `200` + `Content-Type: image/png` + `Content-Disposition: attachment; filename=\"deck.png\"; filename*=UTF-8''<百分号编码>`；4 行 × 10 列 1620×974 |

- `404 not_found`：卡组不存在或已删除；
- `400 bad_request`：`format` 不认识；
- `409 rule_rejected`：码生成失败（脏卡码 / 不可构筑卡）；
- `503 store_unavailable` / `image_unavailable`。

图片渲染在阻塞线程池里跑（`spawn_blocking`），不占接口工作线程；release 实测 ≈230ms/张。
文件名 = `{卡组名}-{YYYY-MM-DD}.png`，日期取 `now_iso()` 的 **UTC** 日期（与 `created_at` 同口径）。

## 契约测试

`crates/kz-api/tests/contract.rs` 第三册 9 例（`cargo nextest run -p kz-api` → **30/30**）：

- 码导入 → 201 / 39 张 / 自动名；再导出码 = **实样逐字节一致**；
- 文本导入 → 名称「宇 宙 苏」/ HQ 布良斯克 / 29 行 39 张；导出文本首行名称、末行码、段内费用升序、回读同卡表；
- 坏文本 → `400 import_rejected` + `details` 含行号，且不落库；
- 空内容 / 超长 → 400；没接用户库 → 503；图片没接资源 → 503 `image_unavailable`；
- 导出不存在卡组 404 / 未知 format 400；
- 图片端点 → `image/png`、PNG 魔数、1620×974、`filename*=UTF-8''`；
- openapi 含 `/decks/import`、`/decks/{id}/export` 与三个新 schema。

## curl 实证记录（2026-12-14，KARZS_PORT=8799）

环境：`cargo build -p kz-app --features serve`（调试版）；`KARZS_USER_DIR=%TEMP%\kz-t46-serve` 隔离目录，
**没碰真档**；产物 PNG 另存 `07-验收/M5-导入导出与卡组图/shots/T46-api-export-宇 宙 苏.png`（本地）。

```
[serve] 数据就绪：1745 卡 / 403 关系（官方库版本 2026-12）
[serve] 监听 http://127.0.0.1:8799/

$ curl -X POST -H "Content-Type: application/json" --data-binary @import.json \
       /api/v1/decks/import
  → 201 {"id":"d000000000000000018f0f1e01ca69d3c0000","name":"宇 宙 苏","mode":"official",
         "main_nation":"苏联","ally_nation":"美国","hq_name":"布良斯克",…,"total":39,"cards":[…29 项…]}

$ curl "/api/v1/decks/{id}/export?format=code"
  → 200 {"format":"code","content":"%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;"}

$ curl -D headers.txt "/api/v1/decks/{id}/export?format=image" -o deck.png
  → 200 bytes=2485336
    content-type: image/png
    content-disposition: attachment; filename="deck.png"; filename*=UTF-8''%E5%AE%87%20%E5%AE%99%20%E8%8B%8F-2026-12-13.png
  → PIL：PNG (1620, 974) RGB
请求日志：[serve] POST /api/v1/decks/import → 201（56ms）
          [serve] GET  /api/v1/decks/{id}/export → 200（53ms，code）
          [serve] GET  /api/v1/decks/{id}/export → 200（7.0s，image；调试构建，release ≈230ms）
```

## 遗留

- `format=image` 的文件名日期 = **UTC**（与 `created_at` 同口径；需求方 2026-12-14 拍板保持，决策 #98）。
- 导入暂不认 `|DIY|` 段里的 DIY 卡（T80 / M9）；现按未知卡码报 `import_rejected`。

---

# 第 4 册 · 卡组库管理（T52，2026-12-15）

## 通用约定（在第三册之上追加）

| 项 | 约定 |
|---|---|
| 与界面同一份逻辑 | 克隆 = kz-store `deck_clone`（T48 面板「克隆」共用）；包导入导出 = kz-store `pack_export` / `pack_import`（T51 界面共用）；软删/恢复/彻底删除 = T50 同一套 store 动作 |
| DIY 判定 | 导出只收官方卡组：`mode != official`（「DIY 卡组」）与内容违规（「含 DIY 卡」，`classify_deck` #91）都跳过并记入 `manifest.skipped` |
| zip 压缩 | Stored（T40「zip 零增量」口径，kz-media 同款 features；依赖树零新增包）。本仓产出的包旧版 Python `zipfile` 可读；旧版 deflate 包反向不兼容（导入报「zip 文件非法」400） |
| 导入备份 | 整包事务落库前自动 `VACUUM INTO` 一份到 `userdata/backups/`（`before-pack-{millis}-{seq}.db`，滚动保留 5 份）；备份失败只记日志不阻断导入，报告中 `backup: null` |
| 新增错误 | 坏 zip / 缺 `decks.json` / 超 200 条 = `400 bad_request`（内文中文）；封面卡不在组内 = `400 bad_request`；`images=true` 未接卡图资源 = `503 image_unavailable` |

## 端点

### POST /api/v1/decks/{id}/clone（克隆）

→ `201` + DeckDto。副本 = 全字段复制 + 新 id + 克隆名序号（「苏联卡组 1 2」，
`next_clone_name` 同款副本编号），`created_at`/`updated_at` = 克隆时刻（排序排最前）。
`404 not_found`：源卡组不存在或已删除。

### PUT /api/v1/decks/{id}/cover（设置封面）

请求 `{"card_id":"…"}`。→ `200` + DeckDto（`cover_card_id` 更新，直接覆盖无确认——#102）。
`400 bad_request`：卡不在该卡组内（封面必须取自组内卡）；`404`：卡组不存在。

### GET /api/v1/decks/stats（卡组库统计）

→ `200`：

```json
{"total":3,"official":3,"diy":0,"highlighted":1,"by_main_nation":{"英国":1,"苏联":2}}
```

口径：`official`/`diy` 按 DeckDto.mode 字面计数（mode=official 但内容违规的卡组计入
official——#91 分类是视图层概念）；`by_main_nation` = 主国中文标签 → 套数。

### GET /api/v1/trash（回收站列表）

→ `200` + `{"total":N,"items":[{"id","kind","name","deleted_at"}…]}`（新→旧；
统一回收站，`kind` ∈ `deck`/`board`/`diy`——T50 卡组 / T61 白板 / T81 DIY 卡
同一张 trash 表分流，恢复/彻底删除按 kind 回各自原表）。

### POST /api/v1/trash/{id}/restore（恢复）

→ `200` + `{"id","name"}`。decks 行回活 + trash 行删除（同事务）。
`404 not_found`：条目不存在（含已恢复/已彻底删除）。

### DELETE /api/v1/trash/{id}（彻底删除）

→ `200` + `{"id","name"}`。decks 行 + trash 行一起删（**不可找回**；二次确认是
界面交互，HTTP 调用方自行确认）。`404` 同上。

### GET /api/v1/packs/export?images=true|false（卡组库 zip 导出）

| 参数 | 行为 |
|---|---|
| 缺省 / `false` | `200` + `application/zip`（manifest.json + decks.json + README.md） |
| `true` | 同上 + `images/*.png`（每官方卡组一张卡组图；未接卡图资源 = `503 image_unavailable`） |
| 其他值 | `400 bad_request` |

`Content-Disposition: attachment; filename="karzsland-decks.zip"`。zip 内容与 T51
界面导出**同一份 store 逻辑**（排序 = 高亮优先、更新新在前）。

### POST /api/v1/packs/import（卡组库 zip 导入）

请求体 = zip 原始字节（`application/zip`；上限 64MB——导入忽略图片，但自产含图包
也要收得进来；超限 413）。只读 `decks.json`（manifest 不硬校验，旧版同口径）。

→ `200`：

```json
{"imported":2,"decks":[{"id","name","card_count"}…],
 "skipped":[{"name","reason"}…],"errors":[{"name","reason"}…],
 "backup":"%LOCALAPPDATA%\\…\\before-pack-….db"}
```

规则：逐条分流（单条失败不中断）——缺码/非对象/`|DIY|` 段/非官方 mode → `skipped`；
坏码/主=盟/规则把关不过（与界面加卡同一出口 `import_cards_into`）→ `errors`；同名
自动改「名称 (2)」（半角括号，库内现存名 + 本次已用名都占位）。**整包一个事务**；
导入前自动备份（见通用约定）。

## 契约测试

`crates/kz-api/tests/contract.rs` 第 4 册 6 例（`cargo nextest run -p kz-api` → **38/38**）：

- clone → 201 + 克隆名序号 + 卡表一致 + 源不存在的 404；
- cover → 200 `cover_card_id` 更新 + 组外卡 400 + 不存在卡组 404；
- trash 流：软删 → 列表有条目 → 恢复回列 → 再删 → 彻底删除 → 不存在 404；
- packs：导出 zip 魔数 + `images=true` 无资源 503 + 未知参数 400 → 同库再导入
  报告 imported=3、同名 (2)/(3)、坏字节 400 统一错误体；
- stats → total/official/diy/highlighted/by_main_nation 计数；
- openapi 含第 4 册 8 路径 + 4 新 schema。

## curl 实证（2026-12-15，契约测试直连 Router 同口径）

第 4 册端点与 T51 zip 闭环由契约测试直打真 Router + 临时用户库取证（1745 卡语料；
zip 导出→导入还原 = 同一测试内闭环断言）。`karzsland serve` 实跑与第三册同流程，
收口批（轮 5）实机清单统一补录。

---

# 第 5 册 · 测评白板（T61，2026-12-16）

## 通用约定（在第 4 册之上追加）

| 项 | 约定 |
|---|---|
| 与界面同一份逻辑 | 增删改查 / 软删进回收站 / 加卡 / 图片落盘 = kz-store `board_insert` / `board_update` / `board_delete` / `board_add_card` / `board_asset_put`（界面标签栏、自动保存、T62「送入白板」同一出口） |
| 软删口径 | `DELETE /boards/{id}` = 软删进回收站（trash 快照 `kind=board`）：**不动**图片文件与 board_assets 行——回收站可恢复，恢复后图片不丢（2026-12-16 修正口径，覆盖 T59 拍板；旧版 `soft_delete` 同样不清文件）。图片目录 `images/<boardId>/` 与登记行只在**彻底删除**（`DELETE /trash/{id}`，第 4 册端点）时清 |
| 回收站并排 | `GET /api/v1/trash` 条目新增 `kind` 字段（`deck` / `board`），两类并排、新→旧；恢复 / 彻底删除端点不变（按 kind 分流，第 4 册形状不变，多一个字段向后兼容） |
| 白板对象 | `BoardDto.data` = kz-core `BoardData` 原样 JSON（`version` 必填 + `objects` 八类对象，内部 tag `kind`）；契约面不锁定内部字段（对象类型随 kz-core 演进，字段名打错在 `data` 内不报 400——与 settings 值同口径） |
| 图片资产 | 请求体 = 图片**原始字节**（照第 4 册 packs raw bytes 先例；上限 6MB = T59 口径，超限 413）；格式 = 内容嗅探（png/jpg/webp，不认扩展名——坑 #70）；sha256 = kz-core 手写实现；板内同内容去重（`new_entry=false` = 已有） |
| 新增错误 | `not_implemented`(501)：保留错误码（能力在无头装配不存在时的通用形态；白板 `format=png` 已放开为 200——决策 #136，当前无端点使用） |

## 白板对象（BoardDto）

```json
{"id":"b0000…","title":"测评白板 1","sort_order":0,"object_count":2,
 "data":{"version":1,"objects":[{"kind":"card","card_id":"7Z","pos":{"x":40,"y":40},
          "size":{"w":220,"h":308},"rotation":15,"color":null}]},
 "created_at":"2026-12-16T02:50:00Z","updated_at":"2026-12-16T02:50:00Z"}
```

| 字段 | 说明 |
|---|---|
| `sort_order` | 标签栏顺序（升序；新建 = 尾接「最后一板 +1」） |
| `object_count` | `data.objects` 长度（速览用） |
| `data` | kz-core `BoardData` 原样（`version` 缺失的数据入库会被拒；对象 `kind` ∈ card/note/link/draw/text/line/shape/image） |

## 端点

### GET /api/v1/boards（列表）

`{"total":N,"items":[BoardDto…]}`。全部**未删除**白板，标签序（sort_order 升序，同序按创建先后）。不分页。

### POST /api/v1/boards（新建）

请求 `{"title":"欧靶 01"}`；`title` 可省——缺省 = 自动编号「测评白板 N」（活动标题里最大号 +1，与界面新建同一规则；给了则去掉首尾空白后不能为空）。
→ `201` + BoardDto（空白画布）。`400 bad_request`：标题空白 / 不认识的字段。

### GET /api/v1/boards/{id}（详情）

→ `200` + BoardDto；不存在或已软删 = `404`。

### PUT /api/v1/boards/{id}（全量保存）

请求 `{"title":"…","data":{…BoardData…}}`（两字段都必填——全量保存语义，界面自动保存同一出口 `board_update`）。
→ `200` + BoardDto（`updated_at` 刷新）。`400`：标题空白 / `data.version` 缺失等形状不符；`404`：不存在或已软删。

### DELETE /api/v1/boards/{id}（软删）

→ `204` 无正文。白板进回收站（`kind=board`；恢复 / 彻底删除走第 4 册 `/trash` 端点）；不存在或已删 = `404`。**软删不动图片文件与 board_assets 行**（见通用约定）。

### POST /api/v1/boards/{id}/cards（加 1 张卡）

请求 `{"card_id":"…","pos":{"x":120.5,"y":80.25},"rotation":15}`。`pos` / `rotation` 可省（缺省原点 / 0 度）。
→ `200` + BoardDto。卡对象落板默认 = 旧版 `scaleToWidth(220)` + 1:1.4 卡面比（220×308）、无描边。

- `404 not_found`：白板或卡不存在；
- `409 rule_rejected`：**同一块板同一张卡不重复**（产品 66，T62「送入白板」同一出口 `board_add_card`，message 内文「已在这块白板里」）。整次不写库。

### POST /api/v1/boards/{id}/assets（上传图片资产）

请求体 = 图片原始字节（任意 Content-Type；上限 6MB，超限 413）。格式 = 内容嗅探，png/jpg/webp；其余 = `400`（`图片格式不支持或内容损坏`）。
→ `200`：

```json
{"sha256":"<hex>","ext":"png","byte_len":123,"new_entry":true}
```

文件 = `userdata/images/<boardId>/<sha256>.<ext>`（原样字节落盘）；`new_entry=false` = 板内已有同内容（幂等落盘、不重复登记行，旧版 `upload_asset` 去重同口径）。`404`：白板不存在。

### GET /api/v1/boards/{id}/export?format=json|png（导出）

| format | 成功响应 |
|---|---|
| `json`（缺省） | `200` + `ExportDto{format:"json", content:"<BoardData JSON>"}`（第 3 册 ExportDto 形状复用） |
| `png` | `200` + `Content-Type: image/png` + `Content-Disposition: attachment; filename="board.png"; filename*=UTF-8''<百分号编码>`（第 3 册口径）。尺寸 = 内容包围盒 + 40px 四周留白（T60 / 产品 72 口径，与实机导出同一份 kz-sw 渲染实现，决策 #136）；文件名 = `{标题}-{YYYY-MM-DD}.png`，日期取 UTC（同第 3 册口径） |

- `400 bad_request`：`format` 不认识（只收 `json` / `png`）；
- `404 not_found`：白板不存在或已软删；
- `409 rule_rejected`：空白板 / 全空对象无可画内容（`message` = 「规则拒绝：白板为空，无法导出」，旧版同文案）；
- `503 image_unavailable`：本装配没接卡图资源（卡图 / 图标 / 字体；与第 3 册卡组图 `format=image` 同口径——`501` 恒拒绝的旧形态随决策 #136 作废）。

缺省给 `json`（缺省给可用格式——第 3 册「缺省 code」同精神）。渲染在阻塞线程池里跑（`spawn_blocking`，第 3 册卡组图先例）；板内卡对象 / 图片对象的纹理装配走 kz-media 纹理池（后台解码等就绪，超时未就绪的对象按灰块口径渲染——与实机纹理未就绪时屏显同语义）。

## 契约测试

`crates/kz-api/tests/contract.rs` 第 5 册 6 例（`cargo nextest run -p kz-api` → **44/44**）：

- CRUD：新建默认标题「测评白板 1」+ 标题递增 + sort_order 尾接、列表=详情同形状、全量保存回读、形状校验（version 缺失 / 空标题 / 未知字段 400）、软删 204 → 404；
- 加卡：缺省落板 220×308、重复加卡 409「已在这块白板里」、卡 / 板不存在 404、未知字段 400；
- 图片资产：1×1 PNG 上传 → sha256/ext/byte_len、文件落盘原样字节、同内容 `new_entry=false` 去重、非图片 400、板不存在 404；
- 回收站：软删白板 + 卡组 → trash 两类 `kind` 并排、软删期图片文件保留、恢复回原处（title / sort_order 不变）、彻底删除 → 图片目录整删、不存在条目 404；
- 导出：缺省 json（content 可解析回 BoardData）、png 无资源 503 `image_unavailable`、png 空白板 409 `rule_rejected`、png 非空板 200（PNG 魔数 + Content-Type + `filename*=UTF-8''`）、未知 format 400、板不存在 404；
- openapi 含第 5 册 5 路径 + 6 新 schema。

## curl 实证（2026-12-16，契约测试直连 Router 同口径）

第 5 册端点由契约测试直打真 Router + 临时用户库取证（1745 卡语料；软删→恢复→彻底删除
的图片文件/目录断言在同一测试内闭环）。`karzsland serve` 实跑与第三册同流程，收口批
（轮 5）实机清单统一补录。

---

# 第 6 册 · 数据分析（T71，2026-12-16）

## 通用约定（在第 5 册之上追加）

| 项 | 约定 |
|---|---|
| 与界面同一份逻辑 | state = kz-store `analysis_state_put` / `analysis_state_get_row` / `analysis_state_delete`（GUI 防抖落库 / 恢复 / 「清空导入」同一张表 `analysis_states`，迁移 v4 建表）；compute 引擎 = kz-core `analysis::compute`（GUI 工作线程同一份纯函数，17 金样红线未触碰） |
| 任务 id + 取消语义 | `POST /analysis/compute` 受理即回 `202 {task_id, status:"running"}`，计算在 `spawn_blocking` 阻塞池跑（第三册卡组图先例；锁内只做查表装配，不持锁算）；**取消 = 标记取消、结果永不采纳**（T70「任务 id 失配丢弃」同语义——纯 CPU 纯函数无法安全硬杀，在途任务跑完自然消亡，回包因状态已取消被丢弃）。已终结的任务取消回其实况（`done` / `failed`），不是错误；未知任务 id = `404` |
| 任务表 | 进程内（不落库、不跨重启）：id 单调递增从 1 起；容量 64，滚动淘汰最早的**已终结**任务（Running 不淘汰）。GUI 与 serve 是两个进程、两张任务表 |
| 存档形状 | `analysis_states.params_json` = `{version:1, params:{…}, targets:[{card_id,y,c}], routes_n}`——**GUI 与 HTTP 写同一份 JSON**：`params` 字段名 = `AnalysisParams`（= kz-core `ComputeParams` 可选面，省略 = 引擎缺省；`strategy` ∈ `none/old/new`、`primary` ∈ `first/second`）；`targets[].card_id` = 卡表键（= `DeckDto.cards[].card_id` 同域，即官方卡 id；存档里 y/c 落补齐后的具体值，不出 null）。GUI 读侧 `serde(default)` 补缺省——HTTP 写的最小存档界面能直接恢复 |
| 校验口径 | `params` 未知键 / 顶层未知字段 / `version` ≠ 1 / `routes_n` ∉ 1–6 / 目标码不在卡表 = `400`（第二册「字段名打错不静默」同纪律）；compute 的空 targets **受理**（引擎 `NoTargets` 落任务 `failed` + 中文原因，与界面空态同链路） |
| 新增错误 | 无新错误码——全部复用既有（`bad_request` / `not_found` / `store_unavailable` / `unsupported_media_type`） |

## 端点

### POST /api/v1/analysis/compute（发起计算）

请求 `{"deck_id":"…","targets":[{"card_id":"…","y":?,"c":?}…],"params":{…可选…}}`。

| 字段 | 说明 |
|---|---|
| `deck_id` | 必填；不存在或已删除 = `404` |
| `targets` | 每项 `card_id` 必须在卡组卡表里（否则 `400`）；`y` 缺省 = 卡组内张数、`c` 缺省 1（与界面播种同口径；引擎按 [1,y] 钳 c 并写 warnings） |
| `params` | 可省 = 全缺省；字段见上表存档形状；`m` 缺省 = 卡表张数 + 总部 1（totalWithHq） |

→ `202` + `{"task_id":1,"status":"running"}`。

### GET /api/v1/analysis/tasks/{task_id}（轮询）

→ `200`：

```json
{"task_id":1,"status":"done","elapsed_ms":12.5,"result":{…}}
```

| status | 附加字段 |
|---|---|
| `running` | —（结果未出） |
| `done` | `elapsed_ms`（工作线程计时）+ `result`（compute 全量输出，见下） |
| `failed` | `error`（引擎拒算中文原因，如「请先点选目标卡牌」） |
| `cancelled` | —（**永无** `result`——取消语义的契约面） |

`result` 键集（旧库 Python 返回 dict 的 snake_case 口径）：`m` / `y` / `targets[{label,y,c}]` / `params`（钳制回显，键同请求）/ `kpi.{first,second}`（22 键：`t_c,z_d,e_d,e_d_completion,sigma,cv,e_zs,e_zphys,eta_d,eta_z,eta_z_star,cb,cb_phys,t_q,cte,s_tstar,r_tstar,window_prob,miss,s_nat,s_cursor,r_cursor`）/ `series.{first,second}.{t,s,f,h,r,l}` / `strategies.{first,second}.{none,old,new}.{e_d,s_tstar}` / `hands.{first,second}[{k,p}]` / `delta.{e_d,s_tstar}` / `margins.{first,second}.{swaps,thin,bottlenecks}` / `retrieval.{enabled,ts,j,series}` / `routes`（未启用 = null）/ `warnings[]` / `elapsed_ms`。

### POST /api/v1/analysis/cancel（取消）

请求 `{"task_id":1}` → `200` + `{"task_id":1,"status":"cancelled"|"done"|"failed"}`（取消后实况）。`404`：任务不存在。

### GET|PUT|DELETE /api/v1/analysis/state/{deck_id}（参数存档）

| 端点 | 行为 |
|---|---|
| `GET` | → `200` + `{"deck_id","state":{…存档原样…},"updated_at"}`；无档 / 卡组不存在 = `404` |
| `PUT` | 请求 `{"version":?1,"params":{…},"targets":[?],"routes_n":?}`（version / targets / routes_n 可省；`params` 必填）→ `200` + 同 GET 形状（targets 补齐具体 y/c、整行覆盖） |
| `DELETE` | 「清空导入」同语义：删行，`204` 无正文（**幂等**——无行也算成功）；卡组不存在 = `404` |

## 契约测试

`crates/kz-api/tests/contract.rs` 第 6 册 5 例（`cargo nextest run -p kz-api` → **49/49**）：

- 生命周期：compute → 202 running → 轮询 done（m=卡表+总部 / y 缺省卡表张数 / params 回显 / kpi 概率域 / 双手序列同长 / warnings 恒数组 / routes null）→ 重轮询稳定 → 未知任务 404；
- 输入拒绝：卡组不存在 404、目标不在卡表 400、未知字段 400、strategy 未知值 400、空 targets 受理但任务 failed（引擎中文原因）、非 JSON 415、没接用户库 503、任务表按装配隔离；
- 取消：12 种 y=3 重输入（T70 探针标定 debug ≈3s 窗口，机器太快自动重试 ≤3 次）→ cancel → cancelled → 跨过自然跑完仍是 cancelled、永无 result；已 done 再 cancel 回实况、结果不动；未知任务 404；
- state：PUT/GET 回显一致（version/params/targets/routes_n 全字段）、y 缺省补卡表张数、覆盖写跟随、最小存档缺省、四类形状 400、目标不在卡表 400、DELETE 204 幂等、卡组不存在 404；
- openapi 含第 6 册 4 路径 + 8 新 schema。

## curl 实证（2026-12-16，契约测试直连 Router 同口径）

第 5 册端点由契约测试直打真 Router + 临时用户库取证（1745 卡语料；软删→恢复→彻底删除
的图片文件/目录断言在同一测试内闭环）。`karzsland serve` 实跑与第三册同流程，
收口批（轮 5）实机清单统一补录。

png 导出放开后的实跑补录（2026-12-20，决策 #136：`karzsland serve` 临时 KARZS_USER_DIR +
端口 18799，调试构建）：

```
$ POST /api/v1/boards {}                          → 201（「测评白板 1」）
$ POST /api/v1/boards/{id}/cards {"card_id":"war_production"}
                                                  → 200 object_count=1
$ GET  /api/v1/boards/{id}/export?format=png      → 200 bytes=128304
    content-type: image/png
    content-disposition: attachment; filename="board.png";
                         filename*=UTF-8''%E6%B5%8B%E8%AF%84%E7%99%BD%E6%9D%BF%201-2026-12-19.png
    （前 4 字节 89 50 4E 47 = PNG 魔数；尺寸 = 卡对象 220×308 + 40×2 留白）
$ GET  /api/v1/boards/{id2}/export?format=png     → 409 {"error":{"code":"rule_rejected",
    "message":"规则拒绝：白板为空，无法导出"}}（空白板）
$ GET  …/export?format=svg                        → 400；板不存在 → 404
进程按 PID 清理（netstat 找监听端口 PID → tasklist 核对映像名 → taskkill），临时根整删。
```

# 第 7 册 · DIY(T81,2026-12-17)

## 通用约定(在第 6 册之上追加)

- 卡对象 = kz-core `DiyCardFull` serde 面:camelCase、`type` 显式、版式字段 `flatten`;`version`/`created_at`/`updated_at` 为 store 管理字段,不出契约面。模板对象 = snake_case serde 面(与 GET 同形;zip 包内旧版 camelCase 仅在 import 时换算)。
- 请求体一律 JSON 且 `deny_unknown_fields`;错误体全册统一 `{"error":{code,message}}`。
- 发号码 = 16 位(12 位日期时间 + 4 位 [0-9A-Z]),全库唯一;客户端自带 16 位大写码未被占用时收编,占用回 `409`。

## 端点(12 条)

| 方法 | 路径 | 成功 | 典型错误 |
|---|---|---|---|
| `GET` | `/api/v1/diy/cards?deleted=` | `200`(缺省活动卡;true=仅软删) | 400 / 503 |
| `POST` | `/api/v1/diy/cards` | `201`(自动发号 / client_code 收编) | 400·415 / 409(校验·撞码) |
| `GET` | `/api/v1/diy/cards/{id}` | `200` | 404 |
| `PUT` | `/api/v1/diy/cards/{id}` | `200`(全量覆盖,version+1) | 400(码不一致)/ 404 / 409 / 415 |
| `DELETE` | `/api/v1/diy/cards/{id}` | `204`(软删进回收站) | 404 |
| `GET` | `/api/v1/diy/cards/{id}/versions` | `200`(版本降序带时刻) | 404(从未存在) |
| `POST` | `/api/v1/diy/cards/{id}/revert` | `200`(产生更高版本,历史不删) | 400 / 404 / 415 |
| `GET` | `/api/v1/diy/codes/next` | `200`(16 位预占码) | 409(空间满)/ 503 |
| `GET` | `/api/v1/diy/templates` | `200` | 503 |
| `POST` | `/api/v1/diy/templates` | `200`(upsert;id 空=自动 `t` 前缀) | 400 / 409(名 1–40 字)/ 415 |
| `DELETE` | `/api/v1/diy/templates/{id}` | `204`(行 + 预设图物理删) | 404 |
| `POST` | `/api/v1/diy/import` | `200` + 七字段报告(imported/mapping/reasons/skipped/templatesImported/templateFailures/partial;body = `{"zip_base64}`) | 400(坏 base64/坏 zip)/ 415 / 503 |
| `GET` | `/api/v1/diy/export` | `200` `application/zip` + `Content-Disposition` attachment(schema 3:manifest/cards/templates/nations/keywords/README/images/template-images/icons) | 503 |
| `GET` | `/api/v1/diy/meta` | `200`(国家 11 行 + 词条 15,无库依赖) | — |

**png 导出不设端点**(旧版导出走前端渲染,任务书口径,不挂账)。

## 契约测试

`crates/kz-api/tests/contract.rs` 第 7 册 5 例(`cargo nextest run -p kz-api` → **54/54**):发号→建卡→列表/详情→PUT→版本→回滚→404/409/415 错误体;模板 upsert/删除;zip 导出→base64 导入(含占用改号七字段报告);软删→回收站恢复→purge;openapi 含第 7 册路径与 +15 schema。

## curl 实证(2026-12-17,临时 KARZS_USER_DIR + 8791 端口)

16 步全过:发号→建卡→列表/详情→PUT→版本→回滚→404→模板→zip 导出→base64 导入(占用改号七字段)→软删→回收站恢复→purge 清文件→模板删;结束杀进程 + 临时根整删,真档用户数据目录零触碰(取证 16 步记录在 T81 验收（`plan/tasks/active/m09-diy-editor/t81-api-and-home.md`）)。

---

# 第 8 册 · 运维（T85，2026-12-17）

## 通用约定（在第 7 册之上追加）

| 项 | 约定 |
|---|---|
| 出处 | kz-store `backup` 模块（T83）的接口面——快照 `VACUUM INTO`、满 7 轮换、坏包先拒、恢复前安全副本、图片加性写回，与设置页**同一份出口**；启动安全副本 `safe-*` 不入册（列表不含、不可恢复） |
| 备份目录 | `userdata/backups/`（`KARZS_USER_DIR` 可改根）；没接用户库的装配下本册端点一律 `503 store_unavailable`（同第二册口径） |
| 恢复换库 | restore 在锁内**先关本进程连接**再换文件（`-wal`/`-shm` 清理前置，Windows 句柄纪律），无论成败都重开库放回——kz-app T83「关库 → restore → 重开」同构；失败路径库文件未动 |
| 错误码 | 沿用第二册错误体；本册新增口径：坏备份名 / 备份不存在或损坏 = `400 bad_request`（换库前的拒绝，库不受影响） |
| 时间 | `modified` = ISO8601 UTC 秒级（同第二册时间口径） |

## 端点（4 条）

### GET /api/v1/backups（备份列表）

→ `200`：

```json
{"total":2,"items":[{"name":"manual-20261217-093011.db","kind":"manual",
  "modified":"2026-12-17T09:30:11Z","size":45056,"has_images":true}…]}
```

只认 `daily-`（每日自动）/ `manual-`（手动 / 恢复前安全副本）前缀；坏文件（截断 /
非 SQLite / meta 表打不开）剔除不进列表；按内嵌时间戳新→旧。`size` = 主文件字节数
（不含图片包）；`has_images` = 同名 `.images.zip` 是否在。

### POST /api/v1/backups（手动创建）

体可选：**空正文**（不带正文 / 零字节，Content-Type 不问）= 无字段请求放行；
给了**非空正文**则必须 `application/json` 且形状 = `{}`（`CreateBackupRequest`
无字段，留作扩展）——非 JSON 类型 = `415`，形状不符 = `400`。

→ `201`：

```json
{"created":{"name":"manual-20261217-093011.db","kind":"manual",
  "modified":"2026-12-17T09:30:11Z","size":45056,"has_images":true},
 "removed":["manual-20261216-183045.db"]}
```

创建 = 数据库快照 + 用户图片整目录 zip（白板图 + DIY 插画；`images/` 根不存在 =
仅数据库，打包失败不阻断——库份已落）；**满 [`BACKUP_KEEP`] = 每类 7 份自动轮换**
（从最旧开始删，主文件 + 图片包成对删）。轮换差额在响应 `removed` 里回（接口层不做
「先说明会移除」交互，HTTP 调用方从 `removed` 自行知晓——任务卡 T85 拍板）。
`400` = 坏库备不出快照（现有备份不受影响）。

### POST /api/v1/backups/{name}/restore（恢复）

`name` = 备份主文件名。无请求体。→ `200`：

```json
{"safety":"manual-20261217-093015.db","images_included":true,
 "images_restored":12,"image_error":null}
```

| 字段 | 说明 |
|---|---|
| `safety` | 恢复前自动做的安全副本（manual 类，已入列表）；`null` = 当前库已损坏备不出（恢复是救援路径，不阻断） |
| `images_included` | 该备份是否带图片包 |
| `images_restored` | 加性写回的图片文件数（只覆盖同名 / 新增，不删现有） |
| `image_error` | 图片写回失败原因（库已换成功，不阻断——旧库 maintenance.py:115 口径）；`null` = 无失败 |

`400 bad_request`：名字形态非法 / 备份不存在或已损坏 / 图片包 CRC 坏（全部发生在
换库之前，`user.db` 原样不动）。恢复成功后**同进程连接已重开**：后续 decks /
settings / diy / boards 请求直接读到恢复后的数据，无需重启 serve。

### GET /api/v1/data-info（数据信息）

T84 设置页三信息行的接口面。→ `200`：

```json
{"db_size":45056,"backup_count":2,"latest_backup":"manual-20261217-093011.db",
 "trash_count":1}
```

`db_size` = user.db 主文件字节数（不含 -wal）；`backup_count` = daily + manual 合计
（坏文件已剔除）；`latest_backup` = 最新一份文件名（空目录 = null）；`trash_count` =
回收站条数（卡组 / 白板 / DIY 卡合计，`GET /api/v1/trash` 的 total 同源）。

## decks caps 对齐（T82b 挂账清偿，随本册）

`POST /api/v1/decks`（第二册）请求体扩四字段（全部可省，形状校验 `deny_unknown_fields`
不变）：`mode`（`official` 缺省 / `diy`，其他 = 400）、`main_cap` / `ally_cap`
（0..=40 夹取，旧库 decks.py:321 口径）、`ally_gold_allowed`（bool）。**仅 `diy`
模式生效**：diy = 逐字段存档（缺省存 `null`，kz-core 读侧回落 28/12/禁金，与界面
T82b 同构）；official = 三 caps 恒忽略存 `null`（#30 固定规则，给了也忽略）。
默认名随模式分流：官方「{主国}卡组 N」/ DIY「{主国}DIY卡组 N」（全库全局号，界面
同一套 store 规则）。

## settings 补全（随本册核销）

T82 新键（`topbar_collapsed` / `precise_input` / `reduce_motion` / `cards_list_form` /
`diy_main_cap` / `diy_ally_cap` / `diy_ally_gold` / `confirm_delete_board` /
`import_result_popup` 等）对第二册三端点**零改动即通**（键表遍历自 `ALL_KEYS`），
契约测试 `settings_defaults_then_validated_writes` 按键表全量断言——第二册键表行
已同步（见第二册）。

## trash 补全（随本册核销）

实查结论：第 4 册 trash 三端点**无缺**——store 层 `trash_list` 出全表（T50 卡组 /
T61 白板 / T81 DIY 三类同写一张 trash 表），恢复 / 彻底删除按 kind 分流回原表；
`GET /api/v1/trash` 的 `items[].kind` ∈ `deck`/`board`/`diy` 齐备（契约测试三类各
有软删→列表→恢复流）。处置 = 仅把第二册时期「kind=deck，白板/DIY 随后扩」的旧表述
改为终态（见第 4 册该节）。

## 契约测试

`crates/kz-api/tests/contract.rs` 第 8 册 6 例（全套 `cargo nextest run -p kz-api`
→ **59/59**）：

- `decks_create_mode_and_caps`：diy 带 caps 逐字段读回 + 0..=40 夹取 + DIY 全局默认
  号；diy 缺省 caps = null；官方带 caps 恒 null；坏 mode 400 / 负数 caps 400；
- `backups_flow_list_create_restore`：空列表 → 无正文 / `{}` 创建 201 → 垃圾正文
  400 → 列表新→旧 → data-info 三行 → 改数据（建卡组 + 软删）→ 恢复（safety /
  images 字段断言，恢复后库照常可用、数据回到备份时点、回收站归零）→ 坏名 400 ×2
  （safe- 前缀 / 非 .db）；
- `backups_rotation_keep_seven`：连建 8 份，第 8 份 `removed` 带最旧一份，列表停 7；
- `eighth_book_needs_user_db`：无库装配 503 ×4（第一册不受影响）；
- `openapi_contains_eighth_book`：3 路径 + 6 schema 入 openapi。

## curl 实证（2026-12-17，临时 KARZS_USER_DIR + 临时端口）

八册收口全路由实跑见下方「八册交叉核对」附带的 serve 取证记录（T85 执行报告同源）；
取证全程临时用户根，真档用户数据目录零触碰。

## 八册交叉核对（T85 收口）

`serve.rs::router` 注册路由 vs 本文档章节 vs contract.rs 测试，三面对齐：

| # | 路由 | 册 | 契约节 | 测试 |
|---|---|---|---|---|
| 1 | GET /api/v1/health | 1 | 通用约定 | health_ok |
| 2 | GET /api/v1/meta | 1 | GET /meta | meta_counts_baseline |
| 3 | GET /api/v1/stats | 1 | GET /stats | stats_shapes |
| 4 | GET /api/v1/cards | 1 | GET /cards（列表） | cards_search_t34 等 |
| 5 | GET /api/v1/cards/random | 1 | GET /cards/random | random_* |
| 6 | GET /api/v1/cards/{id} | 1 | GET /cards/{id} | card_detail_with_relations_resolved / card_detail_404_unified_body |
| 7 | GET+POST /api/v1/decks | 2 | GET、POST /decks | decks_create_list_detail_roundtrip、decks_create_rejects_bad_input_without_writing / decks_create_mode_and_caps |
| 8 | POST /api/v1/decks/import | 3 | POST /decks/import | import_code_roundtrips_to_same_code、import_text_keeps_name_hq_and_count、import_rejects_* ×3、import_without_store_is_503 |
| 9 | GET /api/v1/decks/{id}/export | 3 | GET /decks/{id}/export | export_errors_shape、export_image_returns_png（image 挂账口径在案）、export_image_without_assets_is_503 |
| 10 | GET+PATCH+DELETE /api/v1/decks/{id} | 2 | 各端点节 | decks_create_list_detail_roundtrip、decks_patch_renames_and_puts_highlighted_first、decks_delete_is_soft_and_hides_the_row |
| 11 | POST /api/v1/decks/{id}/cards | 2 | POST /decks/{id}/cards | decks_add_card_goes_through_rules |
| 12 | POST /api/v1/decks/{id}/clone | 4 | clone | decks_clone_creates_numbered_copy |
| 13 | PUT /api/v1/decks/{id}/cover | 4 | cover | decks_cover_sets_and_rejects_outside_card |
| 14 | GET /api/v1/decks/stats | 4 | stats | decks_stats_counts_modes_and_nations |
| 15 | GET /api/v1/trash | 4 | trash（T85 改终态表述） | trash_restore_and_purge_flow、boards_trash_flow_restore_and_purge、diy_trash_entry_restore_and_purge_files |
| 16 | POST /api/v1/trash/{id}/restore | 4 | trash restore | 同上（三类型各一例） |
| 17 | DELETE /api/v1/trash/{id} | 4 | trash purge | 同上（三类型各一例） |
| 18 | GET /api/v1/packs/export | 4 | packs export | packs_export_then_import_roundtrip |
| 19 | POST /api/v1/packs/import | 4 | packs import | 同上（导出→导入闭环断言） |
| 20-22 | GET+PUT /api/v1/settings、GET /api/v1/settings/{key} | 2 | settings 三端点 | settings_defaults_then_validated_writes（ALL_KEYS 全量遍历）/ write_endpoints_reject_non_json_bodies |
| 23 | GET+POST /api/v1/boards | 5 | boards 列表 / 新建 | boards_crud_roundtrip |
| 24 | GET+PUT+DELETE /api/v1/boards/{id} | 5 | 各端点节 | 同上 |
| 25 | POST /api/v1/boards/{id}/cards | 5 | 加卡 | boards_add_card_enforces_no_duplicate |
| 26 | POST /api/v1/boards/{id}/assets | 5 | 图片资产 | boards_assets_upload_and_dedup |
| 27 | GET /api/v1/boards/{id}/export | 5 | 导出（png 已放开，决策 #136） | boards_export_json_default_and_errors、boards_export_png_unavailable_is_503、boards_export_png_empty_board_409、boards_export_png_renders_image |
| 28 | POST /api/v1/analysis/compute | 6 | compute | analysis_compute_task_lifecycle、analysis_compute_rejects_bad_input |
| 29 | GET /api/v1/analysis/tasks/{task_id} | 6 | 轮询 | 同上（poll_task 辅助） |
| 30 | POST /api/v1/analysis/cancel | 6 | cancel | analysis_cancel_discards_result |
| 31-33 | GET+PUT+DELETE /api/v1/analysis/state/{deck_id} | 6 | state | analysis_state_roundtrip |
| 34 | GET+POST /api/v1/diy/cards | 7 | diy 卡 | diy_cards_crud_versions_revert_trash |
| 35 | GET+PUT+DELETE /api/v1/diy/cards/{id} | 7 | 各端点节 | 同上 |
| 36 | GET /api/v1/diy/cards/{id}/versions | 7 | versions | 同上 |
| 37 | POST /api/v1/diy/cards/{id}/revert | 7 | revert | 同上 |
| 38 | GET /api/v1/diy/codes/next | 7 | 发号 | diy_next_code_meta_and_templates |
| 39 | GET+POST /api/v1/diy/templates | 7 | 模板 | 同上 |
| 40 | DELETE /api/v1/diy/templates/{id} | 7 | 模板删 | 同上 |
| 41 | POST /api/v1/diy/import | 7 | zip 导入 | diy_export_import_roundtrip_report |
| 42 | GET /api/v1/diy/export | 7 | zip 导出 | 同上 |
| 43 | GET /api/v1/diy/meta | 7 | meta | 同上 |
| 44 | GET+POST /api/v1/backups | 8 | 列表 / 创建 | backups_flow_list_create_restore / backups_rotation_keep_seven |
| 45 | POST /api/v1/backups/{name}/restore | 8 | restore | backups_flow_list_create_restore |
| 46 | GET /api/v1/data-info | 8 | data-info | backups_flow_list_create_restore / eighth_book_needs_user_db |
| — | /api/v1/openapi.json + /swagger-ui | 1 | 通用约定（机器可读文档行） | openapi_and_swagger_served、openapi_covers_second_volume、openapi_has_third_volume_paths、openapi_contains_{fourth..eighth}_book ×5 |

核对结论：注册路由 46 组 / 契约章节全覆盖 / 契约测试 59 例全覆盖，无缺漏（测试名
取代表行，同一流的多个断言并作一格）。
