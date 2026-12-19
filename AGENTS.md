# Karzsland 卡兹大陆（Rust 版）

KARDS 卡牌的本地全中文工作台：Rust 全量复刻旧版 9 个页面（查卡、组卡、测评白板、数据分析、DIY 制卡、设置，决策 #35）；egui 桌面应用，运行时零外网。非官方粉丝项目。

## 技术栈
- Rust 1.100（MSVC）；GUI = egui/eframe 0.38；HTTP 仅可选适配层（axum，默认关）
- 存储：官方数据内存加载（`data/` 只读）+ 用户库 SQLite；版本基线见 decisions #20

## 常用命令
| 目的 | 命令 |
|---|---|
| 编译检查 | `cargo check` |
| 测试 | `cargo nextest run` |
| 跑界面 | `cargo run -p kz-app` |
| 无头接口（可选） | `cargo run -p kz-app -- serve` |
| lint / 格式 | `cargo clippy --workspace` / `cargo fmt` |
| 产物清理 | `cargo clean`（D 盘 <30G 必清） |

## 目录地图
- `crates/kz-core` 领域规则/编解码（纯函数零 IO）｜`kz-store` 打开数据源+user.db+迁移｜`kz-media` 缩略图纹理
- `crates/kz-api` 可选 HTTP 适配器（默认不启动）｜`kz-app` egui GUI（bin: karzsland）｜`kz-ffi` 移动桥（占位）
- `data/` 纯官方只读（运行必需：jsonl 五件套 + cards.zip 卡图容器）｜`docs/reference/` 非运行时资料（卡牌 md / AI 索引，决策 #100）｜`用户数据_user/` 程序唯一可写区｜`docs/` 文档体系｜`clients/` 移动壳｜`tools/` 工具脚本

## 硬性约定
- `data/` 整目录只读无例外；可写区仅 `用户数据_user/`（决策 #29）；卡图文件名=卡 ID 禁改名；user.db 结构变更必须走迁移
- 设计语言 = 旧库「方案 A」实物（黑白灰，唯一落点 kz-app/src/style.rs，决策 #34）；违规卡=置灰禁用（非弹窗）
- 错误处理：库 thiserror / 应用 anyhow；生产路径禁 unwrap；crate 依赖方向见架构手册 §2
- HTTP 不是骨架：默认不监听任何端口（决策 #21）；新增依赖先说明理由
- 质量目标：体积小 / 运行快 / 方便改 / 易维护（决策 #25）；程序优化原则：磁盘占用小、内存占用小、响应快、极高帧率（决策 #67，60fps 硬目标）——新依赖、新资源、新目录与性能实现都要过这一关

## 上下文入口（新会话必读，按序）
1. `docs/current-state.md`（现状一页）
2. `docs/INDEX.md`（总索引 + 写入路由表）
3. `plan/INDEX.md`「进行中」区（领任务；任务分册在 `plan/tasks/active/`，不入库）

## GitHub
远端 = [科赫勒-埃法拉希乌斯/卡兹斯兰 --- Kochler-Efarahius/Karzsland](https://github.com/Kochler-Efarahius/Karzsland)（旧 Karzsland 仓不动）。**上传已放开（决策 #107）**：agent 任务收尾自行 commit + `git push origin main`，不再等手动存档；不入库红线不变（`用户数据_user/`、截图取证、本机 bat，#51/#52/#29）。需求方手动入口 = 桌面「卡兹大陆-上传」/ 根目录 `上传卡兹大陆.bat`（同 add + commit + push，本地文件不入库 #51）。

## 行为纪律
- 一次只做一项；没实测通过不标完成；验证贴实际输出，不用「应该可以」；界面任务按 `docs/design/ui-baseline.md` 逐行打勾
- 每轮收尾：更新 `plan/tasks/active/` 任务分册 + 同步 current-state（按日进度流水已取消，方案 v1），然后自动 commit + push 上传（决策 #107，不再等手动存档）
- 产物落点一律查 `docs/INDEX.md`「写入路由表」；截图/取证材料只存本地不入库（决策 #51）
- 架构级决策追加 `docs/decisions/`（一条决策一个文件，入口 INDEX.md；必须带放弃的方案）；新坑追加 known-pitfalls
- 不顺手重构、不升级依赖；文档与代码不一致先报告；扩大范围先停下确认
