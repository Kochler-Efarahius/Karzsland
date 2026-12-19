---
id: 108
date: 2026-12-16
status: accepted
superseded-by:
---

# 108 · M7 执行批八项拍板

> 一句话用途：定 M7 执行批八项：白板导出落 kz-app、软删清理时机等。

## 决定

**M7 执行批八项拍板汇总（主智能体逐批拍板 + 收口对照结论，2026-12-16）**：①**白板导出 PNG 实现落 kz-app**（`sw/export.rs` 内存光栅出口 + `pages/board/export.rs` 编排，任务卡原写 `kz-media/src/board_export.rs`）——依赖方向 kz-app→kz-media 单向、sw 光栅化器在 kz-app；PNG 编码复用 kz-media `encode_png_rgba`。②**HTTP 白板导出 `format=png` 恒 501 `not_implemented`**（端点形态保留；`json` 缺省 200）——无头环境无 egui ctx/字体图集，mesh 构建封死；将来解耦后翻 200 形状不变。③**白板删除的图片清理时机 = 软删不清、彻底删除才清**（T59 初版按 §9.2 字面在软删清文件，与产品 95 回收站可恢复冲突，T61 修正）：软删 = deleted_at + trash 快照（文件与 board_assets 行不动）；purge = 行删 + `images/<boardId>/` 整删（事务后）。④**工具面板九钮 → 十钮**（第 10 钮「便签」落样机 09 网格空位，九钮原位不动）——产品 67 便签工具需要画布触发入口，W 键之外补鼠标入口。⑤**两处取样机偏离**：B6 链接曲线 / 关态虚线（旧版直线 + 实线与其自家样机 09 冲突，按样机视觉对齐口径）；「链接视图」开态其它内容变淡 alpha = 0.35（旧版无此效果、无参照值）。⑥**框选口径挂账**：本版 = 中心在框内（更严）；旧版 Fabric.js `selectionFullyContained` 默认 false = 相交即选中（与任务卡「含相交」一致）——需求方二选一，改 `interact.rs` 松手结算一处即可。⑦**便签默认内衬 #F3D9A4**（旧版 openNoteModal 默认值）vs 样机 B5 白底——二选一挂账。⑧**图片存储 = `images/<boardId>/` 板内 sha256 去重**（§9.2 字面），放弃跨板共享（board_assets 带 board_id 列即板级语义）；gif 不收（构建无解码器，#25）。

## 理由

M7 十批次收口对照（M7-收口验收.md（`plan/tasks/active/m07-board/m07-closeout.md`）「三」偏离拍板记录）；收口批已核对旧版框选实现（挂账 b 有结论）。

## 放弃的方案

①sw 下沉 kz-media（大动作）+ kz-media 依赖 epaint（体积过 #25 关）；②自建无头渲染第二套渲染器；③维持软删清文件（恢复后图片全丢）；④W 键-only；⑥维持中心口径不报需求方；⑧跨板共享去重

## 修订记录（2026-12-20）

- 被 #131 / #133 修订：①的 PNG 编码归属改 kz-render；sw 光栅化器独立成 kz-sw（「sw 光栅化器在 kz-app」的表述随之变化）。②HTTP 导出 501 口径维持（是否放开未决，见 #133）。其余条款不变。

