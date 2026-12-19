---
最后核对：2026-12-20
状态：✅ 维护中（结构性债务盘点；拆分与否由决策 #129/#99 管辖）
---

# 技术债清单 · debt

> 一句话用途：本次仓库重构按决策 #129 刻意不拆的高风险结构，逐项写明现状、拆法草案与回归面——读者 = 后续动手拆的会话，不用重新盘点就能开工。
> 核对基准：全部数字截至提交 54462e2（2026-12-20，批 6 ADR 落档后）。**行号会漂**：定位一律用「文件 + 函数名 grep」，不要按行号跳。
> 排期口径：各项均属决策 #99 的 C 轮（大文件拆分）候选，插入执行需需求方点头（#129）；本文只写状态，不排期。

## 清单总览

| # | 债务 | 位置 | 规模 | 风险 |
|---|---|---|---|---|
| 1 | `App` 结构体（god object） | kz-app `app.rs` | 4,417 行 / 57 字段 / 单 impl 块 72 方法 | 高（回归面最大） |
| 2 | 超 300 行函数 10 个 | 见 §2 表 | 最长 727 行 | 高 |
| 3 | 手写排序与 kz-core 语义重复 | kz-app `pages/deck_edit/list.rs` | 约 23 行 | 低 |
| 4 | 国家集常量住在页面模块 | kz-app `pages/deck_new/mod.rs` | 2 常量 + 跨页引用 3 处 | 低 |
| 5 | 分析页跨页内嵌帮助内容 | kz-app `pages/analysis/params.rs` | 1 处调用 | 低 |
| 6 | 壳层 `shell/mod.rs` 是否再分 | kz-app `src/shell/mod.rs` | 483 行 | 低（可不动） |
| 7 | `Renderer::frame` 单函数 12 步 | kz-sw `frame.rs` | 171 行 | 低（可不动） |
| 8 | 卡组库页大文件 | kz-app `pages/decks/mod.rs` | 1,795 行 | 中 |

## 1. `App` 结构体（god object）

**现状**：`crates/kz-app/src/app.rs` 共 4,417 行；`pub struct App`（L339 起）57 个字段，其中 47 个 `pub`、10 个私有（`cards_export_target` / `pending_confirm` / `daily_backup_rx` / `daily_backup_join` / `editor_on_page` / `board_on_page` / `window_size_saved` / `clipboard` / `diy_import_rx` / `diy_import_progress`）；单 `impl App` 块 L801–4019 含 72 个方法；另有文件级自由函数 22 个、内联测试 fn 18 个。旧盘点（决策 #129 时点）的「89 方法 / 27 个文件直接赋值」与现码不符：批 5 前后方法数均为 72，直接以 `app.<字段>` 形式访问字段的文件现为 6 个（`app.rs`、`shell/mod.rs`、`tests/analysis_page.rs`、`tests/snapshots/harness.rs`、`tests/snapshots/home.rs`、`tests/state_persistence.rs`）；`kz-app/src` 内带内联测试且引用 `App` / `build_app` 的源文件 11 个，全 workspace 带内联测试的 src 文件 60 个。

字段按职责分组草案（57 = 10+10+6+19+9+3）：

| 组 | 字段 | 数 |
|---|---|---|
| 路由与全局 UI | route、top_bar、toast、confirm、pending_confirm、hotkeys、reduce_motion、precise_input、topbar_stats_shown、clipboard | 10 |
| 数据源与存储 | data、diy、state、official_version、store、today_card、daily_backup_rx、daily_backup_join、startup_recovery、startup_decks_error | 10 |
| 媒体与纹理 | icon_dir、media、card_images、wall_cards、shots_dir、home_evicted | 6 |
| 各页状态 | cards、home、decks、decks_page、deck_new、deck_cover、deck_trash、pack_export、pack_report、settings_page、deck_join、board_join、deck_edit、board、analysis、diy_editor、diy_import_rx、diy_import_progress、cards_export_target | 19 |
| 窗口与运行时 | first_frame、window_hwnd、start_window_size、window_size_saved、editor_on_page、board_on_page、dev_shot_pending、dev_shot_frame、dev_burst | 9 |
| 诊断 | perf_log、perf_frame_count、perf_last_report | 3 |

