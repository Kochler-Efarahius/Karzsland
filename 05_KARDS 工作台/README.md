# 卡兹大陆（05_KARDS 工作台）

Windows 本地卡牌工作台：官方卡库只读（1646 卡 / 382 关系），用户数据写 `data/user.db`，运行时零外网请求。

## 启动

    双击桌面「卡兹大陆」快捷方式（已创建，D:\桌面\卡兹大陆.lnk，图标为程序自绘 app.ico）
    或双击 启动工作台.bat（本目录）
    或 powershell -ExecutionPolicy Bypass -File "D:\桌面\卡兹陆\卡牌数据库\05_KARDS 工作台\run.ps1"

脚本会用自带 Python 起本地服务（默认 127.0.0.1:8787，被占用自动 +1，已有实例则直接复用），探活后用 Edge 应用窗打开；Edge 缺失时回退默认浏览器。日志：`data/server.log`。

## 当前进度（P9 完成，v0.6.0：方案 A 现状加固收版，验收见 `design/P9验收报告.md`；P8 设置、P7 DIY 复刻、P6 分析全部保留）

### P4 卡组库 / 新建卡组 / 编辑器

- **卡组库**：官方 / DIY 双态；列表/卡图视图切换与选中不会重复渲染；删除确认框确认/取消均正常；卡图 5 列 / 列表双视图；左侧内联筛选（主国 5 选 1 → 盟国 5×2，主国格置灰）；首位恒为「新建卡组」；命中数 + 重置。
- **7 按钮数据面板**（选中卡组后左面板切换，顺序固定）：删除 / 克隆 / 导入 / 导出 / 高亮 / 编辑 / 数据。
  - 删除：默认二次确认（设置可关），软删进回收站；克隆自动加序号；导入支持官方卡组代码与文本卡表；导出支持代码 / 4×10 PNG / 两者（默认按设置）；高亮置顶 + 星标 + 强调色边框；数据跳分析页。
- **新建卡组**：整页模糊 + 900px 弹窗 + 5×2 国家网格；先选主国→盟国解锁；主国不可作盟国；默认名称「主国短名 + 卡组 + 序号」；HQ 自动取主国默认值；创建后直接进编辑器。
- **编辑器**：三栏（左 286px 名称/组内筛选，中候选卡，右 352px 卡牌大览）。
  - 卡组名称失焦/回车保存；候选卡「+」加入或拖入大览；从大览向外拖移除；同名上限、盟国无金卡、39 主卡 + HQ = 40 校验即时反馈。
  - 卡牌大览：纯卡图裁切缩略（`/art/{id}.jpg`，缓存 `data/cache/art/`）、费用/名称/星标/数量/拖柄；默认费用升序，可切费用降序/类型/稀有度。
  - 810ms 防抖自动保存；撤销/重做（Ctrl+Z / Ctrl+Y 与按钮）；底部锚定合规统计（主国/盟国/总计）+ 校验徽标 + √ 保存并退出；DIY 模式显示自定义上限。
