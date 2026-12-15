---
最后核对：2026-12-16
状态：✅ 完成（800ms 防抖自动保存 + sw 内存光栅导出 PNG；产品 72/73 实测过）
---

# T60 · 自动保存与导出 PNG — 验收

**结论**：自动保存 = 编辑器 T38 同式 800ms 防抖（改动置 dirty + 重排到点时刻，800ms
无新操作 → `board_update` 事务落库；失败 toast 出声保留 dirty 并重排防抖；离页 /
关窗 flush 保留）。导出 = **sw 光栅化器内存缓冲**路线（T53 结论①）：全部内容包围盒
+ 40px 留白 → 独立 egui pass 只画画布内容层（不含工具栏 / 选中框 / 框选框）→
`ctx.tessellate` → sw 扫描线光栅化写内存缓冲 → kz-media 编 PNG；与屏显同一光栅化器
（AA = egui tessellate 羽化三角 + 纹理采样全量），**未复用 T53 探针的扁平光栅化器**。
文件名 = `{标题}-{YYYY-MM-DD}.png`（deck_image 同款清洗）rfd 保存对话框预填；空板 =
toast「白板为空，无法导出」不导（旧版同文案）。产品 72/73 全部 kittest / 纯函数级
实测过；kz-app 162 / workspace 325 全绿，clippy 零警告，fmt 干净；既有快照零 diff、
新增 1 张（随 T59 文档）。

## 导出落点说明（偏离任务卡文件位置，按 T60 口径执行）

任务卡原写「新文件 `crates/kz-media/src/board_export.rs`」。**T53 拍板导出走 sw
光栅化器内存缓冲，而 sw 在 kz-app、kz-media 不能依赖 kz-app（架构手册 §2 依赖方向）**
——把 sw 下沉 kz-media 是大动作，不做。实际落点：

| 层 | 文件 | 职责 |
|---|---|---|
| 编排 | `crates/kz-app/src/pages/board/export.rs`（新） | 导出 bbox + 独立 egui pass（fresh Context 1x ppp + style::install 同字体）→ 调 sw 内存光栅入口 → `kz_media::encode_png_rgba` 编码 |
| 内存光栅入口 | `crates/kz-app/src/sw/export.rs`（新） | `TexMap` 类型 + `rasterize_prims_rgba`：seed 纹理表 + pass TexturesDelta → 复用 `raster::{apply_textures, mesh_bbox, rasterize_mesh}`（pub(super) 同树内可见，光栅化行为零改动） |
| PNG 编码 | `crates/kz-media/src/lib.rs` | `encode_png_rgba`（image crate png 编码器；deck_image::render_png 同款出口）——kz-app 不直依赖 image 的既有纪律 |

sw/ 只加了导出入口文件与 `mod`/`pub use` 可见性调整，`raster.rs` / `frame.rs` 光栅化
行为零改动（frame.rs 只在 present 之后加一段「取走导出请求 → 渲染 → 落盘 → toast」
的后处理）。

**为什么渲染在 sw 帧后处理**：卡图 / 图片纹理的像素只存在于 sw 的 TexTable
（egui 不回读纹理像素，`TextureManager` 只存元数据）——实机导出 = UI pass 内
app.rs 做 rfd 定路径（T47 同款模态体验）→ 置 `pending_export_path` → 主 pass 后
sw 用自己的纹理表渲染（`render_board_png` 的 `tex_seed` 参数）；kittest 测试路径
传空表 / 手工注入纹理（测试样张实证图片纹理走通）。

**独立 fresh Context 的原因**：同一 ctx 二次 pass 会受实机 ppp（1.25）影响——字体
图集按 ctx ppp 栅格化，`tessellate` 换 ppp 会文字错采样；fresh ctx 固定 1x，导出图
= 1:1 逻辑像素。fresh ctx 字体图集 id 恒为 Managed(0)，apply delta 覆盖 seed 同 id
项即本 pass 语义，卡图等 seed 纹理 id 不受影响。

## 旧版口径对照（事实源 = 旧库 `frontend/js/pages/boards.js exportPng`）

