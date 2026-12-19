---
最后核对：2026-12-19
状态：✅ 随发现追加
---

# 已知坑 · known-pitfalls

> 格式：现象 → 原因 → 解法；新坑追加在对应主题节表尾。书写约定：裸 `#N` 指决策，引用坑一律写「坑 #N」。

## 本文件结构

124 条历史坑按主题分节（编号保持原序，不重排不改字）；末节为重构实踩新坑：

- [构建与环境](#构建与环境)（12 条）
- [测试与快照](#测试与快照)（31 条）
- [取证与性能口径](#取证与性能口径)（15 条）
- [渲染与像素](#渲染与像素)（10 条）
- [界面与交互](#界面与交互)（27 条）
- [数据与存储](#数据与存储)（13 条）
- [字体与素材](#字体与素材)（11 条）
- [发布与上传](#发布与上传)（3 条）
- [文档与协作](#文档与协作)（2 条）
- [仓库重构实踩（2026-12-19）](#仓库重构实踩（2026-12-19))（#125–#140）

## 构建与环境

脚本编码、构建与测试口径、批量改码与大文件拆分。

| # | 坑 | 解法 |
|---|---|---|
| 6 | 长脚本接 `\| head` 在 Windows 缓冲下可能 OSError EINVAL 崩掉后半段（旧库 T37 实际事故） | 长脚本不接管道 head；要抽查用输出重定向再单独读文件 |
| 7 | 中文路径下个别工具（ImageMagick freetype）读不到文件 | IM 类工具走 ASCII 短链（见本机路径表 `paths.ai_tools_dir`）；cargo/rustc 实测无碍 |
| 8 | CRLF/LF 混用会让 diff 噪声爆炸 | 仓库已设 `core.autocrlf=false`；新文件统一 LF |
| 17 | **中文 Windows 脚本编码**：cmd 按 ANSI/GBK 解析 `.bat`（UTF-8 中文注释/echo 被拆成乱码命令，实测发生）；PowerShell 5.1 读无 BOM 的 UTF-8 `.ps1` 同样乱码 | `.bat` 一律 ASCII-only（启动卡兹大陆.bat 有注释提醒）；`.ps1` 含中文必须带 UTF-8 BOM；bat 引用中文_英文命名的脚本时用运行时通配解析、不写中文字面量 |
| 20 | **`cargo check` ≠ `cargo build`——跑 exe 验证前必须 build**（2026-12-09~10 三次误判同源）：check 只到元数据，exe 还是旧代码；旧实例/旧 release 的行为被当成新代码的 bug（Ctrl+S「无反应」实为 release 旧、散文件缓存实为旧 exe 在跑） | 改码后的实机验证流程固定为：`cargo build -p kz-app` → **杀掉全部旧实例**（`tasklist` 确认）→ 再启动；多实例并存时按 PID 区分（`Get-Process -Id`） |
| 33 | **debug 口径性能会严重误导**（QOI 试验实测）：QOI 预热 debug **187s** vs release **4s**（7 倍假象）——image/qoi 这类逐像素字节循环在无优化构建下惩罚远高于 JPEG 的 DCT 路径，JPEG 自己反而不明显 | 性能预估、A/B 对比一律用 **release 构建**；debug 只用于功能验证与带日志的诊断，debug 数字禁止写进任何验收/决策文档 |
| 46 | **批处理脚本对同一文件「多处替换 + 追加」各自从原文算，后写覆盖先写**（补记六十四轮文档同步踩到）：edit 与 append 生成两份独立全文，落盘时 append 版把 edit 版覆盖，状态行等多处编辑静默丢失，下一轮才暴露 | 同一文件的多处改动必须在内存里串行累积后再一次性落盘；落盘后抽查关键行确认编辑真的在 |
| 64 | **按行号切大文件里的「方法」和「自由函数」会连带切坏 `impl` 骨架**（C 轮 cards 实踩）：`impl CardsPage` 里最后一个方法在 899–1212、`impl` 收尾 `}` 在 1213；按 899–1213 切走就等于把收尾括号一起带走（报 "unclosed delimiter" 在 1000 行外）；方法挪到新文件还得补回 `impl CardsPage { … }` 包裹；`pub(super)` 必须插在缩进之后（`    pub(super) fn …`），写在行首会变成非法语法。同一次还因为切了重叠区间把 `attr_pair`/`opt_str` 复制成两份。 | **一次只切一个模块**，切完立刻 `cargo check`；切之前先 `grep -n "^\s*fn \|^impl \|^}"` 确认「方法属于哪个 impl、impl 的收尾在哪一行」；方法块用「从签名到对应缩进的 `}`」配对切，不要按估算行号一刀切 |
| 65 | **按行号批量删除区间必须降序执行**（C5 sw 拆分实踩）：脚本里 `[(948,965),(481,573),(177,379),(574,946),…]` 乱序执行 `del lines[a:b]`，先删中间块后，后面区间的行号整体错位——`raster` 段没被删干净、在 mod.rs 里留了一份（编译报 unclosed delimiter 才暴露，位置距错点 300 行） | 一个文件多处切分时：列出全部区间 → `sorted(ranges, reverse=True)` → 再逐个 `del`；切完先 `cargo check` 再看行数（拆分前后总行数差应 ≈ 新增文件头/impl 包裹的几十行） |
| 66 | **`tests/<name>/` 目录既是测试模块目录又是黄金图目录——`rm -rf` 会连入库资产一起删**（C8 拆分实踩）：把 `tests/snapshots` 整个删掉重建，38 张 `.png` 基线一并消失，首跑报 Missing snapshot；黄金图是入库资产（决策 #55②），删除前不在 %TEMP% 保护范围 | 拆分测试目录前先 `git ls-files crates/kz-app/tests/<dir>` 确认目录里有入库资产；误删用 `git checkout -- <dir>` 恢复（未入库的 `.new.png` 另删）；模块目录与基线目录同处是现状约定，别随手清空 |
| 67 | **`cargo check --workspace --all-targets` 会用到过期的 kz-core rlib，单包检查却是绿的**（C 轮开工基线实踩）：报 `cannot find function cap_cards in module kz_core::deck`，`cargo check -p kz-app` 与 `-p kz-core` 均通过；`cargo check -p kz-core` 重编后仍不复用给 workspace 单元，最终 `touch crates/kz-core/src/deck.rs` 才强制重建、全绿 | 基线门禁先跑 `--workspace --all-targets`；出现「某 crate 找不到明明存在的函数/类型」且单包检查正常 → 先 `touch` 该 crate 的源文件强制重建再判断，不要改代码迁就报错 |
| 68 | **拆分方法时把返回值的尾表达式留在 `#[cfg(debug_assertions)]` 下 = release 编译不过而 debug 全绿**（C 轮收尾实踩）：C1 从 `ui()` 切出的 `splash()` 以 `#[cfg(debug_assertions)] true` 结尾，release 下 cfg 掉后函数返回 `()`，`cargo check -p kz-app --release` 报 E0308（debug 的 `check`/`nextest`/clippy 全部绿，release exe 从 C1 起就编不出来） | 拆分带返回值的方法后**必须额外跑一次 `cargo check --release`**（门禁四件套：check / nextest / snapshots / clippy 都是 debug）；`cfg(debug_assertions)` 只用于调试钩子，不要挂在决定返回值/主流程的表达式上 |
| 139 | **搬文件保引用路径的 re-export 垫片写 `pub use kz_sw::style;`（模块名 re-export）不等于把符号并入本模块**（#136 白板渲染链下沉实踩）：`crate::style::X` 解析到 kz-app 的 `style` 文件模块本体（内容只有一条 use），报 1266 个 E0425「cannot find value in module style」——模块名 re-export 只产生 `crate::style::style::X` 这条深层路径 | 垫片要用 glob：`pub use kz_sw::style::*;` 把符号并入模块本体，`crate::style::X` 才解析得到；搬完跑 `cargo check --workspace --all-targets`（垫片影响全部引用方，单包 check 不够） |
| 140 | **`check_sync.ps1` 按 `git ls-files --cached`（索引清单）读工作区文件**（#136 实踩）：文件搬移未提交期间（工作区已删、索引里旧路径还在）校验②对旧路径报 FileNotFoundException，看起来像脚本坏了 | 文件移动先提交 rename、再跑校验②；校验报「找不到文件」先 `git status` 看有没有未提交的 rename，不要改脚本迁就暂态 |

## 测试与快照

kittest 交互步长与事件、快照基线确定性、临时库与并发。

| # | 坑 | 解法 |
|---|---|---|
| 35 | **kz-media 自建 worker 池的异步加载不受 kittest 等待机制管辖**（T95 实测）：`wait_for_pending_images(true)`（默认即开）只追踪 egui 内置 load 机制——kz-media 纹理走自建线程池，headless 快照时卡图加载进度每遍不同 → 真卡图基线第一遍生成、第二遍就 diff（official/mixed 实际发生） | 快照测试构造时把卡图目录指向**不存在的路径**（`build_app_with` 的 `media_img_dir = Some(空路径)`）→ failed 集机制（条目 29）全灰底瓦片 → 基线 = 确定性布局骨架；快照绑布局不绑卡图内容 |
| 36 | **egui label 在 accesskit 树中的形态 = role Label + value，没有 label 字段**（T95 探树实测）：`get_by_label` / `get_by_label_contains` 匹配的是 label 字段，侧栏组题（「国家」「费用」等 8 组）全是 Label role 节点、文本在 value——按 label 查恒空，误判「不可达」 | 组题可达性断言按 **value 匹配**（`Node::value()`）；「accesskit 树查不到」先探树看实际形态再写断言（`get_all_by_label_contains("")` + Debug 打印即探树）；自绘交互元素才需要补 WidgetInfo |
| 37 | **kittest 的时钟与事件和默认值差很多**（T29 实测踩坑）：`Harness` 默认每步 0.25s、最多 4 步；`step()` **一步只送一个事件**——点一下 = 移动 / 按下 / 抬起共 3 步，按一次键也是多个事件分多步送；egui 悬停提示延迟 0.5s。照默认值写交互测试 = 点了没反应、提示没出现、动画 settle 不了 | 交互测试的 harness 显式 `with_step_dt(1/60).with_max_steps(2000)`；点击 / 按键后用 `run()` 或按事件数 `run_steps`；等提示至少 30 步；动效中间帧用「把起点往回拨」的办法拍确定性帧 |
| 38 | **kittest 未绘制处是透明黑，且「既有测试全绿」≠「新功能被测到」**（T29 交接降级根因）：wgpu 渲染器清屏色是透明黑，没画到的地方在黄金图里像黑底——不是缺陷（软渲染实机每帧清成白底）。更要命的是 T29 当初「106/106 + clippy 0」就标了 ✅，但星标 / Delete / 确认浮层 / Esc 没有一条测试点过，补测当场抓到 6 处问题（Delete 键根本没映射） | 黄金图看到黑底先查像素 alpha；每个交互任务**必须带真点击 / 真按键的测试**，自绘按钮补无障碍标签（读屏也需要）测试才找得到；写库路径用临时用户库真落库再回读 |
| 42 | **kittest 的「带修饰键事件」会在事件之后自动松开修饰键**（F11 连拍实装时踩到）：`event_modifiers` / `key_*_modifiers` 入队的是「修饰键按下 → 事件 → 修饰键松开」，拿来测「按住」下一帧就被判成松手；另外修饰键走输入状态，按键事件自带的 `modifiers` 字段不算数 | 测按住：单独 `h.event(ModifiersChanged(..))` 再发按键事件；连拍这类每帧请求重绘的状态用 `run_steps(n)`，`run()` 等不到静止会 panic |
| 45 | **kittest 快照在并行满载下偶发单测失败**（T33 轮全量 124 跑挂过一次 `overlays_close_from_current_progress`，0.01s 即 panic；单跑 3 次 + 全量 `--no-fail-fast` 重跑均绿） | 门禁以「单测复跑 + 全量不 fail-fast 重跑」双确认为准；偶发失败先复跑再排查，不急着改代码 |
| 48 | **测试样例的日期字段撞上 UTC 午夜 = 每天定时炸弹**（半像素轮实踩）：`decks_star_toggle` 切星标写库 touch `updated_at = Utc::now()`，卡组卡信息条显示 UTC 日期——黄金图基线在 UTC 12-12 生成；北京时间 12-13 早上 08:00 = UTC 午夜，之后每次跑渲染日期变 12-13 → 稳定 diff 7 像素（恰是日期数字那块），且该测试此前所有「全绿」只说明**当时还没跨午夜** | 涉及 `now()` 写库 + 界面显示日期的快照测试，快照前把渲染缓存里的日期字段**固定回样例硬编码值**（该测试已修）；新写带时间显示的快照先问「UTC 跨午夜后还绿吗」；「稳定 diff 几个像素」先裁 diff 区放大看内容，再查机制 |
| 50 | **kittest 独立 Harness 默认没有字体**（T34 探针踩到）：kz-app 关了 egui `default_fonts`，裸 `Harness::new_ui_state` 一画中文/字母就 panic「No glyph … Installed fonts: []」 | 探针/独立测试照实机装字体：`.with_context_setup(\|ctx\| kz_app::style::install(ctx, kz_app::app::dev_fonts()))`；快照测试走 `build_app_ctx` 已自带，只有新起独立 harness 才会踩 |
| 51 | **kittest 快照里国家图标恒虚线空框**（T35 编辑器快照实踩）：①测试从首页起步时，首页 6 张大图先占满单 worker 的 icons 队列，国家图标排在后面；②kz-media 的 `icon_keys_with_prefix` 把 **pending 也算进去**（计数>0 不等于已落地）；③纹理在两次 poll 之间到达时，最后一帧的 shapes 已经生成，`h.snapshot` 直接渲染旧输出 | 快照 harness 起始页设为卡牌库（避开首页大图队列，`editor_harness` 先例）；等图标的测试用「走帧 + 小睡」循环后**再走一帧**把纹理画进输出；断言只看快照（或给 media 加只读 loaded 访问器），别拿 pending 计数当已加载 |
| 53 | **等图标只给 120ms 不够，`icon_keys_with_prefix` 会骗人**（T36 继续编辑卡快照实踩）：10×12ms「走帧+小睡」后 `icon_keys_with_prefix("sov_k")>0` 仍可能是 pending，`icon_len()` 还是 0，快照里灰图标整块空白；加长到 30×20ms（≈600ms）后才稳定落地 | 断言用 `media.icon_len() > 0`（只读 loaded）或直接看快照；等待循环给足 ~600ms 并保留「再走一帧」；`icon_keys_with_prefix` 只用于驱逐断言，不当加载完成证据 |
| 54 | **拖拽落点不能按布局常量反推坐标**（T37 测试实踩）：页脚 y 反推的清单底写成 708，运行时 `list_rect` 实际底 = 698（视口 = footer_y − 10），指针放在 700 被判定「清单外」，自动滚动照跑但松手不加入 | 投放 / 边缘滚动 / 落点线一律用**上一帧记录的真实 `list_rect`**；测试里落点从目标行的无障碍 rect 取（`减少 X` 的中心），不要按 794/76 等常量算；另：整张瓦片的 click 件压在拖源上时，kittest 从 click 件中心起拖仍能命中下层的 drag 源（手势类型不同），但拖源要用独立 Id，别复用 click 件的 Id |
| 55 | **kittest 按 label 找 TextEdit 会撞上表头上方的同名文本节点**（T38 名称测试实踩）：`get_by_label("卡组名称")` 同时命中一个文本节点与 TextInput，直接 panic「multiple nodes」；想靠点普通按钮让输入框失焦时，按钮的 label 又未必在无障碍树里（`列表` 找不到） | 输入框用 `get_by_role_and_label(Role::TextInput, "卡组名称")` 精确定位；失焦提交用 `key_press(Key::Tab)` 移走焦点（egui TextEdit 失焦即 `lost_focus`），别依赖点某个可选按钮 |
| 57 | **`cargo test` 并行跑快照二进制 = wgpu 设备并发创建，进程直接 STATUS_ACCESS_VIOLATION**（T39 重生成黄金图实踩）：`cargo test -p kz-app --test snapshots` 起 9 个线程并行建 wgpu 设备，进程崩在 `0xc0000005`，已生成的图只落一半 | 快照测试一律 `cargo nextest run`（`.config/nextest.toml` 已给 `binary(snapshots)` 配 `threads-required = "num-cpus"` 串行预算）；`cargo test` 只用来单跑单条 |
| 58 | **kittest 的 `.kittest-no-media` 假卡图根 = 所有卡图（含新加的 art 缩略）恒灰底**（T39 art 快照实踩）：`editor_harness` 传的是不存在的目录，缩略永远是灰块，快照无法证明「是插画不是整卡」；而真卡图根的 art 解码排在候选瓦片（28 张 × 几十 ms，debug）之后，固定 480ms 的等待还不够 | 需要看真图的快照另建 harness（`Some(data_root().join("卡牌图片_images"))`，不带 thumbs.zip）；等图用「走帧 + 小睡」循环 + 只读 `art_len()` 计数，上限放到 ~3s；黄金图里的行数 = 卡表去重行数（同一张卡多份只占一行） |
| 71 | **快照基线的「国家图标就绪态」漂移 + kittest wgpu `Wait timed out`**（T98 轮门禁实踩，与代码变更无关——stash 全部改动后 5 张照样失败）：①12:49 重建的基线截在 worker「占位态」（国家图标虚线框，偶发时刻），worker 更快完成就绪后 `deck_new_ready_125` 等 6 张稳定 diff——就绪是**稳定终态**，占位才是截早了的不稳产物，62/65 已重建为就绪态；②editor 三张长测试（art_thumbnails / cost_curve / yuzhou，23–30s + 真卡图批量纹理）kittest 内部 wgpu `PollError: The requested Wait timed out` 稳定超时，UPDATE_SNAPSHOTS 也跑不动（非竞争：串行单跑同样挂）；旧基线本身有效（12:34 生成、轻化轮验证过） | 跑快照门禁前确认机器空闲；6 张已重建为就绪态（若再遇同向 diff 先 stash 对照定责再动手）；wgpu 超时 3 张挂账治本 = harness 等 worker 清空再截帧（统一就绪态）或 kittest poll 超时配置，收口实机用截图核对这三张 |
| 72 | **`icon_keys_with_prefix` 含 pending，测「图标已落地」是假阳性**（T47 轮 `deck_edit_invalid` 实踩）：该计数 = icons 表 ∪ pending 集合（注释也写明「断言驱逐干净用」）——worker 队列被首页 art 大图堵住时 key 只在 pending 里，断言通过但格子仍画虚线空框。kz-media 已加 `icon_loaded(key)`（只查 icons 表）作「真落地」断言入口 | 测试等图标/纹理「就绪」一律用 `icon_loaded`；`icon_keys_with_prefix` 只用于「驱逐干净 = 计数为 0」的反向断言。store_harness 落点 = 首页的用例，拍快照前要轮询 `icon_loaded` 到真值（坑 #71 同族，2026-12-15 `deck_edit_invalid` 已按此修 + golden 重建为双图标就绪态） |
| 74 | **真实时钟时间戳进了显示面，快照基线必抖**（T50 轮 decks_trash_overlay 实踩）：浮层行显示 deleted_at 到分钟，测试软删用 now_iso() 真实时钟 → 分钟尾数每跑必变（基线「08:21」vs 复跑「08:20」2 像素 diff，单跑恒过、全量恒挂的假抖动） | 测试注入一切会**显示出来**的时间戳（deleted_at / created_at / updated_at）一律写固定值（如 2026-12-15T08:00:00Z）；now_iso() 只允许在实机路径与非断言辅助数据里用。判定特征：单跑过、全量恒挂、diff 是数字文本的一两位 |
| 75 | **快照 harness 临时库目录用固定名（pid+tag），跨进程会撞旧库**（T51 轮实踩）：`store_harness` 的临时库 = `kz-app-test-{pid}-{tag}`——上个测试进程 TempDbGuard 清理失败留下正常名残留 + Windows pid 复用 → 新进程 `let _ = remove_dir_all` 被吞（目录还开着删不掉）→ `Store::open` 打开**旧库** → 固定 id 样例（`d0`–`d6`）insert 撞 UNIQUE。此前偶发（坑 #45 族），2026-12-15 起串行也复现（`decks_delete_confirm_flow` / `one_px`） | 临时目录名一律带纳秒/单调序号防跨进程撞名（harness.rs 已修，kz-store tests/common 的纳秒版是正面先例）；遇「写入样例卡组 UNIQUE constraint failed」先查残留目录再怀疑代码；清理失败不能 `let _` 吞掉后继续用同名 |
| 78 | **快照拍在页面淡入开始之前 → 黄金图全黑、空白对空白恒过**（T47 `decks_list_view` 实踩，2026-12-15）：`goto_decks` 把切页时刻记在第 1.0 秒，而 `decks_harness_fast` 只 `run_steps(2)`（时钟 ≈0.03s）就 `snapshot`——`fade_alpha` 为 0、整页透明；`decks_list_view.png` 入库时就是全黑，T47 记的「快照固化列表形态」实际什么都没固化 | 拍快照前先 `h.run()` 让页面稳定（`run_steps(n)` 只用于动画取证）；**新黄金图入库前必须人眼看图**（空白黄金图会永远通过）；`goto_decks` 之后紧跟 `run_steps` 就拍的测试要逐个复查 |
| 79 | **闭包里 `let mut pick = None;` 赋值后没人读，rustc 不报**（T48 封面浮层实踩，2026-12-15）：点卡结果 `pick = Some(id)` 写在 `ScrollArea::show` 的闭包里，闭包外没有消费——`unused_assignments` 对闭包捕获不触发，编译与 clippy 全绿；实机表现 = 点卡选中框不动、「确认」返回旧封面。T48 当时只有静态快照，没跑过「点选 → 确认」 | 「选择 → 确认」类交互必须有走完整链路的测试（断言落库值）；静态快照只证明画得出来。复查方法 = 找这类在闭包里赋值的局部变量，确认闭包外有人读 |
| 84 | **kittest 会在指针位置画光标，污染像素探针**（T57 实踩）：像素级断言（颜色探针）读到的可能是 kittest 绘制的光标像素而非 UI 内容 | 像素探针的采样点避开指针落点；或断言前把指针移开采样区 |
| 92 | **clip 视口外的控件不参与命中测试**（T68 实踩，2026-12-16）：折叠线/滚动区外的控件 kittest 点不到 | 交互测试先直驱滚动（如 `params_scroll`）把目标滚进视口再点 |
| 93 | **kittest 文本定位走 accesskit `value()` 不走 `label()`**（T69 实踩，2026-12-16）：`Role::Label` 的文本存 `value()`；painter 直画的文字根本不在无障碍树 | painter 文字要可查询必须给 allocate 响应挂 `widget_info`（图卡挂「图卡 {题} {F} {读数}」先例） |
| 94 | **kittest `run()` 只认 delay=0 即时重绘**（T70 实踩，2026-12-16）：`request_repaint_after(16ms)` 被当「稳态」提前退出、漏采回包；且提交发生在帧中时，帧首 poll 的 repaint 请求覆盖不到提交帧 | 帧中提交后 `show()` 末尾补一次 `request_repaint()`；动画稳态帧断言用 `h.run()` 推到动画结束再拍 |
| 98 | **kittest diy 系快照 AA/1px 抖动**(T80/T81 两度观察,#45 家族扩展):diy_skeleton 等含真渲染 1000×1404 纹理的快照在全量并行时偶发 1px 差异,单跑恒绿、stash 后 HEAD 基线同样复现——非代码回归;处置 = 全量复跑确认+单跑钉住,勿盲目重建快照 |
| 104 | **改设置键默认形状必炸 kz-store 存量形状锁测试**（T82）：整键覆盖无迁移的键层，测试断言的是「形状」而非语义（EXPORT_DEFAULT bool 往返测试在改三档后必炸）。改 kz-core 键默认/形状前先 grep tests 里该键的断言，形状变更与测试同步改（T82 报备越白名单 26 行的由来） | 键层改动 = 测试面改动，同一变更集内完成 |
| 108 | **裸 `Context` 单测三连坑**（T92）：①begin_pass 后必须 `end_pass()` 并 `textures_delta.clear()` 否则 epaint debug 断言炸；②同键连帧按下被判 repeat，需补 key_up；③裸 Harness 无默认字体，画中文必 panic——`style::install(ctx, dev_fonts())` 补装（与 app 真实装配同源） | widget 级单测照 settings_page.rs 测试样板起手 |
| 109 | **egui ScrollArea 剔除视口外 widget**（T83）：kittest 在 794 高窗里点不到折叠区（备份列表/数据块在设置页底部）——交互测试要么加高窗口要么先滚动到位 | settings 页交互测试用 ≥1100 高窗（settings_backup.rs 已示范） |
| 112 | **首页延迟预取改变快照时序**。国家图标不再排在首页大图后面。编辑器清单 art 完成时，独立瓦片队列可能仍在解码。 | 原占位金样明确使用空图标目录，真实图标测试保留，真图快照同时等待清单和瓦片。备份恢复可重进首页，驱逐时取消旧请求，禁止永久屏蔽同名纹理。 |
| 118 | **kittest 运行中改缩放会保留物理尺寸**。以 1440 × 794 初始化再调用 `set_pixels_per_point(1.25)`，渲染仍为 1440 × 794，按原逻辑高度滚动会截错屏。 | 先按目标物理尺寸创建测试窗口，再设倍率。核对导出图尺寸及每屏内容，见 `home_grid_evidence`。 |
| 119 | **分析页选中卡组不等于可以选牌**。原测试只断言 selected，漏掉组内没有可点击卡表的问题。 | 测试点开已选卡组、枚举全部卡牌、选择默认目标之外的一种，再取消并切组验证恢复。 |

## 取证与性能口径

截图、模拟输入、日志判读、性能测量的口径与陷阱。

| # | 坑 | 解法 |
|---|---|---|
| 21 | **模拟输入取证两坑**（T15 收口实测）：①PowerShell 每次调用都重新 Add-Type 编译（冷启动实测 ~1.5–2s），按预估时刻触发的点击整体后漂、落到 ffmpeg 捕捉窗口之外（T15 展开过渡两次没拍着同因）；②录制中途用户窗口会盖到目标窗口上（同属 TOPMOST band 的窗口按激活序排），继续发点击就落进**用户正在用的窗口**（T15 收口轮实际发生，单击无实害但必须杜绝） | 全部动作放**一次** PS 进程内（Add-Type 编译一次，内部 sleep 定时多次点击）；每次连拍前先抓小图确认目标窗口仍在置顶层、窗口 rect 未变；**用户在操作机器时立即停止模拟输入**；坐标换算注意本机 ppp≈1.25（125% DPI），gdigrab 物理像素 = SetCursorPos 物理坐标 1:1 |
| 24 | **PrintWindow 对 egui GPU 窗口抓帧不可信**（T93 实测）：PW_RENDERFULLCONTENT 抓到的帧与实际渲染不一致——右详情面板被拍成 80px 挤右缘，同帧 debug 日志实测内容宽 323（=340 面板−滚动条/margin），GPU backbuffer 在 WM_PRINT 同步重绘路径下错乱。连带：SendKeys 前必须 SetForegroundWindow——SetWindowPos TOPMOST 只保证 z 序不给键盘焦点，首测 F8/Enter 全落空 | egui 窗口取证一律用 **DPI-aware CopyFromScreen**（SetProcessDPIAware 后 GetWindowRect/CopyFromScreen 物理 1:1）；模拟键盘先激活窗口再 SendKeys；「截图与代码行为矛盾」时先用 debug 日志锚定真实状态再怀疑截图 |
| 25 | **stdout 重定向到文件时是块缓冲，「日志停更」≠「程序卡死」**（T94 验证实测）：println! 输出到重定向文件时积累满块（数 KB）才刷盘，debug 预热日志停在第 54 行数分钟，实际预热早已完成、主界面已就绪——差点误判 worker 卡死 | 判断进程实时状态别依赖重定向日志的「最后一条」：看产物文件 / 截屏 / CPU 时间；需要实时日志时留终端行缓冲或显式 flush |
| 26 | **SetForegroundWindow 校验通过 ≠ 前台保持——模拟键盘会被用户输入瞬间抢断**（T94 验证实测）：发 F11 前 500ms 校验 FG=HWND 一致，SendWait 到达时用户正在打字，前台已被抢回（截屏实证 fg=False、按键落进用户编辑器）——坑 #21 的时序强化版：校验只能证明「那一刻」在前台 | 取证触发优先走**免键盘通道**：`KARZS_DEV_SHOT` 环境变量自动快照（T94，拍完自退、零前台竞争）；模拟键盘只在与需求方约好「不碰机器」的窗口期使用 |
| 28 | **静止零重绘会让「按帧计数」的自动化取证永不触发**（T93 R4 实测）：自动快照流程 frame 40 选卡 → M-05 淡入结束界面静止 → egui 不再重绘 → ui() 不执行 → frame 停在 ~47，阈值 70 永远到不了（进程空转、无产物无日志） | 取证/动画类按帧流程在完成前显式 `ctx.request_repaint()` 保活，拍完置 None 自恢复 T90 静止语义；「进程活着但无产物」先查帧循环是否已静止 |
| 32 | **dev-shot 取证钩子在 release 不自退**（QOI 实测踩坑）：取证钩子 = debug + feature 双门，release 下 `KARZS_DEV_SHOT` 只预热不拍不自退——进程开着像「卡死」；且性能日志全在 `cfg(debug_assertions)`，release stderr 为空 | 测 release 性能用「**缓存体积连续 3s 稳定**轮询法」判完成（每秒 stat 一次 + 60s 硬闸门超时 taskkill）；别指望 release 里取证钩子自退，也别用「命令没输出」判断卡死 |
| 40 | **取证脚本的两个坑**（T32 实机 curl 踩到）：① Node `fetch`（undici）**不让脚本设 `Host` 头**，悄悄用真实地址——带假 Host 的请求照样 201，会被读成「Host 校验失效」，或者根本没验到却以为验了；② Git Bash 里 `cmd &` 之后 `$!` 对应的 winpid 是 **bash 包装进程**，`taskkill` 杀的是 bash、真正的服务还在监听 | 验 Host 校验一律 `curl -H`；关测试实例先 `netstat -ano` 找监听端口对应的 PID，`tasklist /FI "PID eq N"` 核对映像名再 `taskkill /F /PID N`——**绝不按映像名杀**（会把需求方开着的界面一起关掉） |
| 44 | **判读真机截图别靠缩小后的预览图目测坐标**（T33 轮连裁十几次都对不上）：预览图上的行号和原图差几十像素，越裁越偏；取证通道 `home:<y>` 的滚动值还是按 792 高的视口写死的 | 先用像素统计定位文字所在的行和列（按亮度数每行像素），再按算出来的坐标裁；`home:<y>` 在别的视口高度下页底对不齐 |
| 69 | **性能复测的三个口径坑**（D 轮实测踩到）：①首帧受冷启动磁盘缓存影响 105–134ms 波动，单次采样会把噪声当回归/收益；②KARZS_FPS=1 时统计计数器是开着的（正是被 D1 门控掉的开销），测量值天然含这部分成本、不能代表正常模式；③页面取决于 `用户数据_user/state.json` 的 `last_page`，不同页基线不可比（decks 7.9ms vs cards 9–12ms） | 性能对比固定「同页 + 同注入流程 + 去掉前 2 个预热窗取中位数」，首帧单独多跑 2–3 次取中位；报告里同时写测量态（KARZS_FPS 开/关）；改 state.json 做对照前先备份、测完立即还原 |
| 100 | **全新用户根缺 cache 子目录会跳过预热**（P0 实测）。直接创建 thumbs.zip 失败后降级读源图，已有空目录则预热 2 秒以上。sw 的首绘计时从装配后起算且可能命中进度页。 | 基线分开记录无目录、空目录和缓存命中三种路径，计时到首次通过预热并提交主界面。测量副本显式设置首页与图标目录，解码失败整轮作废。 |
| 101 | **独立测量副本复用旧二进制**。每次生成新源码目录，但 Cargo 共用 target 时可能沿用旧路径指纹。P3 复测出现 1.41 秒完成，karzsland.d 仍指向前一份源码。 | perf_build.py 仅清理专用探针目录内的四个本地包，再以新副本构建。检查 .d 源码路径和实际输出。P3 已修复 #100 缺目录问题，暖启动复测应等正式 thumbs.zip 发布。 |
| 102 | **把缓存尚未就绪与明确禁用缓存混用会改变画质**。P3 初版将无缓存的真图快照也缩小，卡组编辑器两处各差 288396 像素。卡组页另有局部变量遮盖传入的图标目录，使占位快照仍加载真实图标。 | 禁用缓存保留原尺寸，启用缓存时才对官方瓦片缩小。卡组页统一用调用方传入的图标目录，显式指定占位测试的空目录。原图金样和阈值保持不变。 |
| 107 | **kittest 缺省 `step_dt=250ms` 会一步跨过 120ms 级动效**（T92）：逐帧动效证据必须 `with_step_dt(1/60)` 逐帧 step()+render()，否则三帧取证只剩一帧 | M-18 等短动效帧取证一律 1/60 步长 |
| 113 | **P4 复测 M10 现存差异**。分析六张、DIY 三张快照与本机旧程序输出一致，分别与金样差 2 和 12 像素。分析目标点击触发 kz-core 警告中的「抬」缺字。 | 后续字体维护核对 kz-core 中实际展示的文案与子集覆盖，独立核验快照。P4 未改金样或放宽阈值。 |
| 116 | **并发链接会干扰长帧对照**。同时构建 Release 探针和工作区测试时，Windows 出现 1455 页面文件不足。首批计时也遇到其他链接进程，两版最长帧均约 80 ms。 | 构建与测量分开，内存紧张时串行编译。保留高负载记录，换序复测，按实际物理窗口尺寸分组。 |

## 渲染与像素

绘制 API 语义、半像素对齐、合成链与几何循环。

| # | 坑 | 解法 |
|---|---|---|
| 15 | **egui 0.38 顶栏/Panel 闭包内 `ui.max_rect()` ≠ 可视矩形**（实测偏大导致绝对定位元素画出窗外）；`ui.put` / `with_layout(right_to_left)` 在该 Ui 上组件不渲染 | 可视区定位一律用 `ui.clip_rect()`；贴右组件用 painter+interact 手绘或常规布局流，不用 ui.put |
| 23 | **`Painter::image` 第 4 参是 tint（颜色乘法）不是底色**（T19 实测踩坑）：选中态传黑 tint 把白色 `_w` 图标乘成黑标、黑底上隐形——截全图看不清，**裁剪放大**才定位到 | tint 恒传白（`style::BG`）= 保持纹理原色；「反白」效果靠换白色素材文件实现（如 nations `_w` 变体），不靠 tint 上色。截图看不清的元素先裁剪放大再下结论 |
| 47 | **1px 线在非整数缩放（1.25）下摊薄成两行各六成——发虚**（半像素专项，决策 #73）：界面坐标是逻辑像素，乘缩放常落小数，1px 被摊成两行；22 处散布 9 个文件的 `rect_stroke` / `line_segment` 全部绕开 `widgets/pixel.rs` 的对齐入口直接调 painter（浮层/国家格修过之后，其余页面一直带病）。另：批量替换脚本第一版只换中 1 处——①多行调用的**尾逗号**让参数计数失败；②替换从方法点开始，接收者文本残留成 `ppixel::`；③`read_text/write_text` 把 CRLF 静默改 LF，diff 全文件爆炸 | 新 UI 的 1px 横竖线**一律走 `pixel::stroke_rect` / `pixel::line`**（唯一入口，内部按 ppp snap；ppp 整数时恒等零开销），禁止直接 `painter.rect_stroke(Stroke::new(1.0…))`；回归锁 = kittest `one_px_border_is_one_physical_row_at_125`（1.25 渲染断言描边恰占 1 行物理像素）+ 黄金图；1.2/1.5 线宽的横竖**稳态**线同样会虚（本专项口径 = 1px，扩口径待需求方拍板）；egui 内部控件（visuals / `Button::stroke`）坐标不可控，能自绘就自绘；批量改代码脚本用 `newline=''` 读写、替换后必须 `git diff --stat` 抽查 |
| 60 | **ab_glyph 的 `PxScale` 是「字高」不是 em**（T45 卡组图实踩）：`PxScale::from(26.0)` 渲染微软雅黑，文字比 PIL 的 `truetype(size=26)` 小 24%（msyh height/upem ≈ 1.32）；标题墨迹宽 81 vs 旧版 107 | 需要「与某 pt/px 字号一致」时按 `PxScale::from(em_px * font.height_unscaled() / font.units_per_em().unwrap_or(height))` 换算；只求视觉大小可直接用 PxScale，但跨渲染器对齐必须换算。探针 = `kz-media/deck_image.rs::em_scale` |
| 80 | **`COVER_CROP` 不等于封面可见区**（2026-12-15 卡组卡对齐反馈复盘）：封面在裁剪区内还要按卡宽做 cover-fit 二次居中裁切——常见卡宽（113–126pt）下封面区高宽比 ≈0.95–0.99，大于裁剪区的 0.73–0.79，于是左右各再裁掉一截，**只显示裁剪区中间约 78%–84% 的宽度**；按裁剪区坐标推断「边缘会带到哪条线」会错（本轮主智能体曾据此误判「左缘 x=13 带进 1px 内框线」，实际根本显示不到） | 调裁剪区前先按 `crop_ratio = 裁剪区高/宽` 与 `art_ratio = (1.406·卡宽 − 52) / 卡宽` 算出实际可见带；判读「图里多/少一条线」要拿真机截图逐像素量（kittest 是 wgpu + 灰底占位，复现不了卡图） |
| 82 | **`dashed_polyline` 浮点零步进死循环**（T57 实踩，2026-12-16）：虚线段长用累计距离差算步进，两端点重合/极近时步进为 0 或下溢，while 循环永不退出——实锤两进程各烧 800s CPU 才抓到（表现 = 测试卡死超时，不是 panic） | 浮点步进循环必须带下限保护（步长 < ε 直接 break）+ 循环次数上限；涉及两点距离的绘制几何先写「零距离」分支 |
| 85 | **`Painter::set_opacity` 是覆盖语义不是相乘**（T57 实踩）：对已经乘过页面淡入 alpha 的 painter 再 `set_opacity(0.35)` 会把 M-01 淡入盖掉——动效中间帧拍出来过暗/过亮 | 需要「叠加变淡」时用 `multiply_opacity`（0.38 提供）；给分层 alpha 时先想清楚 painter 的 alpha 继承链 |
| 97 | **canvas 合成必须复刻 8-bit 预乘链**(T74 实证):premul=round(c·a/255)→over=round(dp·(255−sa)/255)→unpremul=round(p·255/a),三处 round 缺一不可;浮点直通在低 alpha 处色差可达 40——diy_render 全部图层走 composite.rs 同一链,新图层禁止自写合成 |
| 115 | **拆分行带可能改变旋转卡图像素**。直接增加行带数会改变顶点减去的纵坐标原点，UV 插值舍入随之变化。白板对照中 120 帧有 2 帧不一致。 | 保留原行带坐标，子任务只调整裁剪和写入偏移。用旋转纹理比较整带与多种分块高度，窗口提交另与完整缓冲逐像素核对。 |
| 120 | **卡面文字行高与框体高度不同**。用字体 ascent 直接定位数字会把上方留白算进费用和攻防框，数字贴底。 | 纯数字共用同字号 0 的墨迹顶缘作锚点，正文按 em 方框定位。 |

## 界面与交互

egui 布局与 API 语义、交互、浮层与动效。

| # | 坑 | 解法 |
|---|---|---|
| 2 | egui 默认样式自带圆角/阴影/紫色选中——直接用 = AI 味 | `kz-app/src/style.rs` 整体覆写；禁 egui 默认样式外漏（默认圆角/阴影/紫色选中出现即缺陷） |
| 9 | 回收站落地之前（M6 的 T50），删除仍是**永久**的（回收站的软删语义见决策 #36） | 落地前所有删除路径必须二次确认；测试一律用临时数据 |
| 16 | egui 0.38 API 大改名（vs 旧资料）：`App::update`→`ui`、`SidePanel/TopBottomPanel`→`Panel::left|top`、`rounding`→`corner_radius`、`widgets.selected`→`open`、`panel_bg_color`→`panel_fill`、`size_vec2`→`resolution_vec2`、`Id::new` 弃用 | 改 UI 前直接 grep 本地 crate 源码（cargo registry egui-0.38.0/src）核对，别信记忆 |
| 18 | **egui Context 锁嵌套死锁**（T90 实测）：`ctx.data_mut` 闭包内再调 `ui.input` 等 Context API——两者都拿 Context 的 RwLock；debug 构建 epaint 10s 后 panic（`DEBUG PANIC: Failed to acquire RwLock write`），release 是普通锁会**真挂死** | `input` 等读取一律放 `data_mut`/`data` 闭包**之外**；闭包内只碰 data 本身 |
| 19 | **egui 动画新 id 首帧直达目标值**（T15 实测）：`animate_value_with_time` 对首次出现的 id 直接返回 target（动画管理器 None 分支 from=to=target），带时间戳做盐的 id 每次都是新 id——淡入整段跳过。另：Area 无内容时 `ui.max_rect()` 是空 rect，`rect_filled` 画不出来 | 时间戳盐的动画改手动时间插值 + 未到位时 `request_repaint`；Area 里画固定尺寸内容先 `Rect::from_center_size` 自算，不依赖 `ui.max_rect`（toast.rs 两处均此修法） |
| 22 | **egui 0.38 `with_layout(right_to_left(Align::Center))` 在满高容器（如右面板）里吃掉整块高度**：✕ 之类单件被摆到垂直中心，**后续内容全部排在面板底缘之外被裁掉**——表现为「面板只有一颗 ✕、内容空白」（T14/T15 验收截图即此状态但当时未察，T16 实机复现修复）；在内容驱动高度的浅容器（如 horizontal 行）里同写法正常 | 面板里画右上角小件用 `Layout::right_to_left(Align::Min)`；RTL+Center 只用于确实想要「占满高度并垂直居中」的场合；面板内容改布局后必须实机选卡验证渲染（截图为证，别只看「面板出现了」） |
| 27 | **`horizontal(shrink)` 里嵌 `with_layout(right_to_left)` 会把右侧内容叠回左侧长标签上**（T93 R4 放大复核实测）：属性表 `attr_pair` 旧写法 = horizontal{label(标签); RTL{label(值)}}——horizontal 容器宽只包内容，RTL 从容器右缘向左排，3 字标签（「导入码」「卡池」）的末字被值覆盖（全图目测看不出，**裁剪放大**才实锤；坑 #22 的同族新形态：RTL 嵌套问题第三种表现） | 「标签左 + 值右」两端对齐改整行 `allocate_exact_size` 后 painter 两端定位（cards.rs attr_pair）；嵌 RTL 前先问容器是 stretch 还是 shrink |
| 29 | **egui 0.38 API 四处**（T96 实测）：①`ScrollArea::scroll_offset` 大值**不钳制**——内容整体滚出可视区（侧栏全白实拍取证）；②`Color32::from_white_alpha` 非 const、const 场景编译错（`from_black_alpha` 是 const ✓）；③`Galley` 无 `.width()/.height()`，只有 `size()`；④自由函数 `popup_below_widget` 已移除，`Vec2` 无 `try_normalized` | ①Panel 内 ScrollArea 滚轮实测失效（悬停门控 + 动画距离比例计时 + offset 记账不进布局，四路通道全败；`ui.cursor()` 在滚动 Ui 内返回 inf 不可信）→ **左右侧栏改自绘 `scroll_region`**（视口裁剪 + 滚轮/拖把直接改偏移，cards.rs，确定性零动画）；②const 白半透用 `from_rgba_premultiplied(v,v,v,a)` 预乘替身；③一律 `galley.size().x/.y`；④下拉菜单用 `Popup::menu(&resp).show(...)` + `ui.close()`。改 UI 前先 grep 本地 crate 源码（坑 #16 强化）。**连带发现：窗口 900 逻辑高 > 本机屏 864 逻辑，底缘内容出屏——取证截图前先 OuterPosition(0,0) 归位；是否钳制初始窗高待需求方拍板** |
| 39 | **`Overlay::close(now, t_now)` 第二个参数是「此刻进度」不是时长**（T29 补测抓到）：确认浮层传了 `close_dur`、新建卡组浮层传了 `open_dur`，关闭瞬间面板先掉到 18% / 30% 再淡出——肉眼是跳一下；另：非强制的 `taskkill /IM` 信号到不了主窗口（程序照常运行），退出留痕失败 | 关闭一律走 `Overlay::begin_close(now, in_dur, out_dur)`；要正常关闭程序就 `PostMessage(WM_CLOSE)` 到 MainWindowHandle |
| 49 | **egui 0.38 容器 `Response::dnd_release_payload` 会漏投**（T34 实测）：清单行盖住指针时容器的 `contains_pointer()` 为 **false**（源码注释：child widget covering → false），整区一个容器 Response 接不住落在行上的投放；`dnd_set_drag_payload` 只在 `drag_started()` 当帧写。另：`Ui::dnd_drag_source` 的 body 里再放点击件，外层 drag interact 后注册会抢命中 | 投放判定 = **帧首**读 `DragAndDrop::payload::<T>()` + 上一帧记录的投放区 rect 命中（`pointer_interact_pos`），内/外统一处理，随后 `clear_payload`；「+」这类点击件必须注册在拖源**之后**（同 rect 右上角，后注册命中优先），点 + 与拖整张可并存。T34 探针 `tests/dnd_probe.rs` 锁住该口径 |
| 52 | **对 `ui.horizontal(...)` 的 Response 再 `.interact(Sense::click())`，kittest 点不动**（T36 主/盟行实踩）：无障碍节点在（按标签找得到、`click()` 也发了），但 `clicked()` 恒 false——与子标签的命中/Id 复用有关；换成 `ui.interact(row.rect, Id::unique(...), Sense::click())` 后同一点击立即生效 | 整行/整块热区不要复用布局容器的 Response；在子件画完后用 `ui.interact(rect, Id::unique("..."), Sense::click())` 显式注册（后注册 = 最上层），再挂 `widget_info` 标签 |
| 59 | **极限窄窗下两个固定 253 的侧栏会叠在一起**（M4 收口前需求方截图实踩）：编辑器先建 `Panel::right`(253) 再建左栏(253)，窗口逻辑宽 < 506 时左栏被压到剩余宽，但栏内「卡片 / 列表 / 限制」一行是硬宽（≈147 + 24 内边距），压不下就溢出、画到右栏上面；卡牌库同样在选中卡时两栏相撞 | 侧栏宽一律走 `cards::side_layout(avail)`（两栏等宽、上限 253、下限 200，放不下时右栏收起）；栏内控件的硬宽行按此下限反推（147+24+卡名列 ≈44 → 200）；窄栏里可省的文字（如「卡组清单」）先让位、别硬画 |
| 61 | **UI 请求标志「置位 / 消费 / 清除」三点缺一 = 死快捷键**（A 轮体检实踩）：`TopBar.focus_search` 被 Ctrl+S 置位、在 `search_shell` 结尾无条件清回 false，中间**没有任何消费点**（全仓无 `request_focus`）——Ctrl+S 静默失效一年多，编译与测试全绿 | 请求型标志必须三处齐全：置位点（快捷键/菜单）、**消费点（真正做事的 API 调用）**、清除点（消费后 take）；`take()` 天然兼任清除。测试写法 = `h.key_press_modifiers(CTRL, S)` 后断言 `h.get_by_label("搜索").is_focused()`，并抽掉消费点确认会 FAIL（否则是空测试） |
| 62 | **同一下拉「点行」与「回车」走两条下标域**（A 轮实踩）：卡组模式下拉里 `results` 是 `decks` 下标，点行走 `decks[idx]`（对），回车分支沿用卡牌模式的 `data.cards[results[0]]`（错）——回车跳到卡牌库并选中一张无关卡，且不越界所以不报错 | 下拉结果必须带「域」：`enum Pick { Card(id), Deck(id) }` 或按 `mode` 分支取值；凡是「同一份 results 被两处使用」，两处都要显式说明下标域。回归测试 = `deck_search_enter_picks_deck`（断言 route + located，而不只是「没崩」） |
| 63 | **把「画遮罩 + 判点击」合进一个短路表达式，关闭动画期会少画一层**（B 轮 `deck_join` 实踩）：原写法 `if Overlay::mask(ui, t) && live { close }`（左值先执行 → 遮罩每帧都画）；改写成 `if live && mask(...)` 后 `live=false` 短路，遮罩整段不画，面板下面直接露出页面内容——`overlays_close_from_current_progress` 的「面板只比遮罩亮」断言立刻红。 | 「有副作用的调用」不要放进 `&&`/`||` 的短路位置；需要按状态门控点击时，把「绘制」与「判定」拆开（`Modal::mask()` 只画并返回是否点击，`mask_clicked()` 才连带关闭）。同类检查：任何 `if cond && paint_like()` 都要问「cond 为假那一帧，这层还该不该画」 |
| 76 | **egui `Area` 首帧最大宽度 = `spacing.default_area_size`（600×400），内容按 `ui.available_width()` 自适应就把浮层撑到 600**（T49 筛选面板实踩，2026-12-15）：面板里的 `ui.set_min_width(330.0)` 只是下限；国家格用 `cell_width(ui.available_width(), 5)` 铺满可用宽，首帧测量得到 600，之后每帧 `Area` 的 `max_rect` 又沿用上一帧尺寸——面板稳定在 600 宽，`min_width` 从没生效，快照与实机一致（实测 1440 宽快照里面板占 x 112–711） | 浮层宽度要钉死用 `ui.set_width(w)`（最小 = 最大），不要只给 `set_min_width`；浮层内「按可用宽自适应」的组件等于把宽度决定权交给 egui 默认值。排查特征：浮层比预期宽且恰为 600 → 读 registry `egui-0.38.0/src/style/spacing.rs::default_area_size` |
| 77 | **淡入进度手写成 `1.0 - t`：方向反了且没有终态保护**（T47 列表视图实踩，2026-12-15）：列表分支抄网格分支的 M-11 淡入时写成 `set_opacity(1.0 - t * 0.999)`（另写死 0.20s）——切到列表后 0.2s 淡出到 0.001 并永久停住 = 实机「一整面空白」；同一函数的网格分支用的是 `reorder_t.unwrap_or(1.0)` | 透明度过渡一律复用现成进度（`reorder_t` / `anim::toggle` / `anim::fade`），不手写 `1.0 - t`；时长走 `style::MOTION_*`（`anim.rs` 文件头已写明禁止写死） |
| 83 | **egui 0.38 双击判定在释放帧**（T57 实踩）：`button_double_clicked` 的语义帧是第二次**抬起**帧，挂在按下沿检测恒 false；且与拖动存在冲突窗口（第二击按下即拖动起点） | 双击交互挂在释放帧判定；与拖动共存时按「释放时位移小于阈值才算双击」消歧 |
| 86 | **浮层内容画在面板 painter 上，滚动不裁剪溢出**（T57 选卡浮层实踩）：网格格子直接用浮层 `Painter` 画，格子滚出可视区后仍画在面板外——溢出浮层边界；ScrollArea 只裁剪它自己管理的 widget 内容 | 浮层内滚动内容用 ScrollArea 内部响应的 painter 画（或 clip rect 手动裁）；M6 `deck_cover.rs` 同构隐患（其网格 ≤3 行从不滚动故未暴露），动它时先修 |
| 88 | **egui 控件超出 ui 会直接扩 max_rect 而不是裁剪**（T68 实踩，2026-12-16）：grid 格子继承外层横排布局时，格内「标签+控件」横排溢出列宽 → 行宽 315→480 逐帧自增长 | 格内用 `allocate_ui_with_layout(..., Layout::top_down(..))` 钉布局；布局嵌套先想清楚 max_rect 继承链 |
| 89 | **无界 ui 上 `Align::Center` = NaN 污染**（T68 实踩，2026-12-16）：ScrollArea 等无定高容器里中心 = 可用高中点 = inf → NaN 感染其后全部控件坐标（kittest 点击 NaN 指针 panic）；L2R 行里 `add_space` 是水平位移、垂直让位无效（T69 同族实踩） | 无界滚动内容上的横排小布局用 `Align::TOP`；垂直留白在 top_down 子格内加 space |
| 90 | **`browse::scroll_region` 浮动滚动条是右缘内 8px 的全高点击热区**（T68 实踩，2026-12-16）：压住其上控件点击（× 中心 x=616 ∈ 条带 615..623 失联） | 视口右缘 14px 内不放交互控件 |
| 91 | **NumField 簇最小宽 ≈149.5px；通栏滑杆会挤出后续控件**（T68/T69 实踩，2026-12-16）：簇 = ±20 + 框 46 + 距 8 + 滑杆 ≥30，常量勿加大；滑杆宽 = available − 簇宽，在无定宽格的横排里吃满整行 → 后续 seg 被顶出窗口（x 1469 > 1440 点击落空） | 滑杆必须 `allocate_ui_with_layout` 钉进定宽格 |
| 105 | **egui 0.38 `Id::new` 已弃用**（T82b）：替代 `Id::unique(source)` 语义从「计数器全局唯一」变为「固定种子确定性哈希」——恰是持久 id 的正确工具；别沿用无参 `Id::unique()` 旧习惯 | 数字输入等持久控件 id 用 `Id::unique(("标签", 位置线索))` |
| 106 | **egui 0.38 任意 widget 有焦点即 `egui_wants_keyboard_input()==true`**（T92 kittest 实测）：按钮被点过也算有焦点，且 Tab 本身触发焦点遍历——快捷键录入类 UI 的吃键闸必须用 `text_edit_focused` 判定（只让真打字让路），否则录制态连键盘都收不到 | 录制/热键捕获闸点 = `ctx.text_edit_focused()` 而非 wants_keyboard_input |
| 117 | **首页轮播索引方向和视觉侧别相反**。侧图横向位置公式含负号，直接用前后页的符号确定文字位置会把页名排进中图遮挡区。 | 用侧图中心相对视口中心的位置决定渐隐方向和文字锚点。保留原换页顺序，同时检查左右可见区域。 |
| 124 | 顶栏搜索按回车可跳转，点结果名称却没反应。 | 默认可选中文字的标签截走点击。只在下拉内关掉文字选择。测试直接点击名称，并从其他页面搜卡组，避免点中底下同名卡组卡。 |

## 数据与存储

官方数据只读、SQLite 并发与迁移、缓存哨兵与指纹。

| # | 坑 | 解法 |
|---|---|---|
| 4 | 卡图文件名即卡牌稳定 ID，**改名等于换卡**（旧库铁律） | 永不改 `data/卡牌图片_images/` 文件名；卡名修正走数据更新流程 |
| 5 | `data/` 官方数据禁手改——改了下次迁移会被覆盖且无对账 | 官方数据变更只走旧库流水线 + 拷贝（data/INDEX 更新流程） |
| 10 | 旧库 SQLite 表名是 `card_relations` 不是 `relations` | 读旧库存档 `data/官方导出_official/kards.sqlite` 时注意（新程序不依赖它） |
| 11 | SQLite 并发写（GUI + 可选 API 线程）会 `database is locked` | 开 WAL + busy_timeout + 单写者约定（决策 #22/#3 技术设计） |
| 13 | **总部只是占位符**（决策 #30）：固定主国默认总部名，不做总部功能——勿实现总部选择界面、勿加 HQ 接口、勿管理 15 HQ 数据 | 只保留「国家→默认总部名」占位映射（新建浮层底部、文本卡表的 HQ 行只读展示）；DIY 编辑器的总部模板（M9）是唯一例外 |
| 14 | 盟国**必选且 ≠ 主国**（决策 #30）——新建卡组流程没有「不选盟国」分支 | 规则引擎与新建流程都按必选实现；「宇 宙 苏」样例（苏+美）天然合规 |
| 31 | **缓存「可打开 ≠ 有效」**（QOI 格式试验实测）：preheat 原快路径只验 zip 能否打开——换条目格式后旧格式缓存照样通过，但条目名对不上会让运行时**全量跌回源图全解码慢路径**，且无任何报错 | 缓存换格式/结构升级必须带**哨兵校验**：快路径先查首个条目的新名是否存在（`by_name(...).is_ok()`），缺失即删重建；本次已随 git checkout 回退消除，将来再动缓存格式（含换回 QOI，决策 #53）照此办 |
| 56 | **把旧库「39 张主卡」误读成「非盟国 39 + 盟国 12」**（总量上限修正）：旧库 `deck-rules.json` 是 `total 40`（**含 HQ**）、`mainCards 39`、`allyMax 12`——39 是卡表总张数，盟国卡是其中子集。此前 `can_add` 分开判 39/12，最多能组 51 张，n/40 长期越过 40 也没人拦 | 卡组上限只认一个总数（39 张卡，HQ 不计）+ 盟国子上限 12；`validate_deck` 的总数用 `deck.total_count()`（不要只累加官方卡，未知/DIY 码也要算）；UI 的 n/40 已含 HQ，别再加一次 |
| 70 | **`image::open` 按「扩展名」锁格式，`load_from_memory` 按「内容」嗅探**（卡图 WebP 内容化实踩；原误编号 #65 与 C5 冲突，2026-12-14 T98 轮订正）：卡图文件名保留 `.jpg` 后缀但内容已是 WebP，`image::open(path)` 会按 `.jpg` → JPEG 解码器直接失败；同一段字节走 `image::load_from_memory` 则正常识别 WebP。全仓 4 处 `image::open(源图)` 已统一改走 `CardSource::read` + `decode`（内容嗅探），**今后新增源图读取一律走 `CardSource`，不要 `image::open`**；另注意 ImageMagick 同理——`magick in.jpg out.jpg` 按扩展名编码回 JPEG，强制 WebP 内容必须 `magick in.jpg -quality 80 webp:out.jpg`（前缀指定编码器） | 内容与扩展名不一致是本项目的正式形态（卡 ID 禁改名），读取走内容嗅探入口；转换脚本输出必须 `webp:` 前缀强制编码器 |
| 87 | **打开用户库失败可能是迁移冲突**。临时库通过完整性检查，但建表冲突后 open_user_db 恢复旧副本，备份后写入的标记丢失（2026-12-16 审计，待修） | 将迁移、版本与损坏错误分流。迁移失败须验证原数据仍在。恢复前应验证候选副本并保全原库。 |
| 110 | **kz-store backup 三缺陷**（T85 curl 取证暴露，收口批已修）：①`backup_valid` 对缺失路径 `Connection::open` 自动建 0 字节 stray（restore 到不存在名污染备份目录）→ 先 `is_file()` 短路；②`prune_backups` 把损坏文件计入保留名额 → 有效份被提前挤掉（取证实测 6<7）→ 过滤后再轮换；③同秒撞名复用被轮换腾空的 plain 名时新份按时间序最旧会被本轮自删 → `exclude` 豁免刚建名 | 三者回归测试在 kz-store/tests/backup.rs（restore_missing/prune_corrupt/prune_exclude 三测） |
| 111 | **恢复换库的 Windows 句柄纪律**（T85）：库文件被本进程连接持有（-wal/-shm）时 `fs::copy` 换库必失败——ApiState 侧 `Arc<Mutex<Option<Store>>>` 锁内 `take()` drop 连接再换、无论成败重开放回；GUI 侧 `store=None` 同构（T83 同口径）。keep `Option` 才能从锁内取出所有权 | 换库 = 关连接 → 换文件 → 重开 → 刷缓存，四步不可倒置 |
| 114 | **筛选缓存不能只看条目数量**。同一张 DIY 卡改名或改费、候选区换成数量相同的国家时，旧下标或计数可能继续命中。 | 指纹包含候选国家和 DIY 用于搜索、排序、筛选的字段。增加同数量改名和费用分桶测试。 |

## 字体与素材

字体子集与外科手术、素材下载与甄别。

| # | 坑 | 解法 |
|---|---|---|
| 1 | egui 的字形引擎（ab_glyph）**只吃 TrueType 轮廓**，思源黑体官方 OTF（CFF）加载报错 | 用 `source-han-sans-ttf` 转换版（决策 #3/#18）；新增字体先确认是 glyf 轮廓 |
| 3 | egui 一个字体族只有一份字号表，**没有真正的字重切换** | 标题用自定义 `FontFamily::Name("medium")` 挂 Medium 子集；strong() 是描边模拟 |
| 12 | 字体子集是按当前数据字符集提取的，**新卡带来新字符会变豆腐块** | 数据更新后重跑字体子集脚本（data/INDEX 更新流程第 3 步） |
| 34 | **裁 eframe feature 连带砍掉字体回退链 → 图标变豆腐块**（#54 glow 落地实机反馈）：顶栏「收起 ▴ / 展开顶栏 ▾」的 ▴/▾（U+25B4/BE）字形**不在思源黑体、也不在 egui 回退链（Ubuntu-Light）**，此前靠 eframe 默认 feature `system_fonts`（系统字体回退层）兜底；#54 `default-features = false` 把它连带裁掉 → 需求方实机见乱码块。MEDIUM 字族（main.rs dev_fonts）更狠——只挂思源黑体两个字体、零回退 | 图标类字形**一律不依赖字体**：painter 画线（T14 ✓ 角标先例；top_bar.rs `tri_button` 两处调用点）；**裁 feature 前先查它的运行时副作用**（system_fonts ≠「加载字体」，是缺字兜底层）；新构建验收必须全 UI 扫一遍——豆腐块类回归只在截图/实机现形，编译测试全绿发现不了 |
| 43 | **Miraheze 系 wiki 对命令行请求返回人机验证页**（换澳新图标时踩到）：curl、抓取工具、接口拿到的都是「Checking your connection…」 | 用应用内浏览器打开页面，从页面里取 `static.wikitide.net` 的原图地址再下载；下载的图放独立临时目录 |
| 73 | **UI 新增非 ASCII 字符前必须核字体子集 cmap，否则 epaint 直接 panic**（T47 轮实踩）：视图切换钮用了 ⊞ (U+229E) / ≡ (U+2261)，T08 子集按 data 字符集裁剪（1688 字符）不含这两个字形，epaint 0.38 缺字直接 `No glyph for … panic`（debug 必崩，`editor_save_and_exit` 快照抓到）。已改 painter 自绘（`pixel::line`/`stroke_rect` 画三横线与方框十字，方案 A 直角语言同源、零字体依赖） | 以后 UI 要新符号（箭头/勾叉/几何符）先查 `assets/fonts/*.subset.ttf` 的 cmap（`tools/data/subset_fonts.py` 有覆盖断言可加字符）；简单几何图形优先 painter 自绘走 pixel:: 入口（半像素口径 #47/#48 同守）；禁用 `MissingGlyphPolicy::Tofu` 兜底（豆腐块不可接受） |
| 81 | **`subset-fonts.py` 全量重跑会让全部文字黄金图漂移**（T62 实踩，2026-12-16）：提交版子集字体是旧字符集的光栅基线；脚本按当前源码重算字符集（1861→1870），同字符集可复现 HEAD 光栅、字符集一变即漂——实测全局漂约 30 张、每张 ±52–80 像素，机制未根查。T57/T58 曾直接重跑（当时工作树字体从未提交，躲过基线比对）；T62 险些全量覆盖 | **根查前禁止在主仓全量重跑 subset-fonts.py**。补新字用「字形外科手术」：以提交版子集为底，fontTools 只追加缺字字形（glyf 追加 + cmap/hmtx/maxp/hhea 同步），现有字形逐字节比对零变化——T62 补「衬」「擦」两字实证零漂移，配方在 T62 验收文档 |
| 95 | **字体外科补字：大批量追加仍有 AA 漂移风险**（T68 实踩，2026-12-16，#81 扩展）：47 字一批表尾追加（既有 glyph ID 未动）实测 board 快照 66px 内 3 斑点 AA 漂移；改最小 6 字一批实测零漂移，机制未查 | 每批只补「渲染确实需要」的最小字形集并全量快照零漂移实测；其余字挂账，等 #81 根查后标准 subset-fonts.py 重跑自然收录 |
| 96 | **woff2(brotli 容器)ab_glyph 不可解码**(T76 实踩):五国总部英文名字体(.woff2)无法直接加载;解法 = fontTools+brotli 离线转 ttf 落 data/diy-assets/fonts-private/(2026-12-17 已转 5 个),加载链按 family 命中 ttf;新遇 woff2 一律先转 ttf,勿试图在程序内解 brotli(禁新增依赖) |
| 99 | **素材甄别：通道存在 ≠ 真透明**（修订批三实锤，2026-12-17）：cornerIcon 11 件素材 `identify %A` 报 Blend（有 alpha 通道）但 `minima α=255` 全不透明 = 白底方块上卡；甄别用 `magick <file> -alpha extract -format '%[fx:round(minima*255)]'`（=255 即假透明）；旧库同名目录才是 4× 真透明版（diy.js `?v=4x` 缓存参数即指此）——从参照库拷素材后必须跑一遍 alpha minima 验证 |
| 103 | **UI 文案逐字过字体子集 cmap 必须脚本化**（T82 实踩）：新页面/新 toast 的汉字不在现役子集 cmap = debug 渲染直接 panic（踩了「脑/粉」——「非官方粉丝项目」是任务卡原文照抄也踩；坑 #73 只点了符号，汉字同杀）。正解 = `tools/data/subset_fonts.py` 字符集自动扫 kz-app 源码中文字符串（改文案/加文案后**必跑**，断言 100% 覆盖）；M10 收口批已重生成（1939 字符集）并顺手治了存量「徽」缺字 | 新页面落码后、文案定稿前跑脚本，别靠运行期炸出 |

## 发布与上传

安装器升级、发行包实测。

| # | 坑 | 解法 |
|---|---|---|
| 121 | Windows 新装后立即覆盖升级，Inno Setup 在 Renaming uninstaller 处遇到拒绝访问，退出码 5。 | 558b557 后改为主程序和卸载器可替换权限检查、250ms 重试，立即升级和卸载器短暂占用均通过，持续占用稳定返回 exit=7。保留升级复测记录。补字沿用 #81 时六个字仍可能漂移，T89 改用独立回退字库。 |
| 122 | 发行版 DIY 选图、导出和导入按钮无响应，取证编译能正常使用。 | 原生对话框检查 window_hwnd，但旧版仅 dev-shot 调试时填充。建窗即写入句柄，取证继续单独门控。发行包复测需实际保存文件，不能仅检查点击请求被消费。 |
| 123 | 提示静置后不消失，或慢速另存为返回时已超时。 | egui 在帧内同步等系统对话框，返回时 ctx.time() 仍是旧时间。下一帧开始计时，淡入到位后预约剩余时长的唤醒。验证慢保存后实际出现、消失和静置无绘制。 |

## 文档与协作

验收口径、文档与实现一致性。

| # | 坑 | 解法 |
|---|---|---|
| 30 | **对照物选错 = 白干一轮**（T93→T96 教训）：样机有**两层实现**——`redesign/src` 交互式 HTML 源（自带实时数据 1745、控件 `.kz-tg/.kz-chip` 26px 高）与 live 版 `components.css .pill`（9.5px/17px）——T93 对着 PNG 目测把 live 版 pill 规格当成样机规格，需求方实机一对照即「压根没改」；且「验收通过」只对任务卡清单负责，不等于「像样机」 | 界面对照一律以 **`旧库/design/app-shots/redesign/src/` 交互源**为准（可 grep CSS/JS 实值、组顺序、数据，PNG 目测只作旁证）；「完全出错」类反馈先取证实拍 + 并排源码定位差距，再列偏差清单拍板，不带猜动手 |
| 41 | **注释和验收文档里写的行为，不一定是实现**（T32 契约测试抓到）：kz-store 测试注释和 T25 验收写「软删卡组的名字不复用」，实现是只看未删除的行、名字会被复用；那条测试删的卡组改过名，断言对两种实现都成立，所以一直没暴露。界面建卡组也从界面缓存取号，不走存储层函数 | 把别处读来的行为口径写进新契约 / 新接口之前，先用一条测试对一下现状；对不上 = 「文档与代码不一致」，**先报告再动**，不要顺手把实现改成和注释一致 |

## 仓库重构实踩（2026-12-19）

仓库重构批 0–3 期间的新坑，编号自 #125 起：

| # | 坑 | 解法 |
|---|---|---|
| 125 | Windows PowerShell 5.1 读无 BOM 的 UTF-8 脚本会按 ANSI 解析，中文字面量失配（曾误拦官方数据库文件） | 入库的 `.ps1` 一律带 BOM |
| 126 | PS 5.1 在 CP936 控制台把 git 的 UTF-8 输出按 ANSI 解码 | 脚本开头设 `[Console]::OutputEncoding = UTF8` |
| 127 | 「盘符路径」校验正则 `[A-Za-z]:[\\/]` 会命中 `http://` 里的「尾字母+冒号+双斜杠」片段（单独引用该片段时尾字母前非字母，旧正则直接误报） | 加「盘符前一个字符不是字母」的条件（负向后顾断言），并写反向自测（URL 样例必须 PASS） |
| 128 | Inno Setup 的 `{sd}` 展开后不带反斜杠（如 `C:`），与硬编码的盘根写法「盘符+反斜杠」比较永远不等 | 比较时本侧也不补反斜杠 |
| 129 | `git add -A` 会把别的会话的在写文件卷进暂存区 | 按文件精确 add，提交前 `git diff --cached --name-only` 过一遍 |
| 130 | 上传 bat 用通配符找脚本目录，目录改名后静默断链（报 scripts dir not found） | 改目录名必须同步 bat |
| 131 | `git status --porcelain \| awk -F/ '{print $NF}'` 会把以 `/` 结尾的未跟踪目录显示成空行 | 看完整输出，不截尾字段 |
| 132 | `git rev-parse --short HEAD origin/main` 报 Needed a single revision | 分两次取（HEAD 与 origin/main 各一次） |
| 133 | 清空 `target/` 后首次门禁是全量编译 | 设 `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0`，同一时间只跑一个 cargo，输出重定向不接管道 |
| 134 | 所有者是沙箱账户的目录，读权限信息都被拒 | 管理员提权后 `takeown /R /D Y` 再 `icacls` 授权；用 `Start-Process -Verb RunAs -Wait` 触发 UAC，路径清单走参数文件，别在 PowerShell 里把字符数组转字符串（会被拆成带空格的串） |
| 135 | 子智能体汇报的数字要复核：一次「盘符路径 509 处」实为 46 处（正则误报）；一次暂存里混入了别人的文件 | 关键数字自己跑一遍脚本核对；暂存前 `git diff --cached --name-only` 逐个认领 |
| 136 | 搬家脚本按「只改注释」约束会把运行时字符串里的旧路径漏掉 | 改名后 grep 全仓旧路径，区分注释与字符串，两处都要改 |
| 137 | 探针构建产出的 exe 是非 dev 布局，M11（65fb4ca）起 `check_resources` 要求 exe 旁有 `assets/`（fonts 子集等，无 KARZS_ 覆盖），缺了 fresh 一轮就崩（5d-0 首轮测量链断点）；复跑旧基线 exe 同样要摆 | `perf_build.py` 构建成功后自动复制 `crates/kz-app/assets` 到探针 exe 旁（5d-1 固化）；手工复跑旧基线 exe 前 `cp -r crates/kz-app/assets <exe 所在目录>/assets` |
| 138 | `perf_build.py` 构建前按 `-p` 手工枚举 clean 掉的本地包（防临时源码目录复用旧指纹）——workspace 新增 crate 忘了加，探针副本会沿用上一次的旧编译产物，探针 exe 与源码不一致且不报错（5d-2 拆 kz-sw 时踩） | workspace 新增 / 改名 crate 时同步改 `perf_build.py` 的 clean 列表；拿不准就看构建日志里 Compiling 行是否覆盖了全部本地 crate |
