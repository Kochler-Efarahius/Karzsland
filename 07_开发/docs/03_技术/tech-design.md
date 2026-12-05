# 技术设计 · 卡兹大陆

> 最后核对：2026-12-04　对象：`05_KARDS 工作台`（v0.6.0 / P9）
> 目的：让接手的 AI 知道**东西在哪、怎么串起来、哪里不能碰**；实现细节以代码为准，本文只写结构性事实。

## 1. 分层与数据流

```text
02_卡牌图片库 (1646 张 416×585)          01_卡牌数据库 (md + frontmatter)
        │                                        │
        └──────── 03_系统/转录/scripts 流水线 ────┘
              parse → ingest → check → build_pages → export
                                   │
              ┌────────────────────┼──────────────────────┐
              ▼                    ▼                      ▼
        04_导出/cards.jsonl   04_导出/kards.sqlite   00_AI速读/*.jsonl
        + relations.jsonl     (cards/card_relations)  (给 AI 的轻量索引)
              │                    │
              │                    ▼
              │            05_KARDS 工作台/backend（只读官方库）
              │                    │  HTTP + JSON
              │                    ▼
              │            frontend（9 页，无构建）
              ▼                    │
      （数据源，勿手改）      data/user.db（卡组/白板/DIY/设置/回收站）
```

一句话：**01/02 是源，03 是生成器，04 是产物，00 是 AI 索引，05 是消费者。** 05 只读 04，写只写自己的 `data/`。

## 2. 运行时

| 项 | 事实 | 依据 |
|---|---|---|
| 进程 | 单进程 `ThreadingHTTPServer`，只绑 `127.0.0.1` | `server.py:842-850`、`:869-905` |
| 端口 | 默认 8787，被占用自动 +1（上限 `PORT_TRIES`）；`allow_reuse_address = False` 保证真单实例 | `server.py:35-36`、`:844`、`:880-891`、`run.ps1` |
| 启动 | `run.ps1` 起进程 → 轮询 `data/runtime.json` → 用 Edge `--app` 打开；已有实例则复用 | `run.ps1` |
| 日志 | `data/server.log`（5MB 轮转，保留 1 份 `.1`） | `server.py` 的 `log_line` |
| 用户库 | `data/user.db`；每日首次启动自动备份，保留 7 份；手动备份另 7 份 | `store.py:412`（调用）、`:448-473`（原子备份）、`:509-541`（每日/手动）、`maintenance.py` |
| 版本号 | `APP = {"name":"卡兹大陆","version":"0.6.0","stage":"P9"}`，`/api/health` 回显 | `server.py:34` |

## 3. 后端模块

| 文件 | 行数 | 职责 |
|---|---|---|
| `server.py` | 931 | 路由表、静态资源、Host/Origin 校验、请求体上限、错误 JSON |
| `store.py` | 588 | `user.db` 建库/迁移/事务/每日备份（`SCHEMA_VERSION = 6`：v3 插画缩放 art_scale / v4 版式列＋`diy_templates` 模板预设表 / v5 flash_text 闪卡字色 / v6 art_height 拆列） |
| `cards.py` | 538 | 官方卡只读查询、筛选/分面、详情、卡图裁切（Pillow） |
| `decks.py` | 554 | 卡组 CRUD、40 张/同名/盟国校验、代码与文本导入导出、4×10 PNG |
| `packs.py` | 160 | 卡组库 zip：导出（可选带图）、导入（按代码解析、同名改名、DIY 跳过） |
| `boards.py` | 284 | 测评白板数据、便签链接、外部图片（sha256 去重） |
| `analysis.py` | 692 | F1–F36 概率与效率引擎（纯函数）+ 参数保存（T23：调度/起手 lru 缓存 + 调度层单趟 DP + 检索按手预取） |
| `analysis_pool.py` | 137 | 分析计算常驻子进程（GIL 隔离 + 取消；ANALYSIS_SYNC=1 回退同步） |
| `diy.py` | 851 | DIY 制卡：16 位发号、CRUD、版式字段、416×585 缩略、zip 导入导出（含查重改号/事务/原因）、版本列表与回滚 |
| `deck_image.py` | 116 | 4 行 × 10 列卡组图（Pillow） |
| `maintenance.py` | 207 | 备份列表/创建/恢复、统一回收站、数据信息 |
| `settings.py` | 88 | 设置默认值与类型/范围校验、12 套主题白名单 |
| `hqs.py` | 34 | 总部只读（`03_系统/数据/hqs.json`） |
| `locations.py` | 35 | 统一路径，全部由 `__file__` 推导，不写盘符 |

