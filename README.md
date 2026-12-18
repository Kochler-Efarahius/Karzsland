# Karzsland 卡兹大陆 — KARDS 辅助工具（Rust 版）

> [!IMPORTANT]
> **非官方粉丝项目 · 版权声明**
>
> Karzsland 是基于 1939 Games 的「社区内容政策」创建的粉丝项目。KARDS 的游戏名称、卡牌名称与描述、卡牌美术、图标及其他资源的最终版权归 1939 Games 所有。本项目为无偿粉丝项目，仅用于非营利的社区学习与交流。完整条款见 [版权声明_copyright](docs/90-参考/版权声明_copyright.md)。
> 许可证：代码 [MIT](LICENSE)、数据与文档 [CC BY-NC 4.0](docs/90-参考/LICENSE-CC-BY-NC-4.0.txt)；第三方游戏素材不在授权范围内。

KARDS 卡牌的本地全中文工作台与数据库：卡牌检索、卡组构筑、`%%` 导入码互通、测评白板、抽牌概率分析、DIY 制卡。Rust 全量复刻旧 Python 版的 9 个页面（旧库见 `D:\桌面\卡兹陆\卡牌数据库`，只读参照）——**egui 原生桌面应用**，设计语言复刻旧库「方案 A」实物（黑白灰体系，决策 #34），运行时零外网、默认不监听任何端口。

## Windows 安装和便携使用

