---
id: 131
date: 2026-12-19
status: accepted
superseded-by:
---

# 131 · 纯合成拆出 kz-render

> 一句话用途：定卡组图合成、DIY 渲染、PNG 编码自 kz-media 拆出为零依赖的 kz-render。

## 决定

- 卡组图合成（deck_image）、DIY 渲染（diy_render）、PNG 编码自 `kz-media` 拆出成 `kz-render`：零 egui、零 kz 依赖，无头合成不拖 GUI 栈。
- `kz-media` 收窄为 egui 纹理池 + worker 池 + thumbs.zip 缓存；kz-render 仅作为 kz-media 的 dev 依赖（测试夹具造 PNG 用），生产依赖图无反向边。
- kz-api 的导出图与图片嗅探改走 kz-render；CardSource 资产源装配仍在 kz-media（最小依赖集，行为不变）。

## 理由

接口层（kz-api）为了纯合成被迫依赖 GUI 纹理池 + zip + worker 池，层次倒置；合成是底层能力，拆出后依赖方向单向向下，探针与后续平台复用不再连带 GUI。

## 放弃的方案

- 留在 kz-media 不拆：接口层依赖 GUI 纹理池的倒置留着，kz-media 无法收窄。
- 让 kz-render 反向依赖 kz-media：违反依赖方向（底层能力反向依赖 GUI 服务）。

## 修订的既有决策

- #45「kz-api 可依赖 kz-media」：导出图与图片嗅探的执行层改走 kz-render（状态不变，kz-api → kz-media 只剩资产源装配）。
- #108：PNG 编码归属改 kz-render（`encode_png_rgba` 随迁）。
- #111：DIY 探针产物落点改 `kz-render/src/diy_render/`。

## 落地情况

575ce45：13 文件 git mv + 3 新建，搬出约 5,053 行；依赖图前 `media → {egui,image,zip,ab_glyph,tiny-skia}`、后 `render → {image,ab_glyph,tiny-skia}`；77 张黄金快照零变化，nextest 702/702。