| 项 | 旧版事实 | 新版落地 |
|---|---|---|
| **空板** | `toast("白板为空，无法导出", "warn")` 不导 | 同文案同行为（`export_board_png` 首检；测试锁「不进保存对话框请求」） |
| **bbox** | 遍历可见对象 `getBoundingRect(true,true)`（旋转 AABB 绝对坐标）——**链接计入**（linkArrow 渲染件除外） | `export_bbox`：八类几何四角 min/max（旋转精确 AABB）+ 链接曲线控制点（渲染是曲线，控制点入盒防弯出段截断；旧版直线 bbox 的超集） |
| **留白** | `margin = 40`，`width = max(1, right-left+80)` | 同值（`EXPORT_MARGIN=40`、尺寸下限 1）；`ceil` 后 +80 |
| **文件名** | `(state.board.title \|\| "白板") + "-" + ISO日期 + ".png"` | `{标题}-{YYYY-MM-DD}.png`（`deck_image::image_file_name` 同款非法字符清洗；空标题回落「白板」） |
| **保存方式** | 浏览器 `a.download` 直落 | rfd 保存对话框预填同名（T47/T51 先例；取消 = 静默返回） |
| **倍率** | `multiplier: 2`（2x 出图） | **1x 不沿用**——sw 光栅 1:1 逻辑像素，产品 72「四周留 40 像素」字面口径 + 本任务测试口径（尺寸 = bbox+80）；2x 需求挂实机收口批问 |
| **不含项** | 导出前 `discardActiveObject`（选中框不进图） | 导出 pass 只画链接层 + 内容层——选中框 / 框选框 / 工具栏物理不在 pass 内；测试以「带选中态与不带导出字节完全一致」锁定 |

## 自动保存实现要点（编辑器 T38 同式）

- `AUTOSAVE_DELAY = 0.8s`；`BoardPage::touch()` = 置 dirty + `save_due = frame_now + 0.8`
  （frame_now = show 帧首缓存——撤销 / 拖动 / 缩放等改动点不经带时钟入口也有基准）。
  **每次真实改动都后移到点时刻**（持续拖动期间不落库）；落库成功 / flush / 载板清
  save_due。改动点全覆盖：add_object / 删除（含级联）/ 撤销 / 重做 / 拖动 / 旋转 /
  角柄缩放（便签 / 卡牌 / 图片）/ 橡皮 / 文字编辑。
- `take_save_request(now)`（App 每帧取）→ `persist_board`（`board_update` 事务）；
  失败 toast 保留 dirty + `retry_save_later` 重排（不重排则页面开着等不到下次）。
- **到点自唤醒**：事件驱动 sw 循环无输入不醒——dirty 且 save_due 未到时
  `request_repaint_after(剩余)` 到点回调一帧落库（M-15 同通道；到点即落、dirty 清后
  停请求，非循环动效）。无库环境 dirty 不算待落（persist 直返 true，内存态画布 T55 口径）。

## 导出实现要点

- `export_bbox`：全部对象旋转精确 AABB + 链接曲线控制点；空板 / 全悬空链接 = None
  → 调用方 toast 不导。
- 导出 pass：底 = 纸底 style::BG；视图 pan = `40 − bbox.min`、zoom = 1；链接层垫底
  （常态淡色、相位 0 静止虚线）+ 内容层；`PaintOpts` 与屏显同一渲染函数
  （`canvas::paint_links` / `canvas::paint_objects`）——屏显与导出像素同源。
- `rasterize_prims_rgba`：单带全图（一次性离屏任务不分带并行）、stats 关、底色同
  clear_color 语义；输出 RGBA8 → `encode_png_rgba`。
- 失败路径：渲染 Err / PNG 编码 Err / 写盘 Err → toast「导出 PNG 失败 / 写入文件失败」
  （Error 态）；成功 toast「已导出白板 PNG」。

## 验收逐条实测（产品 72 / 73 + 自动保存）

**产品 72**：导出 PNG 包含全部内容并四周留 40 像素，不含工具栏和选中框。

- `product72_export_png_pixels_exclude_selection`（真点击摆对象 → 自动落库 → 纯函数
  渲染断言）：

```
PASS [   1.047s] (5/7) kz-app::board_page product72_export_png_pixels_exclude_selection
```

  断言：尺寸 = (600,420) = bbox(120,80)-(640,420) + 40×2；四边中点留白 = 纸底；
  矩形描边 / 便签内衬像素在图内；**同一内容带选中态（selected=[0]）与不带导出字节
  完全一致**（选中框不进图的字节级锁）；空板点「导出 PNG」→ toast
  「白板为空，无法导出」且不置保存对话框请求。
