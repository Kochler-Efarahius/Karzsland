---
最后核对：2026-12-10
状态：🔨 待需求方过目（自动化验收已全绿，数字见验收对照表）
---

# T95 · kittest headless 快照测试（决策 #50 通道 A）

## 目标与前置

- 目标：`cargo test` 产出确定性界面快照 + accesskit 树断言，验收自动化基建。
- 前置：M1 收口 ✅；**kittest↔egui 0.38 配对已核**（2026-12-10，crates.io 实查：egui_kittest 0.38.0 依赖 egui ^0.38.0）。

## 实施

1. **kz-app lib 化**：`[[lib]] kz_app`（src/lib.rs）+ App 本体抽出 src/app.rs——bin（karzsland）与 harness 共用同一份 `App::ui` 渲染路径；main.rs 只留进程启动（40 行）。
2. **dev-dep**：`egui_kittest = { version = "0.38", features = ["snapshot", "wgpu", "eframe"] }`——wgpu 仅测试构建，主渲染器保持 glow（#54）；`Harness::new_eframe`/`builder().build_eframe` 直接驱动 `impl eframe::App`。
3. **测试驱动入口**：`build_app_with(cc, data, with_preheat, media_img_dir)`——测试传 `Some(空路径)` 让瓦片全灰底；`CardsPage::set_mode / set_view` 受控切换（直赋值不记淡入时刻，快照要布局基线不是动画中间帧）。
4. **首批用例**（`crates/kz-app/tests/snapshots.rs`，黄金文件 `crates/kz-app/tests/snapshots/`）：官方网格 / 官方列表 / 混合模式 / DIY 空态四张全页快照（1440×900，T96 并排核验口径）+ 侧栏无障碍断言。
5. **无障碍断言**：侧栏 8 组题（兵种/费用/国家/稀有度/套装/现役状态/卡池/关系）accesskit 树可达性——egui label 自带 accesskit 节点（role Label + value），断言按 value 匹配；现状免补标注即过，未来自绘交互元素退化会被此测试拦住。

## 关键决策与坑（新坑 #35 / #36 入档）

- **快照确定性 = 灰底化**：kz-media 自建 worker 池的异步卡图加载不受 kittest `wait_for_pending_images` 管辖（它只追踪 egui 内置 load 机制），真卡图首跑生成基线后第二遍即 diff——卡图加载进度不确定。解法 = 测试构造卡图指向不存在路径 → failed 集（条目 29 既有机制）→ 全灰底瓦片，快照定格为纯布局骨架。黄金文件随之绑定「布局 + 文本 + 图标」，不绑卡图内容。
- **快照落点锚死 crate 内**：`snapshot_options(name, &opts())` 显式传 `CARGO_MANIFEST_DIR/tests/snapshots`（output_path 相对 cwd，nextest 从 workspace 根跑会被劫走；builder `with_options` 传递链实测未生效，显式传为文档保证路径）。
- 临时产物（diff/old/new）已 gitignore；黄金基线入库 = 测试资产（决策 #55②）。

## 验收对照（任务卡四条）

| # | 任务卡验收 | 结果 | 证据 |
|---|---|---|---|
| 1 | `cargo nextest run -p kz-app` 产出快照与断言 | ✅ 13/13（原 8 单测 + 新 5），连续 3 遍全绿（确定性实证）；workspace 口径 **45/45** 全绿 | 命令输出；黄金文件 4 张 |
| 2 | 改布局→基线 diff 可复现 | ✅ GROUP_PAD_V 10→40 临时改动 → FAIL + diff.png（侧栏位移区红色高亮，其余黑）→ 还原 → PASS | 实测过程记录于进度日志 |
| 3 | release 产物体积不变 | ✅ **8.02MB**，与 #54 基线持平（wgpu 栈仅在 dev-deps，不进产物） | `cargo build --release` 实测 |
| 4 | 新依赖报备 | ✅ egui_kittest = egui 官方测试框架（egui 团队维护，跟 egui 版本走）；仅 dev-deps 不进产物；理由 = 决策 #50 通道 A 既定选型 | Cargo.toml [dev-dependencies] 注释 |

**门禁汇总（2026-12-10 实测）**：`cargo nextest run --workspace` → 45 passed / 0 failed；`cargo clippy --workspace --all-targets` → 0 warning；release exe 8.02MB。

## 窗口初始高钳制（决策 #55④，本轮顺带实施）

- 实施：App 首帧读 `GetSystemMetrics(SM_CYSCREEN)`（手写 extern，dev_shot.rs 同款纪律不引 windows crate）÷ `native_pixels_per_point` = 屏幕逻辑高；900 超出时 `ViewportCommand::InnerSize(1440, min−40)`，下限 600。
- 实测：`[kz] 窗口初始高钳制：900 → 824（屏 1080px / ppp 1.25 = 864 逻辑）`——窗口像素 1077 ≈ 824×1.25+边框，落屏内；取证图 f11-20261210-232101 佐证。**待需求方实机复认**。

## 待需求方过目

1. 四张黄金文件（本目录 PNG，直接看图）；
2. `UPDATE_SNAPSHOTS=true cargo nextest run -p kz-app` 的更新流程口径；
3. 窗口钳制实机手感（重开程序即新版）。