**为什么是债**：页面状态、数据源、窗口运行时、诊断计数混在一个结构体，任何页面改动都在 4,400 行文件里定位；字段多为 `pub`（T95 起测试直接驱动同一份结构），拆字段会同时波及 src 与集成测试。

**建议拆法**（第一步具体到可执行）：按上表逐组成子结构体（如 `AppPages` / `AppRuntime`），App 保留同名字段委托访问，外部 `use` 路径不变——纯机械搬家，编译器兜底。第一步 = 先拆「诊断」组（3 个字段，唯一消费方是 `report_perf` 与 KARZS_FPS 报表，改动面最小）验证流程，再拆「窗口与运行时」组。禁止一次拆多组。

**回归面与门禁**：77 张黄金快照（`tests/snapshots/`，一律 nextest）+ kz-app 内联测试 + `tests/` 11 个集成测试文件全量重跑；性能口径按决策 #133 成对交替实测（新旧探针各 ≥3 完整场景，cards / decks / diy 三页 P50 帧间隔与 draw_ms 比值 ≤1.05）。快照失败先分清是搬家还是拆分（#129 的定责理由）。

**前置依赖与顺序**：排在 §2 长函数抽方法之后（先让 72 个方法变薄，拆字段时方法体已按页归位）；动手前按约定立 ADR（带放弃方案）。

## 2. 超 300 行函数（10 个）

全 workspace `crates/*/src` 非测试代码，按行数降序（批 5c 拆 diy.rs 后重新盘点，比决策 #129 时的 8 个多 2 个——`step` 与 `compute` 此前漏计）：

| 位置 | 函数 | 行数 | 做什么 | 能否按阶段切 |
|---|---|---|---|---|
| kz-app `pages/decks/mod.rs` | `show` | 727（L236–962） | 卡组库整页：顶栏动作、筛选状态机、网格/列表双视图、续玩卡、彩蛋、请求分发 | 能——网格/列表/动作面板已是文件级自由函数，主流程再抽「筛选状态应用」「请求分发」两段；第一步抽列表视图块成 `list_view(...)` |
| kz-app `pages/cards/sidebar.rs` | `sidebar` | 491（L17–507） | 卡牌库左侧筛选栏：国别/费用/类型/稀有度多段选择与重置 | 能——按筛选维度分节；第一步抽「单行多选按钮组」（`impl DecksPage::seg` 同款件） |
| kz-store `diy/zip.rs` | `diy_zip_import` | 482（L202–683） | DIY 包导入：读 zip、查重改号、旧版式换算、事务落库失败回滚 | 能——读包/换算/落库三段；第一步抽旧版式换算段（纯函数，配单测） |
| kz-app `pages/diy/left.rs` | `mid_sections` | 402（L563–964） | DIY 编辑器左栏中部区段：属性/技能等表单分节 | 能——按表单分节；第一步抽属性节 |
| kz-app `app.rs` | `dispatch_page` | 394（L1896–2289） | App 页面路由分发到各页 show 并处理跨页请求 | 能——每条 Route 一个 arm；第一步把 deck_* 系 arm 抽成同组方法 |
| kz-app `pages/board/tools.rs` | `tools_panel` | 388（L172–559） | 白板右侧工具面板（画笔/图形/导出等） | 能——按工具组分节；第一步抽导出组 |
| kz-app `pages/board/mod.rs` | `show` | 360（L405–764） | 白板页整页绘制与画布交互 | 能——顶部条/画布/浮层三段；第一步抽画布段 |
| kz-app `pages/board/interact.rs` | `step` | 343（L151–493） | 白板拖拽/框选交互状态机单步推进 | 谨慎——状态机分支耦合；先补状态转移表注释再按状态拆 |
| kz-app `pages/cards/detail.rs` | `detail_panel` | 319（L8–326） | 卡牌详情浮层（属性/关系/获取途径） | 能——按浮层分节 |
| kz-core `analysis/compute.rs` | `compute` | 302（L477–778） | 分析引擎核心：按参数计算命中/期望等输出 | 谨慎——公式连续体，拆段必须保数值口径；第一步抽「配对统计」子段并配 golden 对拍 |

