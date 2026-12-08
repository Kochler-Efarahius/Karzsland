---
状态：✅ 唯一事实入口（每轮收尾必更新）
最后更新：2026-12-09 05:xx（S2 收尾）
---

# 现状一页 · current-state

## 一句话现状

**框架全部就绪，业务代码一行未写**：方案（S0–S2）完成、crate 骨架与文档体系落地、官方数据已迁移并校验，下一步进入 S3 垂直切片（第一件实事 = kz-core 数据加载 + 基线测试）。

## 关键数字与事实

- 数据：1745 卡 / 403 关系 / 可构筑 1656 / 15 HQ / 1762 图（`data/` 只读，来源与排除清单见 data/README.md）
- 代码：6 个 crate 全部是桩（kz-core / kz-store / kz-media / kz-api / kz-app / kz-ffi），`cargo check` 绿，`cargo run -p kz-app` 可运行打印版本
- git：main 分支，首次提交 = 本次「框架落地」（此前无提交）
- 工具链：rustc 1.100.1 msvc、clippy/rustfmt/rust-analyzer、bacon、cargo-nextest 全就绪

## 当前阶段与下一步

- 阶段：**S3 待启动**（路线 S3 垂直切片 → S4 卡组域 → S5 发布）
- 下一个任务：`docs/04-计划/plan.md` 的 **T05 kz-core 数据加载 + 基线测试**（完成标志 = cargo nextest 全绿且基线断言 1745/403/1656 通过）

## 现行约定（要点，全文见对应文档）

- **质量目标（决策 #25）：体积小 / 运行快 / 方便改 / 易维护**——一切技术决策的准绳，机制表在 tech-design §0
- 设计语言 = YSL 黑白灰（`90-参考/设计语言_design-language.md`），egui 默认样式必须整体覆写
- HTTP 是可选适配器默认关闭（决策 #21）——UI 进程内直调，agent 首选进程内接入
- 数据安全基线（决策 #22）：启动自动滚动安全副本 ×3 + WAL 事务 + 损坏自动恢复 + 删除留痕
- 命名：文件与人类层目录 = 中文名_英文名（决策 #16/#26）；机器层目录保持英文（crates/、data/ 根）
- 版本基线：egui 0.38 / axum 0.8 / utoipa 6 / rusqlite 0.43 / image 0.25（决策 #20）

## 遗留待办

- GitHub 推送目标重定（Karzsland 仓为空，直接用或另建，S5 前定，决策 #11）
- tech-design 状态待需求方转 ✅
