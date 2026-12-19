---
最后核对：2026-12-19
状态：✅（agent 常驻手册，架构变更时同步）
---

# 架构手册 · agent-guide

> 给 agent 的实操手册：怎么开工、东西在哪、接入方式、常见任务怎么做、哪里不能碰。
> 架构细节以本手册 + `docs/tech/tech-design.md` 为准；行为规格以 `docs/spec/product-spec.md` 为准。

## 1. 开工流程（每个新会话）

1. 读 `AGENTS.md`（根目录，≤120 行）
2. 读 `docs/INDEX.md`（总索引）→ `docs/current-state.md`（现状一页）
3. 读 `plan/INDEX.md` 的「进行中与待过目」区领任务（不入库）→ 做完更新任务分册状态 + 同步 current-state（按日进度流水已取消）

读取预算：docs/INDEX.md + current-state.md 合计 ≤200 行，不要全库通读。任务卡只读命中的那份分册；界面任务收口按 `docs/design/ui-baseline.md` 逐行打勾，动效按 `docs/design/motion-spec.md` 的编号打勾。

## 2. 架构一页

```
karzsland.exe（单进程，三态，决策 #21/#28）
│  默认：egui GUI，进程内直调核心层，【零监听】
│  GUI + 设置开关开：附带监听（KARZS_PORT）——边用界面边让 agent 接的唯一通道
│  karzsland serve：显式无头模式，【永不弹窗】，纯 HTTP（端口 KARZS_PORT）
│
├─ kz-core    领域层（纯函数零 IO）：模型/规则/%%编解码 + load_official_from_reader（决策 #27）
├─ kz-store   存储层：打开数据源交给 core 解析 + 用户库(userdata/user.db) + 迁移 + 副本
├─ kz-render  离屏合成层：卡组图 PNG / DIY 卡面渲染 / PNG 编码（纯像素零 GUI；2026-12-19 批 5b 自 kz-media 拆出）
├─ kz-media   图像层：egui 缩略图 LRU 纹理管线（依赖方向：被 app/api 调用）
├─ kz-api     可选 HTTP 适配器（axum /api/v1 + utoipa）——默认不启动
├─ kz-sw      渲染层：软渲染器——建窗、帧驱动、CPU 光栅化、内存光栅出口、诊断计数 + 设计 tokens 与白板离屏渲染（2026-12-20 批 5d-2 自 kz-app src/sw 搬出；2026-12-20 决策 #136 白板渲染链自 kz-app 下沉）
└─ kz-app     egui GUI（bin: karzsland）
   └─ src/shell/  winit 事件循环 + App 构造 + 帧后处理（2026-12-20 批 5d-1 自 sw/mod.rs 迁入）
```

**依赖方向（单向，不许反向）**：`kz-app → {kz-core, kz-store, kz-media, kz-render, kz-sw}`；`kz-api → {kz-core, kz-store, kz-media, kz-render, kz-sw}`（导出卡组图与图片嗅探经 kz-render——决策 #131 修订 #45；CardSource 资产源装配仍走 kz-media；白板 PNG 导出经 kz-sw 的白板离屏渲染——决策 #136）；`kz-sw → {kz-core, kz-media, kz-render} + {egui, winit, egui-winit, softbuffer, rayon, image}`（决策 #136 修订「零 kz 依赖」：屏显帧渲染路径仍零 kz 依赖，白板离屏渲染——画布绘制 / 设计 tokens / 导出编排——依赖下三层）；kz-core/kz-store/kz-render/kz-media 之间零互相依赖（core 依赖谁都不依赖）。**`kz-render` 不依赖 egui 与任何 kz crate**（纯像素合成边界由编译器守住；kz-media 仅 dev-dependencies 借 `encode_png_rgba` 造测试夹具，不进生产依赖图）。

**平台无关纪律**（移动端复用的前提）：core/store/render/media 不碰平台 API；路径/时钟/随机数注入；文件系统走 store 的 trait。

全量范围（白板 / 数据分析 / DIY）的模块归属见 tech-design §9.1（2026-12-09 复审通过）；第二批改进的设计点（动效公共件、键位表、全局搜索、卡组图布局规则、两个外部资源目录）见 §9.6。

`App` 结构体、超 300 行函数等结构性债务的现状与拆法草案见 `docs/tech/debt.md`（决策 #129：本次不拆、只写明状态）。

## 3. agent 接入方式（决策 #21——尽可能不依赖 127.0.0.1:8787）

| 优先级 | 方式 | 说明 |
|---|---|---|
| 首选 | **进程内库调用** | 写测试 / 小工具直接 `use kz_core::…`——领域层是纯函数，不需要起任何服务 |
| 次选 | `karzsland serve` 显式无头模式 | 需要跨进程（脚本/外部工具）时才起 HTTP；端口 `KARZS_PORT`；契约见 `docs/tech/api-contract.md` |
| 未来 | FFI（UniFFI 生成 Kotlin/Swift 绑定） | 移动端壳用，v2 启用；现无桥接 crate，平台无关纪律见 `clients/INDEX.md` |

**8787 是旧库遗留**：新项目默认不监听任何端口；GUI 模式永远无网络。任何新代码不得引入「启动即监听」的行为。

## 4. 常见任务配方

