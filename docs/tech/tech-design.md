---
最后核对：2026-12-10
状态：✅ 全文已确认（§0–§8 技术验收；§9 复审通过，决策 #45）
---

# 技术设计 · Karzsland（§0–§8 基线 + §9 全量补充）

> 依据 11-04 纪律：先把架构、数据关系、关键约定**定死**，再写代码。每个判断标了依据；纯经验判断标「经验判断」。

## 0. 质量目标（需求方 2026-12-09 拍板，决策 #25）

> **尽可能使最终成品体积小、运行快、方便改和易维护。** 每个技术决策都要过这一关；
> 新增依赖 / 资源 / 目录时先对照本表自查。

| 维度 | 目标口径 | 已落实的机制 |
|---|---|---|
| 体积小 | 安装包 = 单 exe + data/ 资产，无运行时依赖 | 字体子集 2–4MB/字重（#18）；release `lto=thin + codegen-units=1 + strip=true`；缩略图按需生成不入库；纹理 LRU 上限 30–50MB；运行时零第三方大件 |
| 运行快 | 双击到首页 <0.5s；常驻内存 <100MB；筛选/搜索即时响应；界面静止时零重绘 | egui 原生窗口（无 WebView）；官方数据全内存 + 预建索引；immediate mode 只画可见项；HTTP 默认关（无监听开销）；动效只在进行中才请求重绘（#39） |
| 方便改 | 加功能 = 单点改动 + 配方可循 | 架构手册任务配方（§4）；style.rs 设计 tokens 唯一落点（#136 起 `crates/kz-sw/src/style.rs`，kz-app 侧 re-export 垫片）；单一 serde 模型防字段漂移；crate 单向依赖 |
| 易维护 | 新会话 <200 行进入状态；行为回归有 golden 兜底 | 文档体系（AGENTS ≤60 行 + current-state + plan/进度）；已知坑登记；决策必须带放弃方案；workspace 级 clippy |

**红线**：为体积/速度牺牲可读性、或为功能引入大依赖（如嵌入式数据库、图像全家桶），必须先过需求方。

## 1. 架构与数据流

> 白板、数据分析、DIY 三块的模块归属、数据表、待验证选型见 **§9**。

