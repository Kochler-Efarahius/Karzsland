---
id: 106
date: 2026-12-16
status: accepted
superseded-by:
---

# 106 · 分析图自绘零新增依赖

> 一句话用途：定 M8 十二张分析图全部自绘，egui_plot 否决。

## 决定

**T66 图表选型 = 自绘（egui painter 直画），egui_plot 否决**——M8 十二张分析图全部自绘，零新增依赖。探针双路实测（仓库外独立 crate，egui_kittest 无头渲染，几何/配色实值取交互源 `base.js` MZ.line/MZ.bars + `A.css`）：自绘侧折线图与柱状图与样机 10 并排逐项一致；逐项对比、三处实测坑与 T69 直接可用的实现要点见 T66-图表可行性验证（`plan/tasks/active/m08-analysis/t66-chart-feasibility.md`）。

## 理由

任务卡 T66（提前穿插，前置无）验收 = 两张对比截图 + 结论；egui_plot 三处实测不合：①egui_plot 0.38.0 实际对着 egui 0.37 发版（正确搭配 = egui_plot 0.39 ↔ egui 0.38，混搭即编译失败）②自定义 `y_grid_spacer` 网格实测不渲染（其网格按 log-10 层级 + 密度淡出，非层级值融不进）③柱位不受 `default_x_bounds` + `auto_bounds(false)` 完全控制（三柱实测不等分）。

## 放弃的方案

egui_plot 路线：网格/左值/底线/类别标签仍须全部外摆（等同自绘代码量），plot 只剩坐标变换薄层，不值一个依赖；依赖关（#25/#67）同样不过。自绘的实机 sw 帧率未单测，挂账 T69 收口批按 T53 口径补测

