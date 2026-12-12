---
最后核对：2026-12-13
状态：✅ 随发现追加
---

# 已知坑 · known-pitfalls

> 格式：现象 → 原因 → 解法。新坑追加在表尾。

| # | 坑 | 解法 |
|---|---|---|
| 1 | egui 的字形引擎（ab_glyph）**只吃 TrueType 轮廓**，思源黑体官方 OTF（CFF）加载报错 | 用 `source-han-sans-ttf` 转换版（决策 #3/#18）；新增字体先确认是 glyf 轮廓 |
| 2 | egui 默认样式自带圆角/阴影/紫色选中——直接用 = AI 味 | `kz-app/src/style.rs` 整体覆写；禁 egui 默认样式外漏（默认圆角/阴影/紫色选中出现即缺陷） |
| 3 | egui 一个字体族只有一份字号表，**没有真正的字重切换** | 标题用自定义 `FontFamily::Name("medium")` 挂 Medium 子集；strong() 是描边模拟 |
| 4 | 卡图文件名即卡牌稳定 ID，**改名等于换卡**（旧库铁律） | 永不改 `data/卡牌图片_images/` 文件名；卡名修正走数据更新流程 |
| 5 | `data/` 官方数据禁手改——改了下次迁移会被覆盖且无对账 | 官方数据变更只走旧库流水线 + 拷贝（data/README 更新流程） |
| 6 | 长脚本接 `\| head` 在 Windows 缓冲下可能 OSError EINVAL 崩掉后半段（旧库 T37 实际事故） | 长脚本不接管道 head；要抽查用输出重定向再单独读文件 |
| 7 | 中文路径下个别工具（ImageMagick freetype）读不到文件 | IM 类工具走 `D:/ai-tools` ASCII 短链；cargo/rustc 实测无碍 |
| 8 | CRLF/LF 混用会让 diff 噪声爆炸 | 仓库已设 `core.autocrlf=false`；新文件统一 LF |
| 9 | 回收站落地之前（M6 的 T50），删除仍是**永久**的（回收站的软删语义见决策 #36） | 落地前所有删除路径必须二次确认；测试一律用临时数据 |
| 10 | 旧库 SQLite 表名是 `card_relations` 不是 `relations` | 读旧库存档 `data/官方导出_official/kards.sqlite` 时注意（新程序不依赖它） |
| 11 | SQLite 并发写（GUI + 可选 API 线程）会 `database is locked` | 开 WAL + busy_timeout + 单写者约定（决策 #22/#3 技术设计） |
| 12 | 字体子集是按当前数据字符集提取的，**新卡带来新字符会变豆腐块** | 数据更新后重跑字体子集脚本（data/README 更新流程第 3 步） |
| 13 | **总部只是占位符**（决策 #30）：固定主国默认总部名，不做总部功能——勿实现总部选择界面、勿加 HQ 接口、勿管理 15 HQ 数据 | 只保留「国家→默认总部名」占位映射（新建浮层底部、文本卡表的 HQ 行只读展示）；DIY 编辑器的总部模板（M9）是唯一例外 |
| 14 | 盟国**必选且 ≠ 主国**（决策 #30）——新建卡组流程没有「不选盟国」分支 | 规则引擎与新建流程都按必选实现；「宇 宙 苏」样例（苏+美）天然合规 |
| 15 | **egui 0.38 顶栏/Panel 闭包内 `ui.max_rect()` ≠ 可视矩形**（实测偏大导致绝对定位元素画出窗外）；`ui.put` / `with_layout(right_to_left)` 在该 Ui 上组件不渲染 | 可视区定位一律用 `ui.clip_rect()`；贴右组件用 painter+interact 手绘或常规布局流，不用 ui.put |
| 16 | egui 0.38 API 大改名（vs 旧资料）：`App::update`→`ui`、`SidePanel/TopBottomPanel`→`Panel::left|top`、`rounding`→`corner_radius`、`widgets.selected`→`open`、`panel_bg_color`→`panel_fill`、`size_vec2`→`resolution_vec2`、`Id::new` 弃用 | 改 UI 前直接 grep 本地 crate 源码（cargo registry egui-0.38.0/src）核对，别信记忆 |
| 17 | **中文 Windows 脚本编码**：cmd 按 ANSI/GBK 解析 `.bat`（UTF-8 中文注释/echo 被拆成乱码命令，实测发生）；PowerShell 5.1 读无 BOM 的 UTF-8 `.ps1` 同样乱码 | `.bat` 一律 ASCII-only（启动卡兹大陆.bat 有注释提醒）；`.ps1` 含中文必须带 UTF-8 BOM；bat 引用中文_英文命名的脚本时用运行时通配解析、不写中文字面量 |
| 18 | **egui Context 锁嵌套死锁**（T90 实测）：`ctx.data_mut` 闭包内再调 `ui.input` 等 Context API——两者都拿 Context 的 RwLock；debug 构建 epaint 10s 后 panic（`DEBUG PANIC: Failed to acquire RwLock write`），release 是普通锁会**真挂死** | `input` 等读取一律放 `data_mut`/`data` 闭包**之外**；闭包内只碰 data 本身 |
| 19 | **egui 动画新 id 首帧直达目标值**（T15 实测）：`animate_value_with_time` 对首次出现的 id 直接返回 target（动画管理器 None 分支 from=to=target），带时间戳做盐的 id 每次都是新 id——淡入整段跳过。另：Area 无内容时 `ui.max_rect()` 是空 rect，`rect_filled` 画不出来 | 时间戳盐的动画改手动时间插值 + 未到位时 `request_repaint`；Area 里画固定尺寸内容先 `Rect::from_center_size` 自算，不依赖 `ui.max_rect`（toast.rs 两处均此修法） |
| 20 | **`cargo check` ≠ `cargo build`——跑 exe 验证前必须 build**（2026-12-09~10 三次误判同源）：check 只到元数据，exe 还是旧代码；旧实例/旧 release 的行为被当成新代码的 bug（Ctrl+S「无反应」实为 release 旧、散文件缓存实为旧 exe 在跑） | 改码后的实机验证流程固定为：`cargo build -p kz-app` → **杀掉全部旧实例**（`tasklist` 确认）→ 再启动；多实例并存时按 PID 区分（`Get-Process -Id`） |
| 21 | **模拟输入取证两坑**（T15 收口实测）：①PowerShell 每次调用都重新 Add-Type 编译（冷启动实测 ~1.5–2s），按预估时刻触发的点击整体后漂、落到 ffmpeg 捕捉窗口之外（T15 展开过渡两次没拍着同因）；②录制中途用户窗口会盖到目标窗口上（同属 TOPMOST band 的窗口按激活序排），继续发点击就落进**用户正在用的窗口**（T15 收口轮实际发生，单击无实害但必须杜绝） | 全部动作放**一次** PS 进程内（Add-Type 编译一次，内部 sleep 定时多次点击）；每次连拍前先抓小图确认目标窗口仍在置顶层、窗口 rect 未变；**用户在操作机器时立即停止模拟输入**；坐标换算注意本机 ppp≈1.25（125% DPI），gdigrab 物理像素 = SetCursorPos 物理坐标 1:1 |
| 22 | **egui 0.38 `with_layout(right_to_left(Align::Center))` 在满高容器（如右面板）里吃掉整块高度**：✕ 之类单件被摆到垂直中心，**后续内容全部排在面板底缘之外被裁掉**——表现为「面板只有一颗 ✕、内容空白」（T14/T15 验收截图即此状态但当时未察，T16 实机复现修复）；在内容驱动高度的浅容器（如 horizontal 行）里同写法正常 | 面板里画右上角小件用 `Layout::right_to_left(Align::Min)`；RTL+Center 只用于确实想要「占满高度并垂直居中」的场合；面板内容改布局后必须实机选卡验证渲染（截图为证，别只看「面板出现了」） |
| 23 | **`Painter::image` 第 4 参是 tint（颜色乘法）不是底色**（T19 实测踩坑）：选中态传黑 tint 把白色 `_w` 图标乘成黑标、黑底上隐形——截全图看不清，**裁剪放大**才定位到 | tint 恒传白（`style::BG`）= 保持纹理原色；「反白」效果靠换白色素材文件实现（如 nations `_w` 变体），不靠 tint 上色。截图看不清的元素先裁剪放大再下结论 |
| 24 | **PrintWindow 对 egui GPU 窗口抓帧不可信**（T93 实测）：PW_RENDERFULLCONTENT 抓到的帧与实际渲染不一致——右详情面板被拍成 80px 挤右缘，同帧 debug 日志实测内容宽 323（=340 面板−滚动条/margin），GPU backbuffer 在 WM_PRINT 同步重绘路径下错乱。连带：SendKeys 前必须 SetForegroundWindow——SetWindowPos TOPMOST 只保证 z 序不给键盘焦点，首测 F8/Enter 全落空 | egui 窗口取证一律用 **DPI-aware CopyFromScreen**（SetProcessDPIAware 后 GetWindowRect/CopyFromScreen 物理 1:1）；模拟键盘先激活窗口再 SendKeys；「截图与代码行为矛盾」时先用 debug 日志锚定真实状态再怀疑截图 |
| 25 | **stdout 重定向到文件时是块缓冲，「日志停更」≠「程序卡死」**（T94 验证实测）：println! 输出到重定向文件时积累满块（数 KB）才刷盘，debug 预热日志停在第 54 行数分钟，实际预热早已完成、主界面已就绪——差点误判 worker 卡死 | 判断进程实时状态别依赖重定向日志的「最后一条」：看产物文件 / 截屏 / CPU 时间；需要实时日志时留终端行缓冲或显式 flush |
| 26 | **SetForegroundWindow 校验通过 ≠ 前台保持——模拟键盘会被用户输入瞬间抢断**（T94 验证实测）：发 F11 前 500ms 校验 FG=HWND 一致，SendWait 到达时用户正在打字，前台已被抢回（截屏实证 fg=False、按键落进用户编辑器）——坑 #21 的时序强化版：校验只能证明「那一刻」在前台 | 取证触发优先走**免键盘通道**：`KARZS_DEV_SHOT` 环境变量自动快照（T94，拍完自退、零前台竞争）；模拟键盘只在与需求方约好「不碰机器」的窗口期使用 |
| 27 | **`horizontal(shrink)` 里嵌 `with_layout(right_to_left)` 会把右侧内容叠回左侧长标签上**（T93 R4 放大复核实测）：属性表 `attr_pair` 旧写法 = horizontal{label(标签); RTL{label(值)}}——horizontal 容器宽只包内容，RTL 从容器右缘向左排，3 字标签（「导入码」「卡池」）的末字被值覆盖（全图目测看不出，**裁剪放大**才实锤；坑 #22 的同族新形态：RTL 嵌套问题第三种表现） | 「标签左 + 值右」两端对齐改整行 `allocate_exact_size` 后 painter 两端定位（cards.rs attr_pair）；嵌 RTL 前先问容器是 stretch 还是 shrink |
| 28 | **静止零重绘会让「按帧计数」的自动化取证永不触发**（T93 R4 实测）：自动快照流程 frame 40 选卡 → M-05 淡入结束界面静止 → egui 不再重绘 → ui() 不执行 → frame 停在 ~47，阈值 70 永远到不了（进程空转、无产物无日志） | 取证/动画类按帧流程在完成前显式 `ctx.request_repaint()` 保活，拍完置 None 自恢复 T90 静止语义；「进程活着但无产物」先查帧循环是否已静止 |
| 29 | **egui 0.38 API 四处**（T96 实测）：①`ScrollArea::scroll_offset` 大值**不钳制**——内容整体滚出可视区（侧栏全白实拍取证）；②`Color32::from_white_alpha` 非 const、const 场景编译错（`from_black_alpha` 是 const ✓）；③`Galley` 无 `.width()/.height()`，只有 `size()`；④自由函数 `popup_below_widget` 已移除，`Vec2` 无 `try_normalized` | ①Panel 内 ScrollArea 滚轮实测失效（悬停门控 + 动画距离比例计时 + offset 记账不进布局，四路通道全败；`ui.cursor()` 在滚动 Ui 内返回 inf 不可信）→ **左右侧栏改自绘 `scroll_region`**（视口裁剪 + 滚轮/拖把直接改偏移，cards.rs，确定性零动画）；②const 白半透用 `from_rgba_premultiplied(v,v,v,a)` 预乘替身；③一律 `galley.size().x/.y`；④下拉菜单用 `Popup::menu(&resp).show(...)` + `ui.close()`。改 UI 前先 grep 本地 crate 源码（坑 #16 强化）。**连带发现：窗口 900 逻辑高 > 本机屏 864 逻辑，底缘内容出屏——取证截图前先 OuterPosition(0,0) 归位；是否钳制初始窗高待需求方拍板** |
| 30 | **对照物选错 = 白干一轮**（T93→T96 教训）：样机有**两层实现**——`redesign/src` 交互式 HTML 源（自带实时数据 1745、控件 `.kz-tg/.kz-chip` 26px 高）与 live 版 `components.css .pill`（9.5px/17px）——T93 对着 PNG 目测把 live 版 pill 规格当成样机规格，需求方实机一对照即「压根没改」；且「验收通过」只对任务卡清单负责，不等于「像样机」 | 界面对照一律以 **`旧库/design/app-shots/redesign/src/` 交互源**为准（可 grep CSS/JS 实值、组顺序、数据，PNG 目测只作旁证）；「完全出错」类反馈先取证实拍 + 并排源码定位差距，再列偏差清单拍板，不带猜动手 |
| 31 | **缓存「可打开 ≠ 有效」**（QOI 格式试验实测）：preheat 原快路径只验 zip 能否打开——换条目格式后旧格式缓存照样通过，但条目名对不上会让运行时**全量跌回源图全解码慢路径**，且无任何报错 | 缓存换格式/结构升级必须带**哨兵校验**：快路径先查首个条目的新名是否存在（`by_name(...).is_ok()`），缺失即删重建；本次已随 git checkout 回退消除，将来再动缓存格式（含换回 QOI，决策 #53）照此办 |
| 32 | **dev-shot 取证钩子在 release 不自退**（QOI 实测踩坑）：取证钩子 = debug + feature 双门，release 下 `KARZS_DEV_SHOT` 只预热不拍不自退——进程开着像「卡死」；且性能日志全在 `cfg(debug_assertions)`，release stderr 为空 | 测 release 性能用「**缓存体积连续 3s 稳定**轮询法」判完成（每秒 stat 一次 + 60s 硬闸门超时 taskkill）；别指望 release 里取证钩子自退，也别用「命令没输出」判断卡死 |
| 33 | **debug 口径性能会严重误导**（QOI 试验实测）：QOI 预热 debug **187s** vs release **4s**（7 倍假象）——image/qoi 这类逐像素字节循环在无优化构建下惩罚远高于 JPEG 的 DCT 路径，JPEG 自己反而不明显 | 性能预估、A/B 对比一律用 **release 构建**；debug 只用于功能验证与带日志的诊断，debug 数字禁止写进任何验收/决策文档 |
| 34 | **裁 eframe feature 连带砍掉字体回退链 → 图标变豆腐块**（#54 glow 落地实机反馈）：顶栏「收起 ▴ / 展开顶栏 ▾」的 ▴/▾（U+25B4/BE）字形**不在思源黑体、也不在 egui 回退链（Ubuntu-Light）**，此前靠 eframe 默认 feature `system_fonts`（系统字体回退层）兜底；#54 `default-features = false` 把它连带裁掉 → 需求方实机见乱码块。MEDIUM 字族（main.rs dev_fonts）更狠——只挂思源黑体两个字体、零回退 | 图标类字形**一律不依赖字体**：painter 画线（T14 ✓ 角标先例；top_bar.rs `tri_button` 两处调用点）；**裁 feature 前先查它的运行时副作用**（system_fonts ≠「加载字体」，是缺字兜底层）；新构建验收必须全 UI 扫一遍——豆腐块类回归只在截图/实机现形，编译测试全绿发现不了 |
| 35 | **kz-media 自建 worker 池的异步加载不受 kittest 等待机制管辖**（T95 实测）：`wait_for_pending_images(true)`（默认即开）只追踪 egui 内置 load 机制——kz-media 纹理走自建线程池，headless 快照时卡图加载进度每遍不同 → 真卡图基线第一遍生成、第二遍就 diff（official/mixed 实际发生） | 快照测试构造时把卡图目录指向**不存在的路径**（`build_app_with` 的 `media_img_dir = Some(空路径)`）→ failed 集机制（条目 29）全灰底瓦片 → 基线 = 确定性布局骨架；快照绑布局不绑卡图内容 |
| 36 | **egui label 在 accesskit 树中的形态 = role Label + value，没有 label 字段**（T95 探树实测）：`get_by_label` / `get_by_label_contains` 匹配的是 label 字段，侧栏组题（「国家」「费用」等 8 组）全是 Label role 节点、文本在 value——按 label 查恒空，误判「不可达」 | 组题可达性断言按 **value 匹配**（`Node::value()`）；「accesskit 树查不到」先探树看实际形态再写断言（`get_all_by_label_contains("")` + Debug 打印即探树）；自绘交互元素才需要补 WidgetInfo |
| 37 | **kittest 的时钟与事件和默认值差很多**（T29 实测踩坑）：`Harness` 默认每步 0.25s、最多 4 步；`step()` **一步只送一个事件**——点一下 = 移动 / 按下 / 抬起共 3 步，按一次键也是多个事件分多步送；egui 悬停提示延迟 0.5s。照默认值写交互测试 = 点了没反应、提示没出现、动画 settle 不了 | 交互测试的 harness 显式 `with_step_dt(1/60).with_max_steps(2000)`；点击 / 按键后用 `run()` 或按事件数 `run_steps`；等提示至少 30 步；动效中间帧用「把起点往回拨」的办法拍确定性帧 |
| 38 | **kittest 未绘制处是透明黑，且「既有测试全绿」≠「新功能被测到」**（T29 交接降级根因）：wgpu 渲染器清屏色是透明黑，没画到的地方在黄金图里像黑底——不是缺陷（软渲染实机每帧清成白底）。更要命的是 T29 当初「106/106 + clippy 0」就标了 ✅，但星标 / Delete / 确认浮层 / Esc 没有一条测试点过，补测当场抓到 6 处问题（Delete 键根本没映射） | 黄金图看到黑底先查像素 alpha；每个交互任务**必须带真点击 / 真按键的测试**，自绘按钮补无障碍标签（读屏也需要）测试才找得到；写库路径用临时用户库真落库再回读 |
| 39 | **`Overlay::close(now, t_now)` 第二个参数是「此刻进度」不是时长**（T29 补测抓到）：确认浮层传了 `close_dur`、新建卡组浮层传了 `open_dur`，关闭瞬间面板先掉到 18% / 30% 再淡出——肉眼是跳一下；另：非强制的 `taskkill /IM` 信号到不了主窗口（程序照常运行），退出留痕失败 | 关闭一律走 `Overlay::begin_close(now, in_dur, out_dur)`；要正常关闭程序就 `PostMessage(WM_CLOSE)` 到 MainWindowHandle |
| 40 | **取证脚本的两个坑**（T32 实机 curl 踩到）：① Node `fetch`（undici）**不让脚本设 `Host` 头**，悄悄用真实地址——带假 Host 的请求照样 201，会被读成「Host 校验失效」，或者根本没验到却以为验了；② Git Bash 里 `cmd &` 之后 `$!` 对应的 winpid 是 **bash 包装进程**，`taskkill` 杀的是 bash、真正的服务还在监听 | 验 Host 校验一律 `curl -H`；关测试实例先 `netstat -ano` 找监听端口对应的 PID，`tasklist /FI "PID eq N"` 核对映像名再 `taskkill /F /PID N`——**绝不按映像名杀**（会把需求方开着的界面一起关掉） |
| 41 | **注释和验收文档里写的行为，不一定是实现**（T32 契约测试抓到）：kz-store 测试注释和 T25 验收写「软删卡组的名字不复用」，实现是只看未删除的行、名字会被复用；那条测试删的卡组改过名，断言对两种实现都成立，所以一直没暴露。界面建卡组也从界面缓存取号，不走存储层函数 | 把别处读来的行为口径写进新契约 / 新接口之前，先用一条测试对一下现状；对不上 = 「文档与代码不一致」，**先报告再动**，不要顺手把实现改成和注释一致 |
| 42 | **kittest 的「带修饰键事件」会在事件之后自动松开修饰键**（F11 连拍实装时踩到）：`event_modifiers` / `key_*_modifiers` 入队的是「修饰键按下 → 事件 → 修饰键松开」，拿来测「按住」下一帧就被判成松手；另外修饰键走输入状态，按键事件自带的 `modifiers` 字段不算数 | 测按住：单独 `h.event(ModifiersChanged(..))` 再发按键事件；连拍这类每帧请求重绘的状态用 `run_steps(n)`，`run()` 等不到静止会 panic |
| 43 | **Miraheze 系 wiki 对命令行请求返回人机验证页**（换澳新图标时踩到）：curl、抓取工具、接口拿到的都是「Checking your connection…」 | 用应用内浏览器打开页面，从页面里取 `static.wikitide.net` 的原图地址再下载；下载的图放独立临时目录 |
| 44 | **判读真机截图别靠缩小后的预览图目测坐标**（T33 轮连裁十几次都对不上）：预览图上的行号和原图差几十像素，越裁越偏；取证通道 `home:<y>` 的滚动值还是按 792 高的视口写死的 | 先用像素统计定位文字所在的行和列（按亮度数每行像素），再按算出来的坐标裁；`home:<y>` 在别的视口高度下页底对不齐 |
| 45 | **kittest 快照在并行满载下偶发单测失败**（T33 轮全量 124 跑挂过一次 `overlays_close_from_current_progress`，0.01s 即 panic；单跑 3 次 + 全量 `--no-fail-fast` 重跑均绿） | 门禁以「单测复跑 + 全量不 fail-fast 重跑」双确认为准；偶发失败先复跑再排查，不急着改代码 |
| 46 | **批处理脚本对同一文件「多处替换 + 追加」各自从原文算，后写覆盖先写**（补记六十四轮文档同步踩到）：edit 与 append 生成两份独立全文，落盘时 append 版把 edit 版覆盖，状态行等多处编辑静默丢失，下一轮才暴露 | 同一文件的多处改动必须在内存里串行累积后再一次性落盘；落盘后抽查关键行确认编辑真的在 |