```mermaid
flowchart LR
  subgraph 只读数据["data/ 只读（文本入库；卡图仅本地，决策 #52）"]
    jsonl["official/cards.jsonl（1745 卡）"]
    imgs["卡牌图片_images/（1763 张卡图，仅本地）"]
    hqs["ai-index/hqs.json（15 总部）"]
  end
  subgraph 用户数据["userdata/（不入库，决策 #29；旧名 用户数据_user 沿用）"]
    db[("user.db (SQLite)")]
  end
  subgraph 进程["karzsland.exe 单进程双模式"]
    core["kz-core\n领域规则/编解码"]
    store["kz-store\n加载/存储/迁移"]
    media["kz-media\n缩略图纹理池"]
    render["kz-render\n离屏合成/卡组图/DIY/PNG"]
    api["kz-api\naxum /api/v1"]
    sw["kz-sw\n软渲染器"]
    app["kz-app\negui GUI"]
  end
  jsonl --> store
  hqs --> store
  imgs --> media
  imgs --> render
  db --> store
  app --> core
  app --> store
  app --> media
  app --> render
  app --> sw
  api --> core
  api --> store
  api --> media
  api --> render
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
| playable | bool | 数据层标记（仅衍生物 = false）；可构筑判定 = category 官方——老兵 playable=true 但不可构筑（决策 #32，2026-12-09 拍板） |
| keywords / triggers / effects / targets | Vec<String> | 关键词与标签 |
| importCode | Option<String> | 2 字符；数据实查（2026-12-09）全卡唯一、老兵/衍生物也带码；**编解码映射表的核心** |
| textFlat | String | 正文（搜索目标） |
| fromRelations / toRelations | Vec<(id, type)> | 衍生物/老兵/衍生 关系（403 条） |
| imageRel | String | 卡图相对路径（kz-media 纹理池 / kz-render 合成用） |

**HQ（v1 收窄为占位符，决策 #30）**：不做总部功能——无选择界面、无 HQ 接口、无 15 HQ 数据管理。v1 仅保留「国家 → 默认总部名」占位映射（取 hqs.json 的 is_default 条目），用于卡组占位显示与文本卡表导出的 HQ 行。DIY 总部编辑在 DIY 编辑器里做（里程碑 M9）。

**加载索引**（启动构建，O(n) 一次）：`HashMap<id, idx>`、按国家/费用/稀有度/系列的预排序列表、`HashMap<importCode, id>`（2 字符码 → 卡，编码解码共用）。

### 2.2 用户库（SQLite，`userdata/user.db`）

> 决策 #29：用户数据**不在 data/ 内**——`data/` 是纯官方只读（铁律无例外）；程序唯一可写区为用户数据目录（开发机 `local/userdata/`、便携版 exe 旁 `userdata/`、安装版 `%LOCALAPPDATA%\Karzsland\userdata/`；旧名 `用户数据_user` 存在则沿用；user.db + backups/ + cache/ + logs/），环境变量 `KARZS_USER_DIR` 可改根。

| 表 | 字段 | 说明 |
|---|---|---|
| meta | key, value | `schema_version` 起始为 1 |
| settings | key, value_json | 导出偏好、删除确认开关、API 开关、字体路径等 |
| decks | id(TEXT 随机), name, main_nation, ally_nation(可空), hq_code(可空), cards_json, created_at, updated_at | cards_json = `[{"code":"7Z","count":3},…]`（整存整取） |

**取舍**：卡组内容用 JSON 列而非规范化子表——目前没有任何跨卡组的卡牌查询，整存整取最简单；代价是将来按「用了哪张卡」统计要扫全表（现在不做这种查询，分析引擎也是整副读）。迁移机制从 v1 就有：`schema_version` + 按版本号顺序执行的迁移函数。

> 上表是里程碑 M3 要落地的第一批表。全量范围下的其余表和 decks 行的增补列见 §9.2。

### 2.3 数据安全基线（决策 #22；和 M10 的备份界面并存）

| 措施 | 内容 |
|---|---|
| 滚动安全副本 | 每次启动静默复制 `user.db → userdata/backups/safe-N.db`，保留最近 3 份，无 UI 无打扰 |
| 原子写 | 全部写库走事务（WAL + busy_timeout）；单写者（GUI 主线程 / serve 线程互斥） |
| 损坏自愈 | 启动打开库失败 → 自动换用最近一份安全副本并弹窗告知 |
| 删除留痕 | 永久删除操作写 tracing 日志（卡组 id/名称/时间），可追溯 |
| 导入原子性 | 解析失败不半途入库（产品文档 §3.6） |

### 2.4 外部数据源演进（官方 API 预留）

kz-store 定义 `trait OfficialSource`：v1 唯一实现 `LocalFiles`（读 data/）。若 1939 Games 未来开放官方 API：**新增一个实现 `OfficialApi` + `karzsland sync` 子命令**即可接入——Card serde 模型与来源无关，核心/UI 零改动。约束不变：同步是**显式用户动作**（非运行时后台联网），图片源另行对接下载。社区已有 kardsplayer GraphQL 先例（旧库 T35/T37 实证），流程可直接复用。

## 3. 关键技术约定（定死，后面不再改）

| 约定 | 内容 |
|---|---|
| 目录结构 | crates 职责见 §1 图：kz-core / kz-store / kz-render / kz-media / kz-api / kz-sw / kz-app |
| 命名 | 代码遵循 rust-skills 规则（类型 CamelCase、函数 snake_case、禁 Service/Manager 空词）；**卡牌 id 保持数据原样（snake_case，外部契约不改编）**；文档名 = 英文小写（决策 #126） |
| 错误处理 | 库 crate（core/store/media）用 thiserror 定义 KzError 系；应用/接口层用 anyhow + context；API 错误体统一 `{"error":{"code","message"}}`，code 为稳定标识；生产路径禁 unwrap（expect 仅限注释过的不变量） |
| 状态管理 | egui App 单一结构持有全部状态，**禁全局 static**（api-avoid-statics）；共享 Store 用 `Arc<RwLock<>>`，锁内不做 IO/长计算 |
| 环境变量 | `KARZS_DATA_DIR`（默认 exe 旁 `data/`，纯官方只读）、`KARZS_USER_DIR`（默认用户数据根 `userdata/`，程序唯一可写区）、`KARZS_PORT`（默认 8787，仅显式监听时用）、`KARZS_FONT_DIR`（默认字体库路径）、`RUST_LOG`（默认 info）。CLI 参数 > 环境变量 > 默认值 |
| 日志 | tracing + tracing-subscriber → `userdata/logs/karzsland.log`（5MB 轮转留 1 份）+ stderr；API 每请求一行结构化字段（路径/耗时/状态码），不记敏感数据 |
| 平台无关 | kz-core/kz-store/kz-render/kz-media 禁止调用平台 API；路径/时钟/随机数全部注入——移动端复用的前提（决策 #130） |
| MSRV | rust-version = "1.100"（本机与 CI 同版本，单机项目不追向下兼容） |
| 测试 | kz-core 规则/编解码用 golden 测试锁死（样例「宇 宙 苏」往返 + 规则矩阵）；store 用临时目录集成测试；API 用 axum 测试客户端契约测试；数据基线断言 1745/403/可构筑 1612（仅官方卡，决策 #32） |

## 4. 选型对比（每项给放弃原因）

| 项 | 选定 | 候选与放弃原因 |
|---|---|---|
| GUI 框架 | egui/eframe **0.38** | iced（声明式但画布自由度低）、Slint（DSL 另学）——均无 egui 的 immediate-mode 直接画卡网格的便利 |
| 渲染后端 | **glow（决策 #54）** | wgpu：已裁除（占产物 39%、首帧慢 3 倍）；决策 #17 的「glow 后备一行可切」口径正式启用 |
| 中文字体 | **构建期子集 + 运行时兜底** | 全量 TTF（3×20MB 常驻内存，启动慢）放弃；用 fonttools pyftsubset 从「cards.jsonl 全部字符 + ASCII + 常用标点」提取子集（预计 2–4MB/字重，随库提交，OFL 保留许可文件）；运行时再挂系统 msyh.ttc 作最后回退，子集缺字不出现豆腐块 |
| 用户库 | SQLite（rusqlite 0.43 bundled） | redb/sled（生态小、无 SQL 演进路径）、规范化子表（v1 无跨卡组查询，白背复杂度） |
| API 框架 | axum 0.8 | actix-web（actor 系心智负担）、裸 hyper（样板代码多） |
| 接口契约 | utoipa 6（宏派生 + 本地 swagger 页） | 手写契约文档（必漂移）；schemars 拼装（样板多） |
| 图像处理 | image 0.25（jpeg 解码 + 缩放） | turbojpeg 绑定（快 2–3 倍但要带 C 依赖，1745 张的量级用不上） |
| 序列化 | serde_json | cards.jsonl 外部契约本身是 JSON，无第二选择 |
| 卡组码编解码 | kz-core 自研 + golden 测试 | 找现成库（KARDS 私有格式，无现成品）；外部契约样例「宇 宙 苏」锁往返 |
| 移动端 FFI | uniffi（v2 启用） | 手写 unsafe extern（rust-skills unsafe 纪律成本高，uniffi 生成绑定免手写） |

> 全量范围新增的选型：rfd 与 zip 已获批准（决策 #46）；拖拽、无限画布、1000×1404 渲染、图表、剪贴板、后台计算的候选、倾向、验证任务见 §9.3。验证通过后补进本表并记 docs/decisions/。

## 5. 关键取舍与三大返工风险（加固版，2026-12-09）

1. **数据契约三处漂移**（jsonl 字段 ↔ 内存模型 ↔ API/UI 字段名）——旧版「字段名靠人肉对齐」的翻车点。
   防线四层：①全链路同一份 serde 模型；②insta 快照测试；③基线断言（1745/403/1612）进 CI；④**OpenAPI schema 直接从同一模型派生**（utoipa 复用 serde 类型）——契约页与代码同源，改字段必然露馅。字段变更走 agent-guide 配方固定顺序（模型→快照→契约页→data/INDEX）。
2. **界面与方案 A 实物的偏差**（原「YSL 设计语言在 egui 的还原偏差」，决策 #34 换轨后改写）——T07 验收整体打了 ✓，对照样机 02 仍有 7 处可见差异（`docs/design/ui-baseline.md` 的 D1–D7），说明粗粒度验收挡不住。
   防线三层：①`设计对照_方案A.md` 把 14 张样机拆成逐项清单，界面任务收口时逐行打勾；②每个里程碑以「与样机逐项对照」收口，截图入 `07-验收/`；③启用 eframe `__screenshot` 特性做**像素级回归**（M11 前），样式改动可视化对比，不靠肉眼。
3. **平台无关纪律泄漏**——kz-core 一旦顺手用了 Windows 路径拼接/系统时间，移动端就要返工。
   防线三层：①core/store/render/media 禁平台 API（路径/时钟/随机注入；kz-sw 属 GUI 渲染栈，依赖 winit/softbuffer，不在平台无关清单）；②FFI 只经 uniffi 不手写 unsafe；③**CI 与本地都跑 `cargo check --target aarch64-linux-android`**（仅 core/store/render/media 四 crate；check 不需要 NDK，本机 target 已装）——泄漏当天就红，不用等移动端开工。

（附）卡组规则细节（HQ 不占位不进码 / 盟国无金卡 / 衍生码不占 39）全部用 golden 测试锁死，不靠人记。

## 6. 需求方技术盲区说明

| 技术 | 它负责什么 | 你需要盯哪几个文件 |
|---|---|---|
| egui / eframe | 全部界面绘制与交互（immediate mode，每帧重绘） | `crates/kz-sw/src/style.rs`（设计 tokens 唯一落点，kz-app 经垫片引用）、`kz-app/src/pages/` |
| glow | GPU 渲染后端（决策 #54） | 基本不用盯 |
| uniffi | v2 时生成 Kotlin/Swift 绑定 | 尚无桥接 crate（v2 开工时再立）；平台无关纪律见 `clients/INDEX.md` |
| utoipa | 从代码生成 API 契约页 | `crates/kz-api/src/routes/` 的宏注解 |
| 无限画布 / 图表 / 1000×1404 渲染 | 白板、分析图表、DIY 出图 | 尚未选型，见 §9.3；验证任务 T53 / T66 / T74 |

## 7. 资源预算

| 项 | 目标 | 依据 |
|---|---|---|
| 启动（双击到首页） | < 0.5s | egui 原生窗口 ~0.1s + jsonl 加载 ~0.1s（经验判断）；实测数见下面的现状行和 T23 |
| 常驻内存 | < 100MB | 字体子集 ~10MB + 卡数据 ~15MB + 纹理 LRU ≤50MB + 应用 ~30MB |
| 常驻内存（现状） | release 实测 **303MB**（2026-12-09，全量字体 + 纹理缓存） | 里程碑 M2 的 T23 复测；T08 字体子集后仍超标，按 §0 红线升级需求方 |
| target/ | 3–6GB（debug） | 治理策略见会话决策（cargo clean / 删 incremental / D<30G 红线） |

## 8. 与旧版的外部契约对照（保留项）

| 契约 | 内容 | 来源 |
|---|---|---|
| `%%` 代码 | `%%主国盟国\|1张区;2张区;3张区;4张区`；国码 1–9,a（德英日苏美法意波芬澳新）；HQ 不写入；2 字符卡码 | 实样「宇 宙 苏」：`%%45\|7Z8C…;bPiTj1of;g8ggmI;` |
| 文本卡表 | `Major power: / Ally: / HQ: / 国家分段 / Nx (xK) 卡名` | 同上实样 |
| 卡组规则 | **39 主卡 + 总部占位 1（固定主国默认总部，不进码，无总部功能）**；**盟国必选且 ≠ 主国**；同名铁4铜3银2金1；盟国 ≤12 且无金卡；衍生物不可构筑 | 需求方 2026-12-09 修正（决策 #30）；旧 `deck-rules.json` 的「hq 可选」作废（json 留档） |
| 卡牌 ID | = 卡图文件名（去扩展名），永不改名 | 旧库铁律 |
| 卡组规则数据 | `00_AI速读/deck-rules.json` 全量迁入 data/ai-index | schema 已核 |

## 9. 全量范围的设计补充（2026-12-09；需求方复审通过，决策 #45）

> 决策 #35 把范围扩到旧版 9 个页面后，§1–§8 只覆盖卡牌 / 卡组。本节补白板、数据分析、DIY 三块和它们带来的公共问题。
> 原先标「拟定」的条目已于 2026-12-09 复审转正（决策 #45）：§1 的数据流图和架构手册 §2 的依赖方向已同步。§9.3 的选型不在此列——仍要等各自的验证任务通过才拍板。

### 9.1 模块归属与依赖方向（已确认）

沿用既有分层：领域规则进 kz-core（纯函数零 IO），落盘进 kz-store，纯合成（无 GUI、无平台 API）进 kz-render（2026-12-19 批 5b 自 kz-media 拆出），像素与纹理进 kz-media，屏幕软渲染进 kz-sw（2026-12-20 批 5d-2 自 kz-app 拆出），界面进 kz-app，HTTP 进 kz-api。

| 领域 | kz-core | kz-store | kz-render | kz-media | kz-sw（#136 起） | kz-app |
|---|---|---|---|---|---|---|
| 卡牌查询 | 筛选 / 排序 / 搜索 / 分面计数（从 cards.rs 下沉） | — | — | 纹理池（已有）、纯卡图裁切 | — | 卡牌库页 |
| 卡组 | 模型、规则、`%%` 与文本卡表编解码 | decks 表、回收站 | 卡组图 4×10 PNG | — | — | 卡组库、新建、编辑器 |
| 白板 | 对象模型（卡 / 便签 / 链接 / 笔迹 / 图片）与序列化 | boards 表、图片文件 | 导出 PNG 编码 | 纹理装配 | 画布内容层绘制 + 离屏导出（#136 自 kz-app 下沉） | 画布交互（屏显复用 kz-sw 绘制） |
| 数据分析 | F1–F36 引擎 | analysis_states 表 | — | — | 三栏、图表绘制 |
| DIY | 模型、发号算法 | diy_* 表、缩略图文件 | 1000×1404 合成渲染 | — | 编辑器三栏 |
| 设置 / 备份 | 设置键定义、默认值、校验 | settings 表、备份与恢复 | — | — | 设置页 |

依赖方向要点：**kz-api 可调 kz-media、kz-render 与 kz-sw**（图片资产源装配走 kz-media；导出卡组图片、图片嗅探走 kz-render；白板 PNG 导出走 kz-sw 的白板离屏渲染——决策 #136），即 `kz-api → {core, store, media, render, sw}`，仍是单向。

### 9.2 用户库全量表结构（已确认；表比 #19 的「三表」多，聚合内部用 JSON 列整存的原则不变）

原则不变：聚合内部结构用 JSON 列整存，只有跨聚合查询要用的字段才设列。表随里程碑增量添加，每加一组表走一次迁移。

| 里程碑 | 表 | 列 | 说明 |
|---|---|---|---|
| M3 | meta | key, value | schema_version 等 |
| M3 | settings | key, value_json | 导出默认、二次确认开关、顶栏统计、DIY 上限、无头接口开关、字体路径…… |
| M3 | decks | id, name, mode, main_nation, ally_nation, hq_name, cards_json, cover_card_id, highlighted, main_cap, ally_cap, ally_gold_allowed, created_at, updated_at, deleted_at | ally_nation 非空（决策 #30）；封面落在行上（旧版存在 settings.deckCovers） |
| M6 | trash | id, entity_type, entity_id, snapshot_json, deleted_at | 卡组 / 白板 / DIY 卡 / 模板统一回收站 |
| M7 | boards | id, title, data_json, sort_order, created_at, updated_at, deleted_at | 链接存在 data_json 里，不单设表 |
| M7 | board_assets | id, board_id, sha256, ext, byte_len, created_at | 外部图片按内容去重 |
| M8 | analysis_states | deck_id, params_json, updated_at | |
| M9 | diy_cards | id（= 16 位码）, name, nation, fields_json, version, thumb_path, created_at, updated_at, deleted_at | |
| M9 | diy_codes / diy_versions / diy_templates / diy_packs | — | 发号记录、版本快照、模板预设、导入的压缩包 |

diy_nations / diy_keywords 是否单独建表，在 M9 设计时定。

用户数据目录随之增加：`userdata/images/<boardId>/`（白板图片）、`userdata/diy/`（DIY 缩略图与插画）、`userdata/backups/`（备份与安全副本）。

### 9.3 待验证的选型（验证通过后拍板，每项都要过决策 #25）

| 项 | 候选 | 倾向 | 验证任务 | 验证不过时的备选 |
|---|---|---|---|---|
| 拖拽（编辑器） | egui 内置拖放；自管拖拽状态 | 先试内置 | T34 | 自管：按下记源、每帧画跟随幽灵、松开判定落点 |
| 无限画布（白板） | 在 egui 的 Ui 上自绘并自管平移缩放与命中；第三方画布库 | 自绘 | T53 | 缩功能为固定网格画布（需需求方同意） |
| 1000×1404 渲染（DIY） | image 合成 + ab_glyph 排版；tiny-skia | 先用已有依赖 | T74 | 加 tiny-skia（纯 Rust，圆角裁剪与缩放质量更好，体积约 +1MB） |
| 图表（分析） | egui 自绘；egui_plot | 自绘（12 张都是折线、柱、虚线，黑白样式完全可控） | T66 | egui_plot |
| zip | zip crate（纯 Rust 默认后端）；只做无压缩存储 | zip crate | T40 | 无压缩存储（体积换零依赖） |
| 文件对话框 | rfd；自写系统接口 | rfd | T40 | 路径输入框（体验降级） |
| 剪贴板 | egui 自带；自写 | 先验证自带够不够 | T40 | — |
| 后台计算 | std 线程 + 通道；rayon | 单工作线程 | T70 | rayon |
| PNG 合成（白板 / 卡组图） | image（已有） | — | — | — |

rfd 与 zip 已获批准（决策 #46）；T40 验证后记录体积数据，写进 Cargo.toml。

### 9.4 接口分册（随里程碑生成，不复刻旧 URL）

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

旧版是同步计算接口；新接口里计算类路由要带任务 id 与取消语义，细节在 T71 设计。

### 9.5 新增风险

1. **三块没有 egui 先例的能力**：无限画布、1000×1404 渲染、图表。各自先做可行性验证，通过才排实现。
2. **内存**：release 实测 303MB（glow 前口径；glow 后待 T23 复测），目标 100MB。全量字体是主因之一，T08 子集后复测；仍超标按 §0 红线升级需求方。白板图片与 DIY 素材进来后预算更紧。
3. **样机只有默认态**：弹窗与空错态没有图，靠「开工前出图确认」兜底（`设计对照_方案A.md` 末节）。
4. **DIY 素材许可**：卡框与部分字体来自 APK 逆向（D-DAY、方正楷体、Franklin Gothic），能否随程序分发要需求方定（T72）。
5. **范围扩大后的工期**：79 个新任务，按里程碑交付，每个里程碑结束都有一页能用的界面。

### 9.6 第二批改进带来的设计点（2026-12-09；决策 #39–#45）

| 项 | 落点 | 要点 |
|---|---|---|
| 动效 | kz-sw：`style.rs` 放时长 / 缓动 tokens，kz-app 的 `widgets/anim.rs` 放公共件 | 立即模式：动画进行中才请求重绘，结束即停；循环动效只有白板链接视图一处。T90 先读本地 egui 0.38 源码核对 API（已知坑 #16）。不引入动画依赖 |
| 全局搜索 | kz-core 复用 `filter.rs` 的搜索，另加一个搜卡组的纯函数；界面在 `widgets/top_bar.rs` | 下拉打开时全局快捷键不触发；跨页跳转走页面路由（T91） |
| 键位表 | kz-core `settings.rs` 的设置键 `shortcuts`（动作 → 键位；默认表 + 不重复校验）；kz-app 的分发器每次按键读它 | 录制、冲突拒绝、恢复默认在 T92；界面上的键位提示都读这张表 |
| 卡组图 | kz-render `deck_image.rs`：「排哪张、排第几格、小字在哪断行」做成纯函数 | 断行要字体度量（ab_glyph，DIY 渲染本来就要用）；布局规则用单元测试锁住，不靠看出图（T45） |
| 卡组库 8 列、设置页栅格 | 纯界面（T27、T82） | 操作面板改整行通栏；设置页两列等宽（#45） |

外部资源（只读参照，#44）：公式原件（根见本机路径表 `paths.formulas_dir` 下 `计算公式\`）；diykard 原件（根见本机路径表 `paths.kards_diy_dir`）。平台无关纪律不变：这两个路径不写进 core / store / media，由 app 层或测试代码传入。
