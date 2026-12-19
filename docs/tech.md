---
最后核对：2026-12-20
状态：✅ 维护中（架构与技术约定的唯一现行落点；架构变更时同步本文）
---

# 技术要点 · tech

> 一句话用途：架构分层、依赖方向、质量目标执行、关键技术约定与防线——代码里读不出来的部分在这里。
> 行为规格以 `docs/spec/product-spec.md` 为准；接口契约见 `docs/api-contract.md`；结构性债务见 `docs/debt.md`。

## 本文件结构

运行三态与接入 → 架构分层与依赖方向 → 质量目标执行 → 关键技术约定 → 三大防线 → 硬性禁区 → 参考材料。

## 1. 运行三态与 agent 接入（决策 #21/#28）

| 状态 | 窗口 | 网络 |
|---|---|---|
| `karzsland`（默认） | ✅ GUI，进程内直调 core/store | ❌ 零监听 |
| GUI + 设置开关开 | ✅ | ✅ 附带监听（KARZS_PORT）——「边用界面边让 agent 接」的唯一通道 |
| `karzsland serve` | ❌ 永不弹窗 | ✅ 纯无头（KARZS_PORT），只绑 127.0.0.1 |

agent 接入优先级：① **进程内库调用**——写测试 / 小工具直接 `use kz_core::…`，领域层纯函数，不需要起任何服务；② `serve` 显式无头 HTTP——需要跨进程（脚本 / 外部工具）时才用，契约见 `docs/api-contract.md`；③ FFI（uniffi 生成 Kotlin/Swift 绑定）——v2 移动端才启用，现无桥接 crate（决策 #130）。

serve 与 GUI 开关同开时共享 `Arc<RwLock<Store>>`；API 写入后通过 `egui::Context::request_repaint()`（线程安全句柄）通知 GUI 刷新。8787 是旧库遗留：新代码不得引入「启动即监听」。

## 2. 架构分层与依赖方向（单向，禁止反向与横向）

```
karzsland.exe（单进程三态）
├─ kz-core    领域层（纯函数零 IO）：模型/规则/%%编解码 + load_official_from_reader（#27）
├─ kz-store   存储层：打开数据源交 core 解析 + 用户库 user.db + 迁移 + 副本（DIY 层 = src/diy/ 目录模块）
├─ kz-render  离屏合成层：卡组图 PNG / DIY 卡面渲染 / PNG 编码（纯像素零 GUI）
├─ kz-media   图像层：egui 缩略图 LRU 纹理管线 + worker 池 + thumbs.zip 缓存
├─ kz-api     可选 HTTP 适配器（axum /api/v1 + utoipa）——默认不启动
├─ kz-sw      渲染层：软渲染器（建窗/帧驱动/CPU 光栅化/内存光栅出口/诊断计数）
│             + 设计 tokens 与白板离屏渲染（#136 自 kz-app 下沉；屏显帧渲染路径零 kz 依赖）
└─ kz-app     egui GUI（bin: karzsland）；src/shell/ = winit 事件循环 + App 构造 + 帧后处理
```

- `kz-app → {core, store, media, render, sw}`；`kz-api → {core, store, media, render, sw}`（卡组图与图片嗅探经 render——#131；资产源装配走 media；白板 PNG 导出经 sw——#136）。
- `kz-sw → {core, media, render}`（白板离屏渲染依赖下三层；屏显帧渲染路径零 kz 依赖——#136）。
- core / store / render / media 之间零互相依赖（core 依赖谁都不依赖）。**kz-render 不依赖 egui 与任何 kz crate**（纯像素边界由编译器守住；kz-media 仅 dev-dependencies 借 `encode_png_rgba` 造测试夹具）。
- **平台无关纪律**（移动端复用前提，#130）：core/store/render/media 不碰平台 API，路径/时钟/随机数注入，文件系统走 store 的 trait；泄漏防线见 §5。CI 与本地跑 `cargo check --target aarch64-linux-android`（仅这四个 crate）。

## 3. 质量目标执行（决策 #25/#67）

> **尽可能使最终成品体积小、运行快、方便改和易维护。** 新依赖 / 资源 / 目录 / 性能实现都先对照本表；为体积/速度牺牲可读性、或为功能引入大依赖，必须先过需求方。

| 维度 | 口径 | 已落实机制 |
|---|---|---|
| 体积小 | 单 exe + data/ 资产，无运行时依赖 | 字体子集 2–4MB/字重（#18）；release lto=thin + strip；纹理 LRU 上限；零第三方大件 |
| 运行快 | 双击到首页 <0.5s；常驻 <100MB；界面静止零重绘 | egui 原生窗口；全内存 + 预建索引；只画可见项；HTTP 默认关；动画进行中才请求重绘 |
| 方便改 | 加功能 = 单点改动 | style.rs tokens 唯一落点（#136 起 `crates/kz-sw/src/style.rs`，kz-app 侧 re-export 垫片）；单一 serde 模型；crate 单向依赖 |
| 易维护 | 新会话 <200 行进入状态；golden 兜底 | 文档体系（决策 #137）；坑登记；决策必须带放弃方案；workspace 级 clippy |

## 4. 关键技术约定