## 4. API 约定

- **成功**：直接返回对象，如 `/api/health` → `{"ok":true,"app":{...},"official":{...}}`。
- **失败**：`{"error":{"code":"...","message":"...","detail":...}}` + 4xx/5xx；`code` 是稳定标识（`server.py:140-145`）。
- **路由**：静态表 `ROUTES`（33 条）+ `_dispatch` 里的动态前缀（`/api/cards/{id}`、`/api/decks/{id}/...`、`/api/boards/{id}/...`、`/api/analysis/{id}`、`/api/diy/cards/{id}[/versions|/revert]`、`/api/diy/templates/{id}`；`/api/analysis/compute|cancel` 在静态表，动态分支需排除）。改路由要两处一起改：`server.py` 的 `routes()` 与 `_dispatch`。
- **二进制响应**：handler 自己写回（如 zip/PNG），返回 `None` 时 `_dispatch` 不再补发 JSON。
- **安全**：`Host` 必须是 `127.0.0.1`/`localhost`；写请求校验 `Origin`；请求体上限 8MB；静态资源按前缀白名单（`/css /js /vendor /assets /images /thumbs /hq /art /user-images /diy-assets`）并做 `relative_to` 路径穿越拦截。
- **静态前缀顺序**：`/art/` 单独在 `_dispatch` 里处理（按卡 id 现裁图并缓存），其余走 `_static_root`。

## 5. 存储

### 5.1 官方库 `04_导出/kards.sqlite`（只读）

表：`cards`、`card_keywords`、`card_relations`、`metadata`。
注意表名是 **`card_relations`**，不是 `relations`（写错就会 `no such table`）。

### 5.2 用户库 `data/user.db`（可写，`SCHEMA_VERSION = 6`）

16 张表：`settings`、`schema_migrations`、`decks`、`deck_cards`、`boards`、`board_links`、`board_assets`、`analysis_states`、`diy_cards`、`diy_codes`、`diy_versions`、`diy_templates`、`diy_nations`、`diy_keywords`、`diy_packs`、`trash`。
删除是**软删**（`deleted_at`），回收站统一在 `trash` 表；白板外部图片存 `data/user-images/<boardId>/<sha256>.<ext>`。

## 6. 前端

- 无构建、无打包：`index.html` + ES Module；`js/router.js` 是 hash 路由（9 条），页面按需 `import()`。
- 页面：`js/pages/{home,cards,decks,deck-new,deck-edit,boards,analysis,diy,settings}.js`（另有 `diy-render.js`：DIY 卡面渲染模块，被 diy.js 引用，不是路由页）。
- 公共件：`js/api.js`（fetch 包装）、`js/ui/{modal,toast,empty,num-field}.js`、`js/charts.js`（SVG 图表）、`js/themes.js`（12 套主题）。
- 样式分层：`tokens.css`（变量）→ `base.css` → `layout.css` → `components.css` → `pages.css` → `themes.css`。新增样式优先加进 `pages.css` 对应页区块，别新开文件。
- `vendor/fabric.min.js` 只服务白板；vendor 目录不许随意升级。

## 7. 数据契约（改数据前必须守住）