**为什么是债**：单函数超 300 行意味着一次 review 无法完整覆盖、任何插入点都要通读全函数；其中页面 `show` / `dispatch_page` 与 §1 拆字段互相放大（方法越长，字段分组越难）。

**回归面与门禁**：改动 kz-core `compute` 走 golden 测试对拍（数值零漂移）；页面函数走对应快照 + nextest 全量；白板交互改后按 #133 口径跑性能交替实测。

**前置依赖与顺序**：`dispatch_page` 先行（在 app.rs 内、不改字段结构）；`compute` 与 `diy_zip_import` 独立可并行；页面 `show` 系列在 §1 拆字段之前做。

## 3. 结构性债务三处（2026-12-20 重新核实，均仍成立）

### 3.1 手写排序与 kz-core 语义重复

**现状**：`crates/kz-app/src/pages/deck_edit/list.rs` L654 起手写「费用升序 + 名称」比较器（`cost().cmp(&cost()).then_with(name)`），并派生 CostDesc / Type / Rarity 三个变体。
**为什么是债**：kz-core `deck.rs` 已有同语义的排序口径（`entry_key` / `sort_for_library`），两处口径将来改规则（如 #32 可构筑性影响排序）会漂移。
**建议拆法**：比较键下沉 kz-core（`pub fn entry_sort_key(card) -> (u8, String)` 一类），页面只消费；第一步 = 在 kz-core 补键函数 + 单测，页面改调用后删手写段。
**回归面与门禁**：卡组编辑页快照 + kz-core 单测；排序结果与现行为逐项一致（旧新顺序数组对拍相等）。
**前置依赖**：无。

### 3.2 国家集常量住在页面模块

**现状**：`MAJORS` / `MINORS`（主国/盟国候选，样机实值序）`pub const` 在 `pages/deck_new/mod.rs` L30/L38；`pages/decks/mod.rs` 跨页引用 3 处（L319、L324、L367，`crate::pages::deck_new::MAJORS` 全路径）。
**为什么是债**：业务常量（哪个国家能当主国）不是「新建卡组页」的私有物，住在页面模块让卡组库页反向依赖兄弟页面，规则改动要进 UI 文件。
**建议拆法**：常量迁 kz-core（`Nation` 旁边，规则层归属）；`deck_new` / `decks` 改 `use kz_core::…`。第一步 = kz-core 加常量 + 页面 use 改写（编译器兜底，机械改动）。
**回归面与门禁**：nextest 全量；快照零变化预期（常量值逐字不变）。
**前置依赖**：无。

### 3.3 分析页跨页内嵌帮助内容

**现状**：`crates/kz-app/src/pages/analysis/params.rs` L549 调 `super::super::help::guides(ui, &mut open)`——帮助模块的内容被分析页直接内嵌。
**为什么是债**：页面模块横向依赖（analysis → help），帮助内容改动会波及分析页编译与快照。
**建议拆法**：`guides` 抽成 widgets 层或共享 `help` 公共件（两页共同消费）；第一步 = 把 `guides` 连同其静态数据移到 `widgets/help.rs`，两页改 use。
**回归面与门禁**：帮助页与分析页快照重跑（视觉零变化）。
**前置依赖**：无。

## 4. 本次重构新留下的评估项（结论：可暂不动）

### 4.1 壳层 `shell/mod.rs`（483 行）

