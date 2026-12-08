---
状态：✅ 已确认（需求方 2026-12-09 技术验收通过）
最后更新：2026-12-09
上游来源：01-需求/产品文档_product-spec.md（✅ 2026-12-09）
---

# 技术设计 · Karzsland v1

> 依据 11-04 纪律：先把架构、数据关系、关键约定**定死**，再写代码。每个判断标了依据；纯经验判断标「经验判断」。

## 0. 质量目标（需求方 2026-12-09 拍板，决策 #25）

> **尽可能使最终成品体积小、运行快、方便改和易维护。** 每个技术决策都要过这一关；
> 新增依赖 / 资源 / 目录时先对照本表自查。

| 维度 | 目标口径 | 已落实的机制 |
|---|---|---|
| 体积小 | 安装包 = 单 exe + data/ 资产，无运行时依赖 | 字体子集 2–4MB/字重（#18）；release `lto=thin + codegen-units=1 + strip=true`；缩略图按需生成不入库；纹理 LRU 上限 30–50MB；运行时零第三方大件 |
| 运行快 | 双击到首页 <0.5s；常驻内存 <100MB；筛选/搜索即时响应 | egui 原生窗口（无 WebView）；官方数据全内存 + 预建索引；immediate mode 只画可见项；HTTP 默认关（无监听开销） |
| 方便改 | 加功能 = 单点改动 + 配方可循 | 架构手册任务配方（§4）；style.rs 设计 tokens 唯一落点；单一 serde 模型防字段漂移；crate 单向依赖 |
| 易维护 | 新会话 <200 行进入状态；行为回归有 golden 兜底 | 文档体系（AGENTS ≤60 行 + current-state + plan/进度）；已知坑登记；决策必须带放弃方案；workspace 级 clippy |

**红线**：为体积/速度牺牲可读性、或为功能引入大依赖（如嵌入式数据库、图像全家桶），必须先过需求方。

## 1. 架构与数据流

## 1. 架构与数据流

```mermaid
flowchart LR
  subgraph 只读数据["data/ 只读（git 入库）"]
    jsonl["官方导出_official/cards.jsonl（1745 卡）"]
    imgs["卡牌图片_images/（125MB 卡图）"]
    hqs["官方导出_official/hqs.json（15 总部）"]
  end
  subgraph 用户数据["用户数据_user/（不入库，决策 #29）"]
    db[("user.db (SQLite)")]
  end
  subgraph 进程["karzsland.exe 单进程双模式"]
    core["kz-core\n领域规则/编解码"]
    store["kz-store\n加载/存储/迁移"]
    media["kz-media\n缩略图/PNG"]
    api["kz-api\naxum /api/v1"]
    app["kz-app\negui GUI"]
  end
  jsonl --> store
  hqs --> store
  imgs --> media
  db --> store
  app --> core
  app --> store
  app --> media
  api --> core
  api --> store
  agent["外部 agent / 脚本"] -. "可选 HTTP（默认关，KARZS_PORT）" .-> api
```

**三条典型数据流**（用户一个操作，数据从哪进到哪去）：

1. **筛选「苏联 + 5 费」**：egui 输入 → `kz-core` 在内存索引上过滤（无 SQL、无 IO）→ 返回卡 id 列表 → `kz-media` 按需取缩略纹理（LRU 缓存命中则零解码）→ egui 渲染。
2. **拖卡进卡组**：拖拽事件 → `kz-core` 跑合规规则（40 张/同名/盟国）→ 通过则 `kz-store` 写 user.db（事务）→ UI 刷新；违规卡早在渲染期就置灰，拖拽根本不会发生。
3. **导出导入码**：`kz-core` 按 `%%` 格式编码（主国盟国码 | 1张区;2张区;3张区;4张区）→ 剪贴板。导入反向：解析 → 逐卡校验 → 入库。

**运行三态**（决策 #21/#28：**HTTP 不是骨架**）：

| 状态 | 窗口 | 网络 |
|---|---|---|
| `karzsland`（默认） | ✅ GUI，进程内直调 core/store | ❌ 零监听 |
| `karzsland` + 设置开关开 | ✅ | ✅ 附带监听（KARZS_PORT）——「边用界面边让 agent 接」的唯一通道 |
| `karzsland serve` | ❌ 永不弹窗 | ✅ 纯无头（KARZS_PORT） |

serve/GUI 开关同开时共享 `Arc<RwLock<Store>>`；API 写入后通过 `egui::Context::request_repaint()`（线程安全句柄）通知 GUI 刷新。agent 接入首选进程内库调用（见 `架构手册_agent-guide.md` §3）。

