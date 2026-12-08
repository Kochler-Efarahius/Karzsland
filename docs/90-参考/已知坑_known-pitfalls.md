---
状态：✅ 随发现追加
最后更新：2026-12-09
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
| 9 | 删除是**永久**的（v1 无回收站） | 所有删除路径必须二次确认；测试用临时卡组并按 id 清理 |
| 10 | 旧库 SQLite 表名是 `card_relations` 不是 `relations` | 读旧库存档 `data/官方导出_official/kards.sqlite` 时注意（新程序不依赖它） |
| 11 | SQLite 并发写（GUI + 可选 API 线程）会 `database is locked` | 开 WAL + busy_timeout + 单写者约定（决策 #22/#3 技术设计） |
| 12 | 字体子集是按当前数据字符集提取的，**新卡带来新字符会变豆腐块** | 数据更新后重跑字体子集脚本（data/README 更新流程第 3 步） |