1. `id` = 卡图文件名去扩展名（稳定 ID，改名等于换卡）；`sourceFile` 指向它。
2. `importCode` 2 字符，可构筑卡必须唯一且能进 `%%` 代码（解析器硬校验 `len(code) == 2`，`kards_code.py:169`）。
3. 衍生物：`category=衍生物`、`playable=false`、不进卡组代码。现有 1 张衍生物 `retribution_j` 导入码只有 1 字符，因为不可构筑，不影响。
4. 总部：15 个，独立于 1646；`HQ` 可选，不写入 `%%` 行；官方 HQ 图目前是占位。
5. 关系：`source→target`，`type ∈ {衍生物, 衍生, 老兵}`；前端关系卡跳转依赖它。
6. 标签：每卡至少一个「其他」兜底；`tagSource` 目前统一为「规则」。
7. `00_AI速读` 全部由 `build_ai_pack.py` 生成；要改描述就改生成器，**不要手改产物**。

## 8. 依赖与已知偏差

- 第三方依赖实际只有 **Pillow**（`cards.py:11`、`deck_image.py:6`，本机 12.3.0）。`数据库总说明书.md:120` 写的「stdlib MVP，无第三方依赖」与代码不符。
- 两份 Python 并存：`run.ps1` 写死的 DSH 运行时（3.12，含 Pillow）与 PATH 上的 3.15（也含 Pillow）。**换机器必须改 `run.ps1:9`**。
- `00_AI速读/schema.json` 与生成器的衍生物导入码描述曾同错（1 字符口径），T04 已改对（现为「84/85 张 2 字符、1 张 1 字符」），此条留作变更记录。
- `window.__kzBoard`（boards.js:870）、`window.__kzDiy/__kzDiyRender`（diy.js:1061）是 design/ 下探针与导出脚本的承重把手，不是调试残留，勿删。
- 兜底 except 不特判连接中断：客户端断开会被记成 500 + 完整 traceback（`server.py:812-815`）；n≥14 长计算并发超时期能在 server.log 看到，属日志噪音非故障。
- `decks.py:18-21` 把 `03_系统/转录/scripts` 塞进 sys.path 并 `import deck as deck_rules`（同名/盟国金卡校验实现在那边，方案 §9.5）——05 对 03 有运行时只读依赖。
- `design/run-probes.ps1:39` 也写死 DSH Python 路径（与 `run.ps1:9` 同款），换机器一并改。
- 程序方案 §5 的 `num-field` 数值控件（`frontend/js/ui/num-field.js`，198 行）实际未启用：零实例化，仅 `app.js:7` 副作用 import 挂着；页面用原生 `<input type=number>`，min/max 前端镜像、后端 `_num` 钳制。
- `deck_image.py:24` 写死 `C:\Windows\Fonts\msyh*.ttc` 字体路径，违背 `locations.py`「不写盘符」声明；非 Windows 静默退回 `ImageFont.load_default()`（本机无影响）。

## 9. 加东西的最小路径

- **加一个 API**：`server.py` 的 `ROUTES` 或 `_dispatch` 加分支 → 在对应模块写函数 → `tests/test_api.py` 加断言 → 重启服务 → `tools/verify.py --url`。
- **加一个页面**：`js/pages/x.js` 导出 `render` → `router.js` 的 `loaders` 与 `ROUTES` 各加一条 → `index.html` 顶栏加入口 → CSS 进 `pages.css`。
- **加一个卡片字段**：`03_系统/转录/scripts` 的 ingest/export 改 → 重跑流水线 → `04_导出` → `cards.py` 的 `_load_official` 与 `_public` 同步 → 前端消费 → 单测。
- **每步都要**：跑 `tools/verify.py` 并留下验证记录。

## 10. 交接检查表

- [ ] `tools/verify.py --url` 全 PASS（28 项，含 90 项单测）
- [ ] 服务能起、`/api/health` 版本与代码一致（不一致 = 旧进程没重启）
- [ ] 动过数据 → 06_归档 有备份；动过 `user.db` 结构 → 写了迁移分支
- [ ] 改动与文档说明已同步