- 纯函数级补充（`pages::board::export` 4 条）：45° 旋转对象 AABB = (w+h)/√2 精确
  （非外接圆余量）；链接计入 bbox（曲线控制点撑大直线段 bbox）；空板 = None；
  渲染尺寸 / 纸底角 / 描边与 15% 填充像素（TexMap 空表无媒体口径）。

```
PASS [   0.130s] (1/4) kz-app pages::board::export::tests::render_png_size_and_margin
PASS [   0.220s] (2/4) kz-app pages::board::export::tests::export_bbox_exact_rotated_aabb
PASS [   0.330s] (3/4) kz-app pages::board::export::tests::export_bbox_includes_links
PASS [   0.429s] (4/4) kz-app pages::board::export::tests::export_bbox_empty
```

- 导出样张（取证 `shots/t60_export_sample.png`，`t59_t60_shots` 实跑产出）：矩形 +
  便签（真文本）+ 真实图片纹理（红块，手工 TexMap = sw 实机 TexTable 同语义注入）
  ——四周 40px 纸底、选中态同帧不在图中、无工具栏。实机链路（sw TexTable 全量 +
  rfd 落盘）挂实机收口批走一遍。

**产品 73**：给定重启程序，则白板内容和标签顺序与关闭前一致。

```
PASS [   1.057s] (6/7) kz-app::board_page product73_reload_content_and_tab_order
```

- 两块板（新建接尾 sort_order 0/1）+ 板 2 摆矩形与便签 → 800ms 自动落库 →
  **新 `Store::open(db_path)`**（重启等价读侧）读回：`board_list` 顺序 id 一致、
  sort_order (0,1) 一致、`board_get(id2).data == 工作副本`（serde 全等，逐字段）、
  标题一致。

**自动保存**（800ms 防抖事务）：

```
PASS [   1.037s] (4/7) kz-app::board_page autosave_fires_800ms_after_last_change
```

- 改动后推进 <800ms（10 步）→ 库中仍空 / dirty 保留；推进过 800ms（60 步）→ 库中
  对象已落、dirty 清零、**仍在白板页（无切页触发）**；再改动 → 再防抖 → 再落库
  （防抖可重复排程）。request_repaint_after 到点自唤醒由同一用例覆盖（run_steps
  纯步进即到点落库，无输入事件）。

## 门禁输出

```
cargo nextest run -p kz-app          →  162 tests run: 162 passed, 10 skipped
cargo nextest run --workspace        →  325 tests run: 325 passed, 11 skipped
cargo clippy --workspace --all-targets →  0 warnings（grep -c "^warning|^error" = 0）
cargo fmt                            →  干净（--check 无输出）
```

快照变化（逐张，#105④）：**既有快照零 diff**（导出钮转正保持占位同宽，标签行像素
零移位；`board_t59_image_object.png` 新增 1 张，说明见 T59 文档）。取证 PNG：
`shots/t59_image_object.png`（拖入导入后的屏显形态）+ `shots/t60_export_sample.png`
（导出样张）——本地 shots 目录，不入库（决策 #51）。

## 未尽事项 / 挂账

1. **实机收口批验**：rfd 保存对话框 + sw 全量 TexTable 的实机导出（无头环境 rfd
   模态框不可入测、卡图像素只在实机 TexTable）——验收线 = 白板摆卡图导出 → PNG
   含卡图且尺寸/留白与测试口径一致。
2. **旧版 multiplier 2**：旧版导出 2x 像素图；本版 1x（产品 72「40 像素」字面 +
   测试口径）。若需求方要 2x，`rasterize_prims_rgba(ppp=2.0)` + fresh ctx ppp 同步
   调 2 即可（约 5 行），挂实机收口批问。
3. **导出尺寸上限**：内容包围盒极大时 PNG 一次到位（无分块）——实测几十万像素级
   无压力；超大板（>4M 像素）未压测，内存原则 #67 挂账观察。
4. **`export_bbox` 与 `content_bbox` 双轨**：前者 = 旋转精确 AABB（导出口径，含
   链接），后者 = 外接圆余量（适应内容口径）——未合并（合并会改变「适应内容」既有
   行为与快照），不顺手重构。
