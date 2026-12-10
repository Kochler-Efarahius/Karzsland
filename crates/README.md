# crates/ · 工作空间成员

| crate | 管什么 |
|---|---|
| `kz-core` | 领域规则/编解码：卡牌模型、卡组规则、`%%` 导入码、筛选/排序/搜索、DIY 只读模型（纯函数零 IO） |
| `kz-store` | 打开官方数据源 + user.db（SQLite）+ 迁移 + 安全副本 |
| `kz-media` | 卡图缩略图纹理管线（LRU + worker 池 + thumbs.zip 缓存 + 预热） |
| `kz-api` | 可选 HTTP 适配器 `/api/v1`（**默认不启动**，决策 #21） |
| `kz-app` | egui GUI（bin: `karzsland`；默认模式 / `serve` 无头模式） |
| `kz-ffi` | 移动端桥（占位） |

- crate 依赖方向见 `docs/03-技术/架构手册_agent-guide.md` §2；依赖版本基线见 `docs/01-需求/决策记录_decisions.md` #20。
- 新增依赖先说明理由——质量目标（决策 #25）：体积小 / 运行快 / 方便改 / 易维护。