- P8 设置：六卡片（主题/顶栏快捷栏/导出删除/DIY 上限/数据备份/关于）；即时保存；备份列表/立即备份/恢复；统一回收站；导出默认与删除确认。
- P7 DIY 编辑器（2026-11-30 复刻）：三栏 1000×1404 Canvas 2D；单页四模式「单位/指令、总部、闪卡、模板预设」；原版 CardMake 素材与 13 个字族；新版式字段（卡名/正文/色条/角标/署名/偏移/缩放）；`diy_templates` 预设库（随备份/zip）；16 位发号、DIY 库、PNG 与 zip v3 导出。
- P6 卡组数据分析：三栏（卡组/参数/图表）、F1–F36 引擎、参数 1–8 节、12 张 SVG 图表、图表放大与 t* 竖线、点卡即算、清空导入、analysis_states 恢复。
- 白板着色修复：着色按钮与 11 色板合并为一个外框，仅点「着色」展开；新画笔/直线/图形与选中已有对象均可改色；便签仅框体随色。
- P5 增强：11 色着色（画笔/直线/图形，便签框体随色）；基本图形矩形/三角形/圆形；左侧撤销/前进；便签弹窗右侧实时预览（竖条分割）。
- 卡牌库 / 卡组库 / 编辑器：新增「反选」（排除所选筛选项）与「卡池」筛选（现役=活跃、预备；卡组库按组内卡牌池过滤）。卡牌详情按钮锚定底部，关系卡列表可独立滚动。
- 数据修正：B-29 超级堡垒费用 15→12（与官方卡面 12K 一致），DB 与 cards.jsonl 已修正。
- 首页 hero 背景：每次进入随机 60 张不重复卡牌，10×6 砖块式密集卡墙（奇偶行半格错位），整体顺时针旋转 22.5°；容器 220% 居中覆盖 hero（1440/1081/900/760 实测无空白角）；接口 `GET /api/cards/random?count=60`，失败回退静态 `hero.webp`。
- 卡组 API：`GET/POST /api/decks`、`GET/PUT/DELETE /api/decks/{id}`、`PATCH /api/decks/{id}/cards`、`POST /api/decks/{id}/clone`、`POST /api/decks/import`、`GET /api/decks/{id}/export?format=code|text|image`、回收站查询/恢复；`GET /api/hqs?nation=`；`GET /art/{cardId}.jpg`。
- 卡组库 zip（2026-11-30，`backend/packs.py`）：`GET /api/export/decks`（可选 `?images=1` 附 4×10 PNG）、`POST /api/import/decks`（body `{data: base64zip}`）；只收官方卡组，同名导入自动变 `名称 (2)`，DIY 卡组跳过并写入 `manifest.skipped`。
- DIY 页面样式修复（2026-11-30）：`css/pages.css` 的 P7 段此前整段丢失（只剩注释），DIY 页三栏塌成一列、画布按 1000×1404 撑满。已按 `design/app-shots/53-diy.png` 与 `diy.js` 的 DOM 重建：300 / 1fr / 268 三栏、画布等比自适应、右侧导入码与 DIY 库。
- 卡组图片导出：Pillow 生成 4 行 × 10 列 PNG（39 卡 + HQ；空格线框 + 国家原版图标；费用从高到低），文件名含卡组名与日期。

### 卡面中文化（v0.2.6 修正为官方源）

- 官方收藏页 `https://www.kards.com/zh/decks/collection` 实际加载 **`v53/zh-Hans`** 中文卡图；此前 v0.2.5 使用 v54/zh-Hans（155 张为英文正文）并临时改用社区维基/本地重绘，现全部改为官方 v53 图。
- 155 张逐一 OCR 校验为中文；与库内 v54 文本比对，差异逐张列入 `design/官方卡面核对.csv`。
- 归档：原 v54 英文图 `06_归档/英文卡面替换-2026-11-28/`；上一版社区/重绘 `06_归档/卡面中文化-社区版-2026-11-28/`；清单 `design/英文卡面替换清单.csv`（source=official-v53）；报告 `design/卡面中文化报告.md`。
- 卡图 URL 版本 `?v=20261128-zh3`，避免浏览器缓存旧图；缩略图已按 208×292 重建。

### P5 卡牌测评白板（v0.2.8）

- 浏览器式标签栏：新建 / 切换 / 重命名 / 删除 / 缩放 / 导出 PNG；空白自动建板。
- 工具面板：导入卡牌、导入图片（文件选择或拖入）、删除选中 → 文字 / 画笔 / 橡皮擦 / 直线 / 基本图形 / 链接 → 便签（长扁）/ 白板导出（长扁）。
- Fabric.js 无限画布：20%–400% 缩放、空格/中键平移、多选/对齐、撤销重做（Ctrl+Z/Y）、810ms 自动保存。
- 便签：弹窗选择线框颜色/宽高/内容，整组移动缩放；链接：点击两个便签建链，支持双向，链接视图低透明置底 ↔ 加粗虚线动画。
- 橡皮擦只擦画笔/文字/直线/图形，便签与图片不擦除；半径 5–81px。
- 外部图片：base64 上传到 `data/user-images/<boardId>/<sha256>.<ext>`，按内容去重；刷新后仍可恢复。
- 白板导出：全部内容包围盒 + 40px PNG（重置缩放下导出），不含工具栏/选中框。

### 已完成（P1–P3）

- 卡牌库：官方 / 混合 / DIY 三态；卡图与紧凑列表双视图；费用 / 套装 / 国家 / 稀有度 / 类型＋类别 / 关系六组筛选可叠加并带动态计数；详情抽屉含文本、关键词、关系卡跳转与导入码复制；顶栏搜索 / Ctrl+K 直达；勾选卡牌可送入测评白板（同板自动去重）。
- 首页：KARDS 宣传落地页（本地 WebP 素材 + 扇形卡 + 数据条 + 三个入口卡），零外链。
- 顶栏：可收起；统计勾选写入 `settings.topbarStats`；快捷栏可调宽/隐藏并记忆。
- 外壳：hash 路由（9 个页面）、12 套主题、`num-field` 数值控件、状态/错误提示、每日备份、桌面快捷方式。

