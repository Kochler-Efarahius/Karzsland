---
id: 116
date: 2026-12-17
status: accepted
superseded-by:
---

# 116 · M10 执行批十项拍板

> 一句话用途：定 M10 执行批十项：键层九键、导出分流、备份恢复等。

## 决定

**M10 执行批拍板汇总（主会话技术拍板，六环全自动串行）**：①**键层九键落定**（T82）：topbar_stats→数组["cards","diy"]、export_default→三档枚举 code | image | both（默认 code）、新增 topbar_collapsed/precise_input/reduce_motion/cards_list_form/diy_main_cap=28/diy_ally_cap=12/diy_ally_gold=false；读侧 `*_or` 容错（旧行形状不符回落默认）零迁移；DIY_CAP/QUICKBAR 留置不动。②**导出分流**（产品 91）：image/both 跳勾选浮层直出含图包、code（默认）保持现行浮层——M6 已验收交互不破坏；both 在整库档与 image 等价（zip 恒含码）。③**DIY 上限 = 存档制零迁移**（T82b）：旧库 decks.py:316-320 实锤 caps 随卡组落库，新 decks 表 M3 已有三列——不加列不走迁移；语义照旧版口径（主国侧含总部 ≤28 + 盟国 ≤12 = 总 40 含总部，官方 39/12/禁金不变）；`diy_ally_gold` 旧版是死键、本版接线生效（创建 DIY 卡组时存档）；validate_deck 新增 MainSideCap 违规型置灰。④**减少动效闸点口径**（T82c/T84，产品 106）：位移/放大类 11+3 处 t/p 直取终值、纯透明度 11 处不动、M-15 循环脉冲不闸（是否管辖留实机）；M-07 关闭态直接消失无缩回。⑤**备份恢复口径**（T83，#114⑤ 底部整宽）：命名 daily-/manual-、时间戳 UTC（无 tz 依赖，日界差 8h 记录在案留实机）、zip Stored 零增量、恢复安全副本「尽力而为」（坏库救援路径，偏离旧库中止语义）、恢复后回落首页、每日备份挂 build 后台线程不挡首帧、serve 路径不挂。⑥**快捷键**（T92）：保留键=裸键 Tab/Enter/方向键/空格（Ctrl+Tab 组合不拦）、Esc 录制中按普通键、多键位动作录制确认后收敛单键位、冲突提示行内联 INK 色（非红）、搜索框 hint 统一 `Ctrl+S` 格式（68 张快照随之重建——顶栏 hint 全页面素差逐张核验）。⑦**顶栏统计落位**（T84）：展开行右区搜索框左侧（旧版 scheme D tstats+tsearch + 草图副题双证）；kz-store `board_count()` 最小只读新增（COUNT 逐帧安全）；窗口尺寸存逻辑像素、最大化不写、宽度不钳（#55④ 只钳高不扩大）。⑧**第 8 册接口**（T85）：backups 3 端点 + data-info；SharedStore 改 `Arc<Mutex<Option<Store>>>`（恢复换库 Windows 句柄纪律，坑 #111）；POST /backups 体判空按字节（415 精确分流）；decks 创建 caps 三参对齐旧版（diy 生效官方忽略）；**八册交叉核对 46 组路由/契约 100%/59 例测试零缺漏**。⑨**收口批三缺陷修复**（kz-store backup.rs，坑 #110）：backup_valid 缺失路径短路（0 字节 stray）/prune 损坏件不占名额/`exclude` 豁免刚建名，三回归测试在案。⑩字体子集重生成（1939 字符集，坑 #103 正解）+ 设置页三处文案改回原文（设备→电脑、同人→粉丝）+ dev-shot 编译修复（cfg 门 import）。

## 理由

六环子智能体报告拍板汇总（T82 8 条/T82b 6/T82c 7/T92 6/T83 6/T84 5/T85 4）+ 主会话收口批复核；全自动授权（#115③）

## 放弃的方案

导出默认走下拉（分段控件同类同高 #29④）/备份列表浮层（任务卡原文，样机 12+旧版均页面内嵌 #114⑤）/恢复安全副本失败即中止（堵死坏库救援）/每日备份本地时区（无 tz 依赖，UTC 记录留实机）/M-15 循环动效受减少动效管辖（非位移/放大类，留实机）