## 2. 数据模型

### 2.1 官方数据（只读，启动载入内存）

> 依据：`04_导出/cards.jsonl` 实测 2.2MB / 1745 行；全量驻留内存约 10–15MB，检索零 IO。**数据放本地不放远端**——产品需求即「运行时零外网、单机工具」。

**Card**（serde 模型贯穿 jsonl → 内存 → API 输出，杜绝字段名三处漂移）。**读取归属（决策 #27）**：模型与解析函数（`load_official_from_reader(impl Read)`）在 kz-core——纯函数零 std::fs；kz-store 只打开文件句柄交给 core，并负责 user.db 与安全副本。golden 测试用 `Cursor` 内联数据，不需要真实文件：

| 字段 | 类型 | 约束/用途 |
|---|---|---|
| id | String | **= 卡图文件名（去扩展名），稳定 ID，永不变**（外部契约） |
| name / officialName / english | String | 中文名 / 官方全名 / 英文名 |
| nation | 枚举 11 值 | 01德国…10澳新、11中立 |
| cost / actionCost / attack / defense | Option<u8> | 衍生物可为 null |
| rarity | 枚举 | 铁卡/铜卡/银卡/金卡 |
| type / series / category / variant / pool | String/枚举 | 类型、系列、官方/老兵/衍生物、活跃/预备/衍生 |
| playable | bool | false = 不可构筑（衍生物），编辑器置灰的依据之一 |
| keywords / triggers / effects / targets | Vec<String> | 关键词与标签 |
| importCode | Option<String> | 2 字符，可构筑卡唯一；**编解码映射表的核心** |
| textFlat | String | 正文（搜索目标） |
| fromRelations / toRelations | Vec<(id, type)> | 衍生物/老兵/衍生 关系（403 条） |
| imageRel | String | 卡图相对路径（kz-media 用） |

**HQ（v1 收窄为占位符，决策 #30）**：不做总部功能——无选择界面、无 HQ 接口、无 15 HQ 数据管理。v1 仅保留「国家 → 默认总部名」占位映射（取 hqs.json 的 is_default 条目），用于卡组占位显示与文本卡表导出的 HQ 行。DIY 总部编辑属 v2，保留可用。

### 2.4 外部数据源演进（官方 API 预留）

kz-store 定义 `trait OfficialSource`：v1 唯一实现 `LocalFiles`（读 data/）。若 1939 Games 未来开放官方 API：**新增一个实现 `OfficialApi` + `karzsland sync` 子命令**即可接入——Card serde 模型与来源无关，核心/UI 零改动。约束不变：同步是**显式用户动作**（非运行时后台联网），图片源另行对接下载。社区已有 kardsplayer GraphQL 先例（旧库 T35/T37 实证），流程可直接复用。

**加载索引**（启动构建，O(n) 一次）：`HashMap<id, idx>`、按国家/费用/稀有度/系列的预排序列表、`HashMap<importCode, id>`（2 字符码 → 卡，编码解码共用）。

### 2.2 用户库（SQLite，`用户数据_user/user.db`）

> 决策 #29：用户数据**不在 data/ 内**——`data/` 是纯官方只读（铁律无例外）；程序唯一可写区为平级 `用户数据_user/`（user.db + backups/ + cache/ + logs/），环境变量 `KARZS_USER_DIR` 可改根。

| 表 | 字段 | 说明 |
|---|---|---|
| meta | key, value | `schema_version` 起始为 1 |
| settings | key, value_json | 导出偏好、删除确认开关、API 开关、字体路径等 |
| decks | id(TEXT 随机), name, main_nation, ally_nation(可空), hq_code(可空), cards_json, created_at, updated_at | cards_json = `[{"code":"7Z","count":3},…]`（整存整取） |

**取舍**：卡组内容用 JSON 列而非规范化子表——v1 没有任何跨卡组的卡牌查询，整存整取最简单；代价是未来按「用了哪张卡」统计要扫全表（v1 不做这种查询，v2 分析引擎也是整副读）。迁移机制从 v1 就有：`schema_version` + 按版本号顺序执行的迁移函数。

### 2.3 数据安全基线（决策 #22，v1 无备份 UI 功能的前提下）

