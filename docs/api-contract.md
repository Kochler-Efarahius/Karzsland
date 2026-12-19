---
最后核对：2026-12-20
状态：✅ 唯一事实来源（接口演进先改契约再改代码；契约测试 = crates/kz-api/tests/contract.rs）
---

# 接口契约 · api-contract

> 一句话用途：`/api/v1` 接口契约正文——通用约定与八册一览，改接口先改这里。
> 八册端点全文与 curl 实证 = `api-contract.reference.md`（参考件；正文超预算按规范拆出，见 extending.md）。

## 通用约定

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

## 八册一览（随里程碑生成，不复刻旧 URL）

| 册 | 内容 | 任务 |
|---|---|---|
| 1 基础与卡牌 | health / meta / stats；cards 列表、详情、随机 | T06 |
| 2 卡组 | decks 增删改查、高亮、软删；settings 读写 | T32 |
| 3 导入导出 | decks 导入、导出（码 / 文本 / 图片） | T46 |
| 4 卡组库管理 | clone、cover、highlight、trash、packs（zip） | T52 |
| 5 白板 | boards 增删改查、加卡、图片资源、导出 | T61 |
| 6 分析 | compute / cancel / state | T71 |
| 7 DIY | cards 增删改查、versions、revert、codes、templates、import / export | T81 |
| 8 运维 | backups、restore、trash、data info、settings 补全 | T85 |

计算类路由带任务 id 与取消语义（旧版是同步接口，不复刻）。

## 修改流程

1. 先改契约（本文通用约定，或参考件对应册）→ 2. 改 kz-api 实现（utoipa 宏注解）→ 3. 加 / 改契约测试 `crates/kz-api/tests/contract.rs` → 4. `cargo nextest run` → 5. `serve` 本地 curl 实证，回填参考件该册「curl 实证」节。

## 参考材料

- `api-contract.reference.md`：八册全文（每册 = 通用约定追加 + 端点 + 契约测试 + curl 实证；第 8 册尾有八册交叉核对）。
- 依赖方向与三态口径见 `docs/tech.md` §1–§2。
