---
状态：✅ 随发现追加
最后更新：2026-12-10
上游来源：实践与旧库教训
---

# 已知坑 · known-pitfalls

> 格式：现象 → 原因 → 解法。新坑追加在表尾。

| # | 坑 | 解法 |
|---|---|---|
| 1 | egui 的字形引擎（ab_glyph）**只吃 TrueType 轮廓**，思源黑体官方 OTF（CFF）加载报错 | 用 `source-han-sans-ttf` 转换版（决策 #3/#18）；新增字体先确认是 glyf 轮廓 |
| 2 | egui 默认样式自带圆角/阴影/紫色选中——直接用 = AI 味 | `kz-app/src/style.rs` 整体覆写（设计语言文档 Do/Don't 第 6 条） |
| 3 | egui 一个字体族只有一份字号表，**没有真正的字重切换** | 标题用自定义 `FontFamily::Name("medium")` 挂 Medium 子集；strong() 是描边模拟 |
| 4 | 卡图文件名即卡牌稳定 ID，**改名等于换卡**（旧库铁律） | 永不改 `data/卡牌图片_images/` 文件名；卡名修正走数据更新流程 |
| 5 | `data/` 官方数据禁手改——改了下次迁移会被覆盖且无对账 | 官方数据变更只走旧库流水线 + 拷贝（data/README 更新流程） |
| 6 | 长脚本接 `\| head` 在 Windows 缓冲下可能 OSError EINVAL 崩掉后半段（旧库 T37 实际事故） | 长脚本不接管道 head；要抽查用输出重定向再单独读文件 |
| 7 | 中文路径下个别工具（ImageMagick freetype）读不到文件 | IM 类工具走 `D:/ai-tools` ASCII 短链；cargo/rustc 实测无碍 |
| 8 | CRLF/LF 混用会让 diff 噪声爆炸 | 仓库已设 `core.autocrlf=false`；新文件统一 LF |
| 9 | 回收站落地之前（M6 的 T50），删除仍是**永久**的（决策 #36 起改为软删进回收站） | 落地前所有删除路径必须二次确认；测试一律用临时数据 |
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