## 目录

    backend/      Python 标准库 HTTP 服务（server/store/cards/decks/packs/boards/hqs/deck_image/settings …）
    frontend/     无构建前端（index.html、css/、js/、vendor/、assets/）
    data/         user.db、backups/、cache/art/、user-images/、exports/、server.log
    design/       布局核对稿、主题总览、验收与截图脚本、卡面中文化报告与清单
    frontend/assets/  首页 WebP 素材、应用图标 app.ico、国家原版图标 nations/
    tests/        unittest（81 项；临时目录隔离，不写真实 user.db）
    run.ps1       启动脚本；启动工作台.bat 为其快捷方式

## 验证

    # 单元与接口测试（81 项：store / API / 卡组 / 卡组 zip / 卡图 / 随机卡 / 白板 / 卡池反选 / P6 引擎 / P7 DIY）
    & "C:\Users\Ktu67\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe" -m unittest discover -s tests

    # 9 个页面截图（写入 design/app-shots/）
    node design/shot-app.mjs http://127.0.0.1:8787 design/app-shots

    # 外壳验收（12 主题 / 顶栏统计 / num-field / 路由 / 快捷栏；15 项）
    node design/probe-acceptance.mjs

    # 卡牌库验收（筛选叠加 / 双视图 / 详情 / 搜索 / 测评去重 / 首屏性能；17 项）
    node design/probe-cards.mjs

    # 卡组库 / 新建 / 编辑器 UI 探针（截图 + 交互）
    node design/probe-decks.mjs
    # 列表重复与删除回归（3 项）
    node design/probe-decks-fix.mjs
    # 卡牌库/卡组/编辑器筛选增强（反选、卡池、详情锚定）
    node design/probe-filters-cards.mjs
    node design/probe-filters-decks.mjs

    # P5 着色/图形/撤销/便签预览（7 项）
    node design/probe-board-color.mjs
    node design/probe-board-color2.mjs

    # P6 分析页（空态/导入/参数/图表/放大/清空/恢复）
    node design/probe-analysis.mjs
    node design/probe-analysis-full.mjs

    # P7 DIY（四模板/导入码/保存/PNG/插画/zip）
    node design/probe-diy.mjs

    # P8 设置（六卡片/主题/快捷栏/备份/回收站）
    node design/probe-settings.mjs

    # 首页砖墙（60 张不重复、刷新换一批、零控制台错误）
    node design/probe-home-random.mjs

    # P5 白板（便签/链接/橡皮/导入/导出/刷新持久化；图片导入持久化；标签页）
    node design/probe-boards2.mjs
    node design/probe-board-image.mjs
    node design/probe-board-tabs.mjs
    node design/probe-decks-import.mjs
    node design/probe-editor.mjs

    # 顶栏数据 / 快捷栏宽度 / 隐藏状态刷新后保留（3 项）
    node design/probe-persist.mjs

    # 网络与深色主题审计（零外网请求、零控制台错误）
    node design/probe-audit.mjs
    # P4 页面流程审计（卡组库/新建/编辑器，零外网、零 5xx/404、零控制台错误）
    node design/probe-audit-p4.mjs

## 数据与安全

- 官方库：`../04_导出/kards.sqlite`、`../02_卡牌图片库` 只读，程序不改动（卡面替换仅构建期执行，见 `design/apply-official-faces.py`）。
- 用户库：`data/user.db`，每日首次启动自动备份到 `data/backups/`（保留 7 份）。
- 每日与手动备份都生成 `*.images.zip`（旧的无图备份 UI 标“仅数据库”）；恢复时把 `data/user-images` 加性写回，恢复前先自动做一份含图片的安全副本；坏包在换库前拒绝。换机完整路径仍可用 `DIY zip`（v3 含 `images/` 与 `template-images/`）。
- 白板外部图片：`data/user-images/<boardId>/<sha256>.<ext>`，按 sha256 去重；仅本机静态访问。
- 服务只绑定 127.0.0.1；静态资源有白名单与路径穿越拦截；请求体上限 8MB。
- 官方卡图、KARDS 名称/卡框/国徽归 1939 Games；本程序仅本地个人使用，不随程序分发官方美术。