| 措施 | 内容 |
|---|---|
| 滚动安全副本 | 每次启动静默复制 `user.db → 用户数据_user/backups/safe-N.db`，保留最近 3 份，无 UI 无打扰 |
| 原子写 | 全部写库走事务（WAL + busy_timeout）；单写者（GUI 主线程 / serve 线程互斥） |
| 损坏自愈 | 启动打开库失败 → 自动换用最近一份安全副本并弹窗告知 |
| 删除留痕 | 永久删除操作写 tracing 日志（卡组 id/名称/时间），可追溯 |
| 导入原子性 | 解析失败不半途入库（产品文档流程 B 第 8 步） |

## 3. 关键技术约定（定死，后面不再改）

| 约定 | 内容 |
|---|---|
| 目录结构 | crates 五层职责见 §1 图；S2 执行重命名：kz-server→kz-api、kz-web→kz-app、kz-imaging→kz-media（kz-ffi 已占位） |
| 命名 | 代码遵循 rust-skills 规则（类型 CamelCase、函数 snake_case、禁 Service/Manager 空词）；**卡牌 id 保持数据原样（snake_case，外部契约不改编）**；文档名 = 中文名_英文名（决策 #16） |
| 错误处理 | 库 crate（core/store/media）用 thiserror 定义 KzError 系；应用/接口层用 anyhow + context；API 错误体统一 `{"error":{"code","message"}}`，code 为稳定标识；生产路径禁 unwrap（expect 仅限注释过的不变量） |
| 状态管理 | egui App 单一结构持有全部状态，**禁全局 static**（api-avoid-statics）；共享 Store 用 `Arc<RwLock<>>`，锁内不做 IO/长计算 |
| 环境变量 | `KARZS_DATA_DIR`（默认 exe 旁 `data/`，纯官方只读）、`KARZS_USER_DIR`（默认 exe 旁 `用户数据_user/`，程序唯一可写区）、`KARZS_PORT`（默认 8787，仅显式监听时用）、`KARZS_FONT_DIR`（默认字体库路径）、`RUST_LOG`（默认 info）。CLI 参数 > 环境变量 > 默认值 |
| 日志 | tracing + tracing-subscriber → `用户数据_user/logs/karzsland.log`（5MB 轮转留 1 份）+ stderr；API 每请求一行结构化字段（路径/耗时/状态码），不记敏感数据 |
| 平台无关 | kz-core/kz-store/kz-media 禁止调用平台 API；路径/时钟/随机数全部注入——移动端复用的前提（决策 #8） |
| MSRV | rust-version = "1.100"（本机与 CI 同版本，单机项目不追向下兼容） |
| 测试 | kz-core 规则/编解码用 golden 测试锁死（样例「宇 宙 苏」往返 + 规则矩阵）；store 用临时目录集成测试；API 用 axum 测试客户端契约测试；数据基线断言 1745/403/可构筑 1656 |

## 4. 选型对比（每项给放弃原因）

| 项 | 选定 | 候选与放弃原因 |
|---|---|---|
| GUI 框架 | egui/eframe **0.38** | iced（声明式但画布自由度低）、Slint（DSL 另学）——均无 egui 的 immediate-mode 直接画卡网格的便利 |
| 渲染后端 | **wgpu（eframe 0.38 默认）** | glow（OpenGL）：仅在驱动异常时作为后备特性启用，一行 feature 切换。依据：eframe 0.38 default 含 wgpu（cargo info 实查） |
| 中文字体 | **构建期子集 + 运行时兜底** | 全量 TTF（3×20MB 常驻内存，启动慢）放弃；用 fonttools pyftsubset 从「cards.jsonl 全部字符 + ASCII + 常用标点」提取子集（预计 2–4MB/字重，随库提交，OFL 保留许可文件）；运行时再挂系统 msyh.ttc 作最后回退，子集缺字不出现豆腐块 |
| 用户库 | SQLite（rusqlite 0.43 bundled） | redb/sled（生态小、无 SQL 演进路径）、规范化子表（v1 无跨卡组查询，白背复杂度） |
| API 框架 | axum 0.8 | actix-web（actor 系心智负担）、裸 hyper（样板代码多） |
| 接口契约 | utoipa 6（宏派生 + 本地 swagger 页） | 手写契约文档（必漂移）；schemars 拼装（样板多） |
| 图像处理 | image 0.25（jpeg 解码 + 缩放） | turbojpeg 绑定（快 2–3 倍但要带 C 依赖，1745 张的量级用不上） |
| 序列化 | serde_json | cards.jsonl 外部契约本身是 JSON，无第二选择 |
| 卡组码编解码 | kz-core 自研 + golden 测试 | 找现成库（KARDS 私有格式，无现成品）；外部契约样例「宇 宙 苏」锁往返 |
| 移动端 FFI | uniffi（v2 启用） | 手写 unsafe extern（rust-skills unsafe 纪律成本高，uniffi 生成绑定免手写） |

