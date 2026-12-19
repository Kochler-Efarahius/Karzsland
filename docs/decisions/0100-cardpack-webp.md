---
id: 100
date: 2026-12-14
status: accepted
superseded-by:
---

# 100 · 卡图容器化 + WebP 迁移

> 一句话用途：定程序主体轻量化 = 卡图容器化 + WebP 内容化 + 资料迁出。

## 决定

**程序主体轻量化 = 卡图容器化 + WebP 内容化 + 资料迁出**（需求方拍板「一口气完成」三批注：①单容器加上；②浮层「半尺寸先行 + 无缝替换」机制在位，质量档可放宽 → 定死 q80；③资料合理移位，不再算进主体冤枉账）：①**卡图 1762 张 JPEG → WebP q80，文件名与 `.jpg` 后缀不变只换内容**（卡 ID 禁改名不破，cards.jsonl imageRel 零改动），打包单容器 `data/cards.zip`（ZIP_STORED + 版本条目 `_kz_cards_v1`，CRC 全过 53.8MB，原 JPEG 目录 120MB 退役）；②kz-media 新增 `CardSource`（容器优先、目录回落、版本条目不符即不信任）+ `decode` 按内容嗅探（JPEG/WebP 同一入口），icons 通道 `IconJob::{File,Card}` 区分 crate 内图标与卡图流；thumbs.zip 加版本条目 `_kz_thumbs_v2`，**源图换代后旧缓存下次预热自动重建**（不再人删 thumbs.zip）；③kz-api `ImageAssets.images_root` → `cards: Arc<CardSource>`（容器约定 = 卡图目录同级），`ImageSlot::Card.image` 字节化；④资料 `卡牌数据库_cards-md`（8.2MB）+ `AI索引_ai-index`（0.9MB）迁项目根 `docs/reference/`（非运行时资料，git mv 保历史），`data/` 收敛为「运行必需 = 官方导出五件套 3.8MB + cards.zip + README」；⑤exe：`panic="abort"` + `lto="fat"`，image features +`webp`（纯 Rust image-webp 解码）。**实测**：卡图 120→53.8MB（-56%），data 138→58MB；门禁 nextest **203/203**（含资料迁出后的契约/快照全量复跑）+ clippy 0 + 快照基线重建（WebP 像素差异传导到自产 JPEG，一次性）。**JXL/AVIF 预留**（文档口径，不写代码）：`CardSource::decode` 已按内容嗅探格式无关，将来切换 = 转换脚本换 cjxl + Cargo 加 jxl-oxide 解码 + 容器版本条目 bump（`_kz_cards_v2`），**零代码重构**。

## 理由

需求方 2026-12-14 三批注（见上）+ 补记八十九「exe 10.98MB + data 138MB ≈ 149MB」的体积账；方案 v2 拍板稿（转码实测三样张 q80 -55%~-63%）

## 放弃的方案

不动卡图只压 exe（方案一：只省 ~1MB，证明此路不通）；GPU 纹理压缩 BCn/ASTC（为显存设计，固定 4bpp 反而 205MB 比原图大 70%，软渲染也不适配）；视频编码（图片间无帧间冗余，AV1 I 帧 = AVIF 绕回图片格式）；JXL 现上（源图再省 ~10MB 但 jxl-oxide 依赖 +1-2MB 吃掉收益、cjxl 编码 1-2 小时、资源管理器无预览——留作将来门）；分辨率降 344×484（放大浮层 / 2x DPI 可见发糊，与「卡组图逐格对齐旧版」调性相悖）；JPG 域内重压（仅 -30% 且双损）；cards.jsonl 压缩（唯一事实源保持官方原样可 diff）

## 修订记录（2026-12-20）

- 被 #122 修订：④所指的 `data/` 子目录现名 `data/official/`、`data/ai-index/`（发行契约英文化）；正文中的旧目录名为历史表述。其余条款不变。

