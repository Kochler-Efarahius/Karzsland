# Karzsland 卡兹大陆 — KARDS 辅助工具（Rust 版）

> [!IMPORTANT]
> **非官方粉丝项目 · 版权声明**
>
> Karzsland 是基于 1939 Games 的「社区内容政策」创建的粉丝项目。KARDS 的游戏名称、卡牌名称与描述、卡牌美术、图标及其他资源的最终版权归 1939 Games 所有。本项目为无偿粉丝项目，仅用于非营利的社区学习与交流。完整条款见 [版权声明_copyright](版权声明_copyright.md)。
> 许可证：代码 [MIT](LICENSE)、数据与文档 [CC BY-NC 4.0](LICENSE-CC-BY-NC-4.0.txt)；第三方游戏素材不在授权范围内。

KARDS 卡牌的本地全中文工作台与数据库：卡牌检索、卡组构筑、`%%` 导入码互通。Rust 全量重写（旧 Python 版见 `D:\桌面\卡兹陆\卡牌数据库`，只读参照）——**egui 原生桌面应用**，设计语言遵循 Saint Laurent 黑白灰体系，运行时零外网、默认不监听任何端口。

## 当前状态

**框架就绪（S0–S2 完成），业务代码未开始**——需求/技术设计定稿、crate 骨架、官方数据已迁入并校验。路线图与任务清单见 [docs/04-计划/plan.md](docs/04-计划/plan.md)。

- [x] 方案定稿（egui 全 Rust / YSL 设计语言 / v1 范围=卡牌库+卡组构筑）
- [x] 官方数据迁移：1745 卡 / 403 关系 / 1762 卡图（个人数据零混入）
- [x] agent 文档体系（AGENTS.md ≤60 行 + current-state + 计划/进度/参考）
- [ ] S3 垂直切片：数据加载 → 卡牌网格（第一件实事）
- [ ] S4 卡组域 → S5 打包发布 + GitHub 首推

## 结构

| 位置 | 用途 |
|---|---|
| `crates/kz-core/` | 领域层：卡牌模型、卡组规则、`%%` 代码编解码（纯函数零 IO） |
| `crates/kz-store/` | 打开官方数据源交给 core 解析 + 用户库 SQLite + 迁移 + 安全副本 |
| `crates/kz-media/` | 缩略图 LRU 纹理管线 |
| `crates/kz-api/` | 可选 HTTP 适配器（`/api/v1` + OpenAPI，**默认不启动**） |
| `crates/kz-app/` | egui GUI（bin: `karzsland`；默认模式 / `serve` 无头模式） |
| `crates/kz-ffi/` + `客户端_clients/` | 移动端预留（UniFFI 桥 + 安卓/苹果壳占位） |
| `data/` | 纯官方只读数据（来源映射见 [data/README.md](data/README.md)） |
| `用户数据_user/` | 程序唯一可写区：用户库/备份/缓存/日志（运行时生成，不入库） |
| `docs/` | 文档体系（入口 [docs/current-state.md](docs/current-state.md)） |

## 运行

```
cargo run -p kz-app          # GUI（默认，无网络监听）
cargo run -p kz-app -- serve # 无头接口（可选，端口 KARZS_PORT）
```

## 给 agent / 贡献者

- 开工三件套：`AGENTS.md` → `docs/current-state.md` → `docs/04-计划/plan.md`
- 架构实操手册：[docs/03-技术/架构手册_agent-guide.md](docs/03-技术/架构手册_agent-guide.md)
- 硬规矩：一次一项、验证贴输出、决策必须带放弃方案
