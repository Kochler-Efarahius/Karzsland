# crates/ · 工作空间成员

> 一句话用途：Rust workspace 全部 crate 的一览；每个 crate 管什么、依赖方向与版本基线在哪查。

## 结构图（本目录）

```
crates/
├── kz-core    领域规则/编解码：卡牌模型、卡组规则、%% 导入码、筛选/排序/搜索、DIY 只读模型（纯函数零 IO）
├── kz-store   打开官方数据源 + user.db（SQLite）+ 迁移 + 安全副本
│   └── src/diy/    DIY 数据层目录模块：crud 五表读写 / files 图片落盘 / zip 导入导出
├── kz-render  离屏图像合成：卡组图 PNG、DIY 卡面渲染、PNG 编码出口（不依赖 egui 与任何 kz crate）
├── kz-media   egui 卡图缩略图纹理管线（LRU + worker 池 + thumbs.zip 缓存 + 预热）
├── kz-api     可选 HTTP 适配器 /api/v1（默认不启动，决策 #21）
└── kz-app     egui GUI（bin: karzsland；默认模式 / serve 无头模式）
    ├── src/shell/  winit 事件循环 + App 构造 + 帧后处理（5d-1 自 sw/mod.rs 迁入）
    └── src/sw/     软渲染器：帧驱动 + CPU 光栅化 + 内存光栅出口（零 app 符号；待 5d-2 搬为 kz-sw crate）
```

## 简要说明

- crate 依赖方向见 `docs/tech/architecture.md` §2；依赖版本基线见 `docs/decisions/` #20。
- 新增依赖先说明理由——质量目标（决策 #25）：体积小 / 运行快 / 方便改 / 易维护。