普通用户从 GitHub Releases 下载：打开 [Releases 页](https://github.com/Kochler-Efarahius/Karzsland/releases/latest)，下载 `Karzsland-vX.Y.Z-Portable.zip`（便携版，解压即用），并核对 Release 附带的 `SHA256SUMS.txt`（PowerShell `Get-FileHash <文件>`）。解压后请保留完整目录结构。

开发者的本地候选包在 `发行产物/` 的版本子目录中（不随仓库分发），核对方式同上。

| 版本 | 启动与更新 | 用户文件 |
|---|---|---|
| 安装版 | 运行 Setup，默认优先安装到 `D:\Karzsland`，不可用时改为当前用户程序目录。升级先退出旧版，再运行安装包。可从 Windows 设置卸载。 | `%LOCALAPPDATA%\Karzsland\用户数据_user`，卸载保留 |
| 便携版 | 将 Portable.zip 完整解压到可写目录，双击 Karzsland.exe。升级先解压到新目录，再从已退出的旧版复制整个用户目录。搬移时保留 portable.flag。 | EXE 旁的 `用户数据_user` |

升级前请退出程序并另存用户目录，包含卡组、备份和 DIY 素材。官方卡图和数据随完整版本更新。重装或移动前请勿删除唯一的用户目录。双击重复启动同一用户库会尝试唤醒原窗口。

卸载便携版时，先退出并把 `用户数据_user` 备份到程序目录以外，再删除解压目录。更新官方数据时，安装版覆盖安装完整新版，便携版按上表迁移用户目录。请保留新版自带的 `data/`。

### 快捷键和分析说明

- 点击首页页脚「查看快捷键」，可直接定位到设置页的快捷键列表。点击某行「修改」后按下新组合键。
- 数据分析页和设置页都能展开「怎么调参数」和「数据分析说明」。前者介绍导入卡组、调度及读图，后者解释达标概率、期望回合和多路线计算。点击「收起」即可折叠。
- DIY 制卡使用第三方卡框、图标及字体。许可和随包范围见[版权声明第 6 节](docs/90-参考/版权声明_copyright.md#6-许可范围)。

### 开发者生成发行包

使用 Windows x64、PowerShell 7.2+、Git、Rust MSVC、Windows SDK 及 Inno Setup 6。准备本地 `data/cards.zip` 和完整官方资源。将 ISCC.exe 安装到默认位置，或放置完整编译器到 `target/inno/`。如缺简体中文翻译，从 [Inno Setup 翻译目录](https://jrsoftware.org/files/istrans/) 下载 ChineseSimplified.isl 放入 `target/`。

双击 `脚本_scripts/工作流_workflow/生成发行包.cmd`。后台运行可用 `pwsh -NoProfile -File 脚本_scripts/工作流_workflow/release.ps1 -NoOpen`。安装包和便携包仅本地生成，公开发布须手动上传到 GitHub Releases（首例 v1.0.0，2026-12-18）。私人字体不随包提供，公开分发前须核对第三方素材许可。

## 当前状态

进度细节不进本 README（勾选清单曾与实际进度脱节，2026-12-14 起指针化）。唯一事实入口：

- [docs/current-state.md](docs/current-state.md) — 现状一页：里程碑进度表、下一步、现行挂账
- [docs/04-计划/plan.md](docs/04-计划/plan.md) — 11 个里程碑总览 + 「进行中」任务与优化轮次

## 结构

| 位置 | 用途 |
|---|---|
| `crates/kz-core/` | 领域层：卡牌模型、卡组规则、`%%` 代码编解码（纯函数零 IO） |
| `crates/kz-store/` | 打开官方数据源交给 core 解析 + 用户库 SQLite + 迁移 + 安全副本 |
| `crates/kz-media/` | 缩略图 LRU 纹理管线 |
| `crates/kz-api/` | 可选 HTTP 适配器（`/api/v1` + OpenAPI，**默认不启动**） |
| `crates/kz-app/` | egui GUI（bin: `karzsland`；默认模式 / `serve` 无头模式） |
| `crates/kz-ffi/` + `客户端_clients/` | 移动端预留（UniFFI 桥 + 安卓/苹果壳占位） |
| `data/` | 纯官方只读数据（文本入库；卡图 1763 张仅本地不入库——决策 #52，来源映射见 [data/README.md](data/README.md)） |
| `用户数据_user/` | 程序唯一可写区：用户库/备份/缓存/日志（运行时生成，不入库） |
| `docs/` | 文档体系（总索引与写入路由 [docs/README.md](docs/README.md)；AI 入口 current-state.md） |
| `脚本_scripts/` | 本机工具脚本（工作流 / 取证分类；入口 [脚本_scripts/README.md](脚本_scripts/README.md)） |

## 开发者本机启动（源码工作区）

双击**桌面快捷方式「卡兹大陆」**即可（启动器 `启动卡兹大陆.bat` 在本地根目录，不入库——决策 #51）：

- 启动器每次先关闭正在运行的实例，再做**增量编译**（没改代码秒过；改过代码自动跟上，大改约一两分钟；首次或 `target/` 清理后全量约几分钟），然后启动——**双击永远是最新版**，无需手动重建。
- 快捷方式丢了可重建：`powershell -NoProfile -ExecutionPolicy Bypass -File 脚本_scripts\工作流_workflow\创建桌面快捷方式_create-shortcut.ps1`。

## 构建体积选择

日常启动沿用默认 Release，优先保证交互速度。需要较小的 EXE 时，执行 `cargo build --frozen --profile compact -p kz-app`，产物为 `target/compact/karzsland.exe`。两种构建都需要本地数据和素材，紧凑版的卡牌库滚动帧率较低，详见 [P2 实测](docs/07-验收/M2-首页与外壳收口_home/P2-构建瘦身.md)。

## 上传到 GitHub

提交前按文件暂存，运行 `pwsh -NoProfile -File 脚本_scripts/工作流_workflow/check-sync.ps1 -DryRun`。脚本先用示例验证拦截规则，再检查整个 Git 索引中的禁用路径、个人数据、超过 50 MB 的文件和疑似密钥。发现问题先撤出相关文件并复查。发行包不入 git 仓库（公开发布走 GitHub Releases）；用户数据、私人字体和截图均留在本地。

双击**桌面快捷方式「卡兹大陆-上传」**（上传器 `上传卡兹大陆.bat` 在本地根目录，不入库——决策 #51）：先列出待提交变更，输入提交信息（直接回车用默认「chore: 手动存档 日期」），自动 `git add -A` + commit + **push 到 GitHub**（[Kochler-Efarahius/Karzsland](https://github.com/Kochler-Efarahius/Karzsland)，决策 #107）。工作区干净时也会补推本地未推的提交；推送失败（断网 / SSH 认证）不影响本地提交，修复后再双击即补推。

- agent 同口径：任务收尾自动 commit + push，不再等手动存档（决策 #107）。
- 快捷方式丢了可重建：`powershell -NoProfile -ExecutionPolicy Bypass -File 脚本_scripts\工作流_workflow\创建上传快捷方式_create-push-shortcut.ps1`。

## 运行（开发）

```
cargo run -p kz-app          # GUI（默认，无网络监听）
cargo run -p kz-app -- serve # 无头接口（可选，端口 KARZS_PORT）
```

## 磁盘占用（target/）

`target/` 是编译产物，随增量开发持续增长（2026-12-14 实测 ≈51GB，debug 占大头）：

- 磁盘红线：D 盘剩余 **<30G 必跑 `cargo clean`**（AGENTS.md 纪律）。release 产物清掉后，桌面快捷方式下次启动会全量重编（几分钟），属正常。
- 测试临时库在 `target/tmp/kz-app-test-*`（2026-12-14 起不再写系统 TEMP 目录），`cargo clean` 一并清掉。

## 给 agent / 贡献者

- 开工三件套：`AGENTS.md` → `docs/current-state.md` → `docs/04-计划/plan.md`
- 产物落点：`docs/README.md`「写入路由表」——验收截图等取证材料只存本地不入库（决策 #51）
- 架构实操手册：[docs/03-技术/架构手册_agent-guide.md](docs/03-技术/架构手册_agent-guide.md)
- 硬规矩：一次一项、验证贴输出、决策必须带放弃方案