## 5. 关键取舍与三大返工风险（加固版，2026-12-09）

1. **数据契约三处漂移**（jsonl 字段 ↔ 内存模型 ↔ API/UI 字段名）——旧版「字段名靠人肉对齐」的翻车点。
   防线四层：①全链路同一份 serde 模型；②insta 快照测试；③基线断言（1745/403/1656）进 CI；④**OpenAPI schema 直接从同一模型派生**（utoipa 复用 serde 类型）——契约页与代码同源，改字段必然露馅。字段变更走 agent-guide 配方固定顺序（模型→快照→契约页→data/README）。
2. **YSL 设计语言在 egui 的还原偏差**——设计 tokens 若 S4 才发现问题，返工是全站级的。
   防线三层：①S3 第一个 spike 就是卡牌网格页（tokens 全部集中 style.rs 常量），需求方看过实机再铺开；②每页验收截图对照四关键词入 `07-验收/`；③启用 eframe `__screenshot` 特性做**像素级回归**（S4 起），样式改动可视化对比，不靠肉眼。
3. **平台无关纪律泄漏**——kz-core 一旦顺手用了 Windows 路径拼接/系统时间，移动端就要返工。
   防线三层：①core/store/media 禁平台 API（路径/时钟/随机注入）；②FFI 只经 uniffi 不手写 unsafe；③**CI 与本地都跑 `cargo check --target aarch64-linux-android`**（仅 core/store/media 三 crate；check 不需要 NDK，本机 target 已装）——泄漏当天就红，不用等移动端开工。

（附）卡组规则细节（HQ 不占位不进码 / 盟国无金卡 / 衍生码不占 39）全部用 golden 测试锁死，不靠人记。

## 6. 需求方技术盲区说明

| 技术 | 它负责什么 | 你需要盯哪几个文件 |
|---|---|---|
| egui / eframe | 全部界面绘制与交互（immediate mode，每帧重绘） | `crates/kz-app/src/style.rs`（设计 tokens 唯一落点）、`kz-app/src/pages/` |
| wgpu | GPU 渲染后端（显存/驱动兼容） | 基本不用盯；驱动异常时 `kz-app/Cargo.toml` 的 feature 切 glow |
| uniffi | v2 时生成 Kotlin/Swift 绑定 | `crates/kz-ffi/src/`（现在只有占位文档） |
| utoipa | 从代码生成 API 契约页 | `crates/kz-api/src/routes/` 的宏注解 |

## 7. 资源预算

| 项 | 目标 | 依据 |
|---|---|---|
| 启动（双击到首页） | < 0.5s | egui 原生窗口 ~0.1s + jsonl 加载 ~0.1s（经验判断，S3 实测） |
| 常驻内存 | < 100MB | 字体子集 ~10MB + 卡数据 ~15MB + 纹理 LRU ≤50MB + 应用 ~30MB |
| target/ | 3–6GB（debug） | 治理策略见会话决策（cargo clean / 删 incremental / D<30G 红线） |

## 8. 与旧版的外部契约对照（保留项）

| 契约 | 内容 | 来源 |
|---|---|---|
| `%%` 代码 | `%%主国盟国\|1张区;2张区;3张区;4张区`；国码 1–9,a（德英日苏美法意波芬澳新）；HQ 不写入；2 字符卡码 | 实样「宇 宙 苏」：`%%45\|7Z8C…;bPiTj1of;g8ggmI;` |
| 文本卡表 | `Major power: / Ally: / HQ: / 国家分段 / Nx (xK) 卡名` | 同上实样 |
| 卡组规则 | **39 主卡 + 总部占位 1（固定主国默认总部，不进码，无总部功能）**；**盟国必选且 ≠ 主国**；同名铁4铜3银2金1；盟国 ≤12 且无金卡；衍生物不可构筑 | 需求方 2026-12-09 修正（决策 #30）；旧 `deck-rules.json` 的「hq 可选」作废（json 留档） |
| 卡牌 ID | = 卡图文件名（去扩展名），永不改名 | 旧库铁律 |
| 卡组规则数据 | `00_AI速读/deck-rules.json` 全量迁入 data/AI索引_ai-index | schema 已核 |
