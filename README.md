# Karzsland 卡兹大陆

KARDS 卡牌的本地全中文工作台与数据库：卡牌检索、卡组构筑、`%%` 导入码互通、测评白板、抽牌概率分析、DIY 制卡、设置与数据备份。Rust 全量复刻旧版 9 个页面，egui 原生桌面应用，运行时零外网、默认不监听任何端口。**非官方粉丝项目，与 1939 Games 无关**；版权与许可见文末。

## 下载与安装

从 [GitHub Releases](https://github.com/Kochler-Efarahius/Karzsland/releases/latest) 下载安装版（Setup.exe）或便携版（Portable.zip），并核对 Release 附带的 `SHA256SUMS.txt`（PowerShell `Get-FileHash <文件>`）。两个版本都**零外网**运行。

| 版本 | 使用 | 用户数据位置 |
|---|---|---|
| 安装版 | 运行 Setup；默认优先安装到非系统盘根的 `Karzsland` 目录，不可用时回退当前用户程序目录 | `%LOCALAPPDATA%\Karzsland\`（卸载保留） |
| 便携版 | 解压即用，双击 `Karzsland.exe` | exe 旁的 `userdata` 目录（旧版 `用户数据_user` 存在则沿用） |

升级前退出程序——卡组、备份、DIY 素材都在用户目录里，升级不动它；官方卡图与数据随完整版本更新。

升级与回退：

- 便携版升级：把新 Portable.zip **覆盖解压到原目录**，旧的用户数据目录会继续沿用；旧的中文数据子目录（`data/官方导出_official`、`data/AI索引_ai-index`）已不再被读取，可手动删除。
- 安装版升级：先退出旧版，直接运行新 Setup **覆盖安装**（先清程序自带资源目录再装新版，用户数据不受影响）。
- 回退旧版：必须用旧版发行包整体回退（旧版程序读不了新版 `data/`）。

## 从源码构建

前置：Rust 1.100（MSVC 工具链）。

```
cargo run -p kz-app          # GUI（默认，无网络监听）
cargo run -p kz-app -- serve # 无头接口（可选）
```

`data/` 文本数据入库，**卡图容器 `data/cards.zip` 不入库**（约 54 MB）：缺失时程序正常启动，卡图显示为灰底占位。本机有官方卡图正源时用 `python tools/data/webp_containerize.py` 重建，详见 [data/INDEX.md](data/INDEX.md)。

## 开发与校验

面向 agent 与贡献者的入口是 [AGENTS.md](AGENTS.md)：精确命令、红线约定、高频坑、文档路由表、提交前两道校验。加文档 / 建文件的规则在 [docs/extending.md](docs/extending.md)。

## 文档入口

- [docs/_INDEX.md](docs/_INDEX.md) — 文档总索引与任务分流表
- [docs/process.md](docs/process.md) — 项目心跳：当前任务 / 下一步 / 阻塞
- [docs/roadmap.md](docs/roadmap.md) — 里程碑路线图（定义、完成定义与状态）
- [docs/decisions.md](docs/decisions.md) — 决策记录通览表（一行一条，正文在只读归档）

## 许可

- 仓库代码 [MIT](LICENSE)；数据与文档 CC BY-NC 4.0；随包分发的版权声明与第三方素材许可范围见 [crates/kz-app/assets/legal/copyright.md](crates/kz-app/assets/legal/copyright.md)。
- KARDS 的游戏名称、卡牌名称与描述、卡牌美术、图标及其他资源的最终版权归 1939 Games 所有；本项目为无偿粉丝项目，仅用于非营利的社区学习与交流。