- **数据模型单点**：Card serde 模型贯穿 jsonl → 内存 → API 输出（杜绝字段名三处漂移）；卡牌 id = 卡图文件名（去扩展名），稳定 ID 永不变；`import_code`（2 字符）是编解码映射核心；可构筑 = 官方 1612（老兵、衍生物不可构筑，#32/#33）。解析函数 `load_official_from_reader` 在 kz-core 纯函数（#27），kz-store 只管打开句柄。
- **用户库**：SQLite（rusqlite bundled）`user.db`；聚合内部 JSON 列整存，只有跨聚合查询要用的字段才设列；表随里程碑增量添加，每加一组表走一次迁移（`schema_version` 顺序执行）。分组与规则口径见归档 tech-design §2/§9.2 原文（参考材料节）。
- **数据安全基线（#22）**：启动滚动安全副本 ×3、全部写库走事务（WAL + busy_timeout）、损坏自愈换副本并提示、删除写 tracing 留痕、导入失败不半途入库。
- **错误处理**：库 crate 用 thiserror 定义 KzError 系；应用/接口层 anyhow + context；API 错误体统一 `{"error":{"code","message"}}`；生产路径禁 unwrap（expect 仅限注释过的不变量）。
- **状态管理**：egui App 单一结构持有全部状态，禁全局 static；共享 Store 用 `Arc<RwLock<>>`，锁内不做 IO / 长计算。
- **环境变量**：`KARZS_DATA_DIR`（默认 exe 旁 `data/`，纯官方只读）、`KARZS_USER_DIR`（默认用户数据根，程序唯一可写区）、`KARZS_PORT`（默认 8787，仅显式监听）、`KARZS_FONT_DIR`、`RUST_LOG`（默认 info）。CLI 参数 > 环境变量 > 默认值。
- **日志**：tracing → 用户数据目录 `logs/karzsland.log`（5MB 轮转留 1 份）+ stderr；API 每请求一行结构化字段，不记敏感数据。
- **MSRV**：rust-version = "1.100"（本机与 CI 同版本，不追向下兼容）。
- **测试基线**：规则/编解码 golden 测试锁死（样例「宇 宙 苏」往返 + 规则矩阵）；store 用临时目录集成测试；API 用 axum 契约测试（`crates/kz-api/tests/contract.rs`）；数据基线断言 1745 卡 / 403 关系 / 可构筑 1612。
- **外部契约（与游戏、旧版互通，格式永不变）**：`%%` 卡组码 = `%%主国盟国|1张区;2张区;3张区;4张区`（国码 1–9,a；HQ 不写入）；文本卡表 = `Major power: / Ally: / HQ: / 国家分段 / Nx (xK) 卡名`；卡组规则 = 39 主卡 + 总部占位 1、盟国必选且 ≠ 主国、同名铁4铜3银2金1、盟国 ≤12 且无金卡。

## 5. 三大返工风险与防线

1. **数据契约三处漂移**（jsonl ↔ 内存模型 ↔ API/UI 字段名）。防线：①全链路同一份 serde 模型；②insta 快照；③基线断言（1745/403/1612）进测试；④OpenAPI schema 从同一模型派生（utoipa 复用 serde 类型）。字段变更固定顺序 = 模型 → 快照 → 契约页 → data/INDEX。
2. **界面与方案 A 实物偏差**。防线：①`docs/ui-baseline.md` 逐项清单收口逐行打勾；②每里程碑「与样机逐项对照」收口，截图留档；③eframe `__screenshot` 像素级回归（M11 前）。数值层一律以样机交互源实值为准，PNG 目测只作旁证（坑 #30）。
3. **平台无关纪律泄漏**（core 顺手用 Windows 路径/系统时间，移动端返工）。防线：①四 crate 禁平台 API（注入）；②FFI 只经 uniffi 不手写 unsafe；③CI 与本地跑 `cargo check --target aarch64-linux-android`——泄漏当天就红。

## 6. 硬性禁区

- `data/` 整目录只读无例外（#29）；卡图容器 `data/cards.zip` 条目文件名 = 卡牌 ID，**永不改名**。
- 程序唯一可写区 = 用户数据目录（开发机 `local/userdata/`、便携版 exe 旁 `userdata/`、安装版 `%LOCALAPPDATA%\Karzsland\userdata/`；旧名 `用户数据_user` 存在则沿用、不迁移 #127）；user.db 结构变更必须走 store 迁移机制；测试用临时目录。
- 旧库与两个外部资源目录（公式原件、diykard 原件，根见本机路径表 `paths.*`）只读参照，不拷贝不改动；这两个路径不写进 core/store/render/media。
- crate 依赖方向见 §2，禁止反向依赖与横向依赖；`AGENTS.md` 保持 ≤120 行（知识进 docs/，不往里堆）。

## 7. 参考材料

- 接口契约：`docs/api-contract.md`（正文：通用约定 + 八册一览）；八册端点全文与 curl 实证 = `docs/api-contract.reference.md`。
- 结构性债务（App 结构体 / 超 300 行函数 / 页面大文件的现状与拆法草案）：`docs/debt.md`。
- 归档参考（只读，纯文本路径）：tech-design 原文（数据模型全字段、用户库全量表 §9.2、选型对比、§9 全量设计补充）在 `archive/2026-12-20-docs-unify/tech/`；正文修订查 git 历史。
- 常用命令见 `AGENTS.md` Commands 表；门禁与性能口径（成对交替实测，#133）见 `docs/gotchas.md` 对应节。