**现状**：`crates/kz-app/src/shell/mod.rs`（批 5d-1 产物）：`SwApp::new` 97 行构造链（L57–154）、`draw` 174 行（L188–362，含帧后处理三段）、`SwHost`（ApplicationHandler 五回调）、`run` 入口。
**评估**：职责单一（宿主壳：建窗 → 装配 App → 每帧驱动 → 退出落盘），步骤间靠注释分界，拆分的收益低于 #132 那类职责混杂文件。**结论 = 保留；若 §1 拆 App 时 `SwApp` 持有物变化，顺带把帧后处理三段抽成函数即可，不单独立项。**

### 4.2 kz-sw `Renderer::frame`（单函数 12 步）

**现状**：`crates/kz-sw/src/frame.rs` L109–279（171 行）单函数承担一帧 12 步：run_ui → 平台输出 → 纹理 apply/clear → 视口命令 → Close 早退 → 零尺寸早退 → tessellate → surface/buffer → rayon 行带光栅化 → damage 判定 → present（全刷/局部） → previous 记录与 FrameInfo；五段 seg 测量点（ui/tex/tess/mesh/present）与解耦前同位。
**评估**：线性管线、步序即注释、early return 语义（Close/零尺寸）依赖全程上下文；拆开需跨 `tex` / `viewport_info` / `surface` / `previous` / `stats` 五个字段传状态，收益低。**结论 = 保留；唯一值得单独抽的是光栅化段（rayon 行带块）成 `rasterize_into(...)`——仅当 kz-api HTTP PNG 导出拍板放开（见 §5）需要离屏复用时再做。**

## 5. 待办（非债，单列）

- ~~**kz-api HTTP 侧 PNG 导出恒 501**~~：**已清偿（2026-12-20，决策 #136）**——白板离屏渲染链下沉 kz-sw 后实装 `format=png`（200 + PNG），空白板 409 / 无资源 503；契约与冒烟见接口契约第 5 册「导出」节。§4 frame 的「仅当导出放开再抽 rasterize_into」条款：导出已放开、离屏复用已由 kz-sw 内存光栅出口承担，该抽取不再是前置需求。

## 6. 其它有证据的债务（盘点中新增，1 条）

### 6.1 卡组库页大文件 `pages/decks/mod.rs`（1,795 行）

**现状**：单文件 = `show` 727 行方法 + `paint_*` 系列文件级自由函数 6 个（100–210 行，最大 `paint_deck_card` 208 行）+ 常量区；页面状态（`DecksPage`）与绘制职责同文件。
**为什么是债**：属决策 #99 C 轮「大文件拆分」的典型对象；批 5a 归位后 `decks/` 目录只有 `mod.rs` 一个文件，拆分空间现成（`grid.rs` / `list.rs` / `panel.rs` 按绘制件分）。
**建议拆法**：纯搬运自由函数到子文件（`mod.rs` 再导出），同 #132 口径；第一步 = 先搬 `paint_deck_card` + 其私有辅助（`blend` / `dashed_rect`）到 `grid.rs`。
**回归面与门禁**：卡组库快照 + nextest 全量；搬运前后逐字一致（多重集比对，同 #132 验法）。
**前置依赖**：与 §2 的 `show` 瘦身配合做（先搬自由函数再抽主流程）。

## 建议的动手顺序

1. **§3 三处结构性债务先行**：改动小、互相独立、回归面窄（快照 + 单测半天级），且都不碰 App 字段；做完即清掉所有跨页横向依赖。
2. **§2 长函数**：`dispatch_page` → `decks show` + `decks/mod.rs` 搬运（§6.1 一并）→ 其余页面函数 → `compute` / `diy_zip_import`（数值与事务类放最后，配对拍）。
3. **§1 App 拆字段收尾**：方法变薄后按组迁字段，一次一组、先诊断组；动手前立 ADR。
4. **§4 两项不动**；§5 待办等拍板。任何一步动手前先按约定立 ADR（带放弃方案），性能口径一律成对交替实测（决策 #133）。