| 任务 | 步骤 |
|---|---|
| 加一个 API 路由 | kz-api routes 加 handler（utoipa 宏注解）→ 更新 `docs/tech/api-contract.md` → 加契约测试 → `cargo nextest run` |
| 加一个 UI 页面 | kz-app/pages 新页面 → 样式只进 kz-sw 的 `style.rs`（设计 tokens 唯一落点 = `crates/kz-sw/src/style.rs`，kz-app 侧 re-export 垫片引用路径不变——决策 #136；动效时长也在这里）→ 动效只用 `widgets/anim.rs` 的公共件，别处不写动画 → 对照 `docs/design/ui-baseline.md` 逐行打勾、动效规范对应编号打勾 → 产品文档验收标准的对应条目点验 |
| 加一个数据字段 | **只改 kz-core 的 Card serde 模型**（单点）→ 快照测试更新 → data/INDEX 记字段来源 → 不许在 API/UI 层各自造字段名 |
| 改卡组规则 | kz-core rules → golden 测试同步 → **decisions/ 目录记一条**（带放弃方案）→ 产品文档验收对应条目改 |
| 加筛选/排序 | 内存索引在 kz-core loader 建；UI 状态在 kz-app 页面内；不进 store |

## 5. 硬性禁区

- `data/` 官方数据**只读**（改数据走旧库流水线 + 拷贝，见 data/INDEX）；卡图容器 `data/cards.zip` 条目文件名 = 卡牌 ID，**永不改名**
- `data/` 整个目录**只读无例外**（纯官方数据，决策 #29）；程序唯一可写区是用户数据目录（开发机 `local/userdata/`、便携版 exe 旁 `userdata/`、安装版 `%LOCALAPPDATA%\Karzsland\userdata/`，旧名 `用户数据_user` 存在则沿用；user.db/备份/缓存/日志）——user.db 结构变更必须走 store 迁移机制，测试用临时目录，不许碰真实库
- 旧库（根见本机路径表 `paths.legacy_db_dir`）是只读参照，不许改动
- 两个外部资源目录也是只读参照，不拷贝、不改动：公式原件（根见本机路径表 `paths.formulas_dir`）、diykard 原件（根见本机路径表 `paths.kards_diy_dir`）
- `AGENTS.md` 保持 ≤120 行（知识进 docs/，不往里堆）
- crate 依赖方向见 §2，禁止反向依赖与 crate 间横向依赖（core/store/render/media 互不依赖；sw → {core, media, render} 单向——决策 #136；render 另有不依赖 egui 的硬边界）

## 6. 常用命令

| 目的 | 命令 |
|---|---|
| 编译检查 | `cargo check` |
| 全部测试 | `cargo nextest run` |
| 单测观察 | `bacon nextest`（保存即跑） |
| lint | `cargo clippy --workspace`（CI 按 warning 处理） |
| 格式 | `cargo fmt` |
| 跑界面 | `cargo run -p kz-app` |
| 无头接口 | `cargo run -p kz-app -- serve`（或 `karzsland serve`；默认关，端口 KARZS_PORT） |
| 编译产物清理 | `cargo clean`（全清）；轻清删 `target/debug/incremental`；D 盘 <30G 必清 |
| 数据更新 | 见 `data/INDEX.md`（旧库流水线 → 拷贝 → 重跑字体子集 → 重启） |

## 7. 文档维护责任

- 每轮收尾：任务分册状态 + `current-state.md` 同步（按日进度流水已取消），两道校验后按文件精确 add、commit、push（决策 #107）
- 架构级决策（不可逆/影响多处）：追加 `docs/decisions/`（一条一个文件，见 INDEX），**必须带放弃的方案**
- 碰到新坑：追加 `docs/gotchas.md`
- API 字段变动：先改 `docs/tech/api-contract.md` 再动代码

> 变更记录：2026-12-19 批 5b——接口层改经 `kz-render` 导出图片（原决策 #45 的依赖方向随之调整，后经决策 #131 落档）；`kz-media` 职责收窄为 egui 纹理池 / worker 池 / 缩略图缓存。
> 2026-12-20 批 5c——`kz-store` 的 DIY 数据层由单文件 `diy.rs`（3,649 行）拆为目录模块 `src/diy/`（`crud` 五表读写 / `files` 图片落盘 / `zip` 导入导出，`mod.rs` 再导出）；对外 `kz_store::diy::…` 路径、依赖方向、表结构均不变。
> 2026-12-20 批 5d-2——软渲染器自 `kz-app/src/sw` 整体搬为独立 crate `kz-sw`（建窗 / 帧驱动 / CPU 光栅化 / 内存光栅出口 / 诊断计数）；`kz-sw` 零 kz 依赖，依赖方向行与 §5 禁区行随本轮更新。
> 2026-12-20 批 6——依赖方向括注与平台无关纪律改定稿表述（决策 #130–#133 落档后复核）；FFI 维持「现无桥接 crate」（#130）；新建 `docs/tech/debt.md`（#129）。
> 2026-12-20 决策 #136——白板离屏渲染链（画布绘制 + 导出编排 + 设计 tokens）自 kz-app 下沉 kz-sw；kz-api 新增 kz-sw 依赖边，白板 `format=png` 导出从恒 501 翻成正式实现；依赖方向行、§4 tokens 落点行与 §5 禁区行随本轮更新。
