---
id: 136
date: 2026-12-20
status: accepted
superseded-by:
---

# 136 · HTTP 侧白板 PNG 导出放开

> 一句话用途：白板导出 `format=png` 从恒 501 翻成正式实现——白板离屏渲染链（设计 tokens + 画布绘制 + 导出编排）下沉 kz-sw，kz-api 与实机调同一份渲染函数。

## 决定

- 实装 `GET /api/v1/boards/{id}/export?format=png`：`200` + `image/png` 字节 + `Content-Disposition`（RFC 5987 `filename*`，第 3 册卡组图同形状）；空白板 = `409 rule_rejected`（「白板为空，无法导出」，旧版同文案）、没接卡图资源 = `503 image_unavailable`（第 3 册同口径）；渲染在 `spawn_blocking` 阻塞池跑。
- 白板离屏渲染链自 kz-app 下沉 kz-sw：`pages/board/canvas.rs`（画布内容层绘制）、`pages/board/export.rs`（导出编排 + `ImagePaths`）与 `src/style.rs`（设计 tokens + egui 样式安装）整体搬入 `kz-sw/src/{board/, style.rs}`——函数体逐字保留，只改 use 路径与可见性；kz-app 两侧留 re-export 垫片（`crate::style::…`、白板页面 `canvas::…` / `export::…` 引用路径零变化），全仓只有一份绘制实现。
- kz-sw 依赖从「零 kz」扩为 `+{kz-core, kz-media, kz-render, image}`；kz-api 新增依赖 kz-sw——白板画布绘制、tokens、CPU 光栅、离屏导出同住软渲染层。kz-api 不直接依赖 egui：无头装配的 egui Context、字体表、像素解码封装在 kz-sw 的导出辅助函数（`headless_media` / `fonts_from_ttf` / `rgba_from_bytes`）。
- `render_board_png` 字体参数化（调用方注入 `FontDefinitions`）：实机传内嵌子集 `dev_fonts()`，HTTP 传卡组图资源目录的 ttf 字节；纹理像素照 kz-app kittest 导出测试同构，按 canvas 取纹键手工注入 `TexMap`（kz-media 后台解码 poll 等就绪，只读接口判定，未就绪对象按灰块口径渲染——与实机纹理未就绪时屏显同语义）。
- 决策 #133 的「HTTP 侧 PNG 导出仍返回 501，是否放开未决」条目自此修订为已决（见 #133 文末修订记录）；接口契约第 5 册「导出」节同步改定（先改契约再实现）。

## 理由

501 的唯一理由是「渲染器在 kz-app 内、kz-api 不能依赖 kz-app」——#133 已把渲染器独立成 kz-sw，该理由消失；端点形态自第 5 册（T61）起保留至今，需求方 2026-12-20 拍板放开。落 kz-sw 而非 kz-media：渲染器本来就是软渲染层，画布绘制与离屏导出归它职责最贴切；若落 kz-media 则纹理池 crate 要依赖 kz-sw 的光栅出口，被拖进 winit / softbuffer 窗口栈，接近 #108 已否决的方向。kz-api 依赖闭包只加一条边；依赖树零新增包（kz-core / kz-media / kz-render / image 全在树内）；GUI 默认构建零增量（kz-api 仍由 serve feature 门控，决策 #21/#58①）。

## 放弃的方案

- kz-api 复制一份白板绘制代码：双实现必然漂移，直接违背「导出与屏显像素同源」（同一份绘制 + 同一光栅化器由单实现保证）。
- 继续 501（端点形态保留）：需求方 2026-12-20 拍板放开，技术前提已就位，无再拖理由。
- 渲染链下沉 kz-media（kz-api 零新增依赖边）：kz-media 要依赖 kz-sw 的光栅出口，纹理池 crate 拖进窗口渲染栈，职责错位；仅「kz-api 少一条依赖边」一项占优，其余各项皆劣。
- tokens 留 kz-app、绘制函数改参数注入（PaintOpts 带色板 / 字族、导出带样式回调）：改动 PaintOpts 结构与绘制函数体，违背「函数体逐字保留」的搬移纪律；style.rs 纯 egui 依赖可无损下沉，垫片让 51 个引用文件零改动。

## 落地情况

契约 = 接口契约第 5 册「导出」节（提交 dbd5712）；实装 = 提交 a5bec2e（canvas.rs / export.rs rename 保真；style.rs 因 kz-app 侧垫片复用原路径，git 记为新文件 + 垫片修改）。门禁：nextest 705 通过 / 0 失败 / 18 跳过（基线 702 + 新增契约用例净 3）、clippy 0、fmt 0；依赖树 `cargo tree -p kz-api -e normal` 无 kz-app、kz-sw 无反向边；`cargo metadata --no-deps --locked` 过，Cargo.lock 仅记录新增依赖边零版本漂移。release exe 12,993,024 B（上一版 12,980,736）。实机冒烟：`karzsland serve`（127.0.0.1:18799，临时用户根）加卡板导出 `200` + PNG 魔数 + `filename*=UTF-8''`（标题-UTC 日期），空白板 409、未知 format 400、板不存在 404；进程按 PID 清理。
