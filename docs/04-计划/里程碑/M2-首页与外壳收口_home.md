---
最后核对：2026-12-10
状态：🔨 待开工（T94 已完成，其余任务未开工）
---

# M2 · 首页与外壳收口

**收口标准**：首页与样机 01 逐项对照通过；字体换成子集；release 下首帧和内存有实测数；`karzsland serve` 能按契约返回基础与卡牌接口。
**对照样机**：01-home、01-home.full（下半部分在 T33 / T62 / T81 / T83 陆续填满，本里程碑先留空位）。
**任务顺序**：T94 ✅（已完成，决策 #50 通道 B 取证钩子，验收见 [T94-F11取证钩子.md](../../07-验收/M2-首页与外壳收口_home/T94-F11取证钩子.md)）→ T95 → T08 → T22 → T06 → T23（T06 只依赖 M1 的 T16，可以提前）。

### T95 · kittest headless 快照测试（决策 #50 通道 A）
- 目标：`cargo test` 产出确定性界面快照 + accesskit 树断言 + 事件注入交互（点击 / 输入绕开 IME），验收自动化基建。
- 前置：M1 收口；**开工前先核对 kittest↔egui 0.38 版本配对**（kittest 跟 egui 版本走，若 0.38 无配对版则报告需求方再定，不动工）。
- 步骤：
  1. kz-app dev-dependencies 加 egui_kittest（不进 release 产物）；核对 renderer 与**当前渲染器（glow，决策 #54）**快照色彩一致性。
  2. 主界面渲染路径抽 harness 可复用入口（CardMedia 用 harness ctx 构造；style::install + dev_fonts 复用；动效多跑帧收敛后快照）。
  3. 关键 widget 补无障碍标注（label/role）——手绘元素按页面渐进补，卡牌库侧栏 / 顶栏先行（服务收口对照）。
  4. 首批用例：卡牌库三模式 + 侧栏布局基线（1440×900，T96 并排核验的确定性复验手段）；快照黄金文件 `tests/snapshots/`。
- 涉及：`crates/kz-app/src/main.rs`（渲染入口抽取）、`crates/kz-app/Cargo.toml`（dev-dep）、新目录 `crates/kz-app/tests/`
- 验收：`cargo nextest run -p kz-app` 产出快照与断言；改布局→基线 diff 可复现；release 产物体积不变；新依赖报备（egui_kittest = egui 官方测试框架，理由记录进任务卡收尾）。
- 规模：中

### T08 · 字体子集（沿用原编号）
- 目标：界面字体换成按数据字符集裁过的子集。
- 前置：无。
- 步骤：
  1. 写 `脚本_scripts/subset-fonts.py`（pyftsubset）：字符集 = cards.jsonl 全字符 + ASCII + 常用标点 + 界面用到的字。
  2. 生成 Regular / Medium 两个子集，放 `crates/kz-app/assets/fonts/`，附 OFL 许可文件。
  3. 字体加载改成优先加载子集，系统微软雅黑兜底。
  4. 抽查全部卡名渲染无豆腐块。
- 涉及：`脚本_scripts/`、`crates/kz-app/assets/fonts/`、`crates/kz-app/src/style.rs`
- 验收：子集 ≤ 4MB / 字重；界面无豆腐块；`data/README.md` 的更新流程第 3 步指向这个脚本。
- 规模：中

### T22 · 首页
- 目标：首页上半部分与样机 01 一致，有今日一卡。
- 前置：T15；需求方定 P3（hero 图来源）。对照：H1–H5、H10。
- 步骤：
  1. hero 图按 P3 的结论放素材；没定之前先留白，不阻塞。
  2. 上半部分：资料库介绍、检索框（回车跳卡牌库并带入关键词，调 T16 的搜索函数；框旁的快捷键提示读键位表）、「进入卡牌库」「新建卡组」两个入口。「新建卡组」是新建卡组的主入口之一（顶栏无「新建卡组」按钮，决策 #40）：T28 做出来之前点击先提示「后续里程碑接入」。
  3. 今日一卡：按日期从可构筑的官方卡里定一张。日期到卡序号的换算放 kz-core（日期由调用方注入，可测试）。「查看」跳卡牌库并选中；另两个动作先提示「后续里程碑接入」。
  4. 页脚：快捷键入口、官方库版本、数据条（卡牌 / 关系数字先出，其余为 0）。
  5. 下半部分先留空位，T33 接卡组数据。
- 涉及：新文件 `crates/kz-app/src/pages/home.rs`、`crates/kz-core/src/`（每日一卡的换算函数）
- 验收：产品文档 6–9；同一天两次启动，今日一卡相同。
- 规模：中

### T06 · 接口骨架 + 基础与卡牌（沿用原编号）
- 目标：`karzsland serve` 能跑，基础与卡牌接口按契约返回。
- 前置：T16（筛选逻辑已在 kz-core）。
- 步骤：
  1. kz-api 搭 axum 应用、统一错误体、请求日志；`karzsland serve` 子命令接上（永不弹窗，决策 #28）。
  2. health / meta / stats。
  3. cards 列表（模式、搜索、各组筛选、排序）、详情（含关联卡）、随机 N 张。总部占位名直接来自 kz-core 的映射，不做 HQ 接口（决策 #30）。
  4. utoipa 派生 OpenAPI + 本地 swagger 页。
  5. 写 `docs/03-技术/接口契约_api-contract.md` 第一册；加契约测试（axum 测试客户端）。
  6. 核对默认启动不监听任何端口。
- 涉及：`crates/kz-api/src/`、`crates/kz-app/src/main.rs`（serve 子命令）、新文件 `docs/03-技术/接口契约_api-contract.md`
- 验收：按契约文档 curl health / cards 返回 200 与正确计数；默认 GUI 模式下 `netstat` 看不到监听端口；`cargo nextest run --workspace` 全绿。
- 规模：大

### T23 · release 构建与性能复测
- 目标：拿到 release 下首帧和内存的实测数，判断离目标多远。
- 前置：T08。
- 步骤：
  1. `cargo build --release -p kz-app`，记录 exe 体积。
  2. 冷启、暖启各 3 次，记录双击到首页的时间。
  3. 记录常驻内存（工作集和私有字节），与既有测量值对比（glow 前口径 debug 317MB、release 303MB）。
  4. 把纹理缓存、字体占用拆开量，定位大头。
  5. 写结论：达标 / 不达标。不达标给出选项，报需求方定（P4 路径：T08 后复测，仍超标再报，决策 #46）。
  6. 动效在 release 下复测（动效规范 §5）：放大浮层连开 10 次，帧间隔是否均匀；界面静止 10 秒，帧数增量和 CPU 时间增量。
- 涉及：`docs/07-验收/`（性能记录）；必要时 `crates/kz-media/src/lib.rs` 的缓存上限
- 验收：`07-验收/` 里有四个数字——首帧、内存、exe 体积、静止零重绘——各带测量方法。
- 规模：小

## 收口验收

| # | 检查项 | 证据 |
|---|---|---|
| 1 | 设计对照 X1–X5、H1–H5、H10 逐行打勾 | 并排截图：01 |
| 2 | 产品文档 1–11 逐条点验（首页下半相关的 10 留到 M3） | 实测输出 |
| 3 | 接口第一册 curl 记录 | 命令输出 |
| 4 | 性能四个数字 + 是否达标的结论 | 验收记录 |
| 5 | `cargo nextest run --workspace` 全绿、clippy 零警告 | 命令输出 |
| 6 | 需求方过目 | 验收记录状态 |
