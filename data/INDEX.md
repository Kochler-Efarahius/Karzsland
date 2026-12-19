# data/ · 官方只读数据（运行必需收敛形态，决策 #100）

> 一句话用途：程序运行必需的官方数据全在本目录——导出五件套 + 卡图容器 + 运行时 AI 索引两件；只读，更新走文末流程。

## 结构图（本目录）

```
data/
├── official/            cards.jsonl、cards.csv、relations.jsonl、kards.sqlite（存档备查）、metadata.json
├── cards.zip            卡图容器：WebP q80 内容、条目 = imageRel（仅本地不入库 #52）
├── ai-index/            运行时两件：hqs.json（启动装配）+ counts.json（数据条版本号）
├── diy-assets/          DIY 制卡素材（fonts-private/ 不入库，clone 后按其 README §3 本地补齐）
└── INDEX.md             本文件
```

## 简要说明

本目录只留**运行必需**：官方导出五件套（jsonl 是唯一事实源 #7）+ 卡图容器 `cards.zip`
（WebP 内容、条目 = imageRel，仅本地不入库 #52）+ 本 README。**程序与人都不要修改这些文件**；
卡牌 md 数据库与 AI 索引纯资料件已迁项目根 `docs/reference/`（决策 #100）；AI索引仅运行时两件留在本目录（`hqs.json` / `counts.json`——kz-app 启动装配与 serve 数据加载在读）。
官方出新卡/平衡调整时，在旧库（根见本机路径表 `paths.legacy_db_dir`）跑 Python 流水线更新，
再按文末「更新流程」同步过来。

> 目录命名：`data/` 根与子目录均为程序消费路径，保持英文（决策 #26 的「中文名_英文名」双语命名已废止）。**2026-12-19 批 4：两个子目录由中文名改为英文名**（`官方导出_official/` → `official/`、`AI索引_ai-index/` → `ai-index/`）；旧版程序读不了新 `data/`，回退旧版必须用旧版发行包整体回退，不得只把目录名改回去。

## 来源映射（2026-12-09 迁移自旧库，已校验）

| 子目录/文件 | 来源 | 内容 | 校验数 |
|---|---|---|---|
| `official/`（2026-12-19 前名 `官方导出_official/`） | 旧库 `04_导出/` | cards.jsonl、cards.csv、relations.jsonl、kards.sqlite（存档备查）、metadata.json | jsonl 1745 行 / relations 403 行 |
| `cards.zip` | 旧库 `02_卡牌图片库/`（经 `tools/data/webp_containerize.py` 转换打包） | 卡图容器：WebP q80 内容、**文件名保留 `.jpg`（卡 ID 禁改名）**、条目 = imageRel 相对路径、版本条目 `_kz_cards_v1`（kz-media `CardSource` 校验，不符回落目录） | 1762 张 + 版本条目，CRC 全过 |
| （迁出）`卡牌数据库_cards-md/` | 旧库 `01_卡牌数据库/` | → 项目根 `docs/reference/cards-md/`（决策 #100） | 1829 个 md |
| `ai-index/`（运行时两件；2026-12-19 前名 `AI索引_ai-index/`） | 旧库 `00_AI速读/` | **hqs.json（HQ 占位，启动装配）+ counts.json（数据条版本号）**；其余纯资料件 → `docs/reference/ai-index/`（决策 #100） | — |
| （迁出）AI索引资料件 | 同上 | cards.index/text、relations、schema、keywords、tags、paths、deck-rules、diy_hqs → `docs/reference/ai-index/` | — |

## 迁移时排除的（个人数据 / 旧库会话入口，不进本仓）

- `04_导出/thumbs/`（可再生缩略图）、`cards_diy.jsonl`（个人 DIY 导出）
- `00_AI速读/cards.diy*.jsonl`（个人 DIY 索引）、`AI_START_HERE.md`、`DO_NOT_EDIT.md`（旧库会话入口，本项目入口见 `docs/current-state.md`）
- `01_卡牌数据库/DIY/`（个人 DIY 内容）、`卡组/*.txt` 仅保留公开样例「宇 宙 苏.txt」

## `diy-assets/` · DIY 制卡素材（M9/T72，2026-12-16 迁入）

DIY 页专用素材子目录（程序消费路径保持英文，T75 渲染层消费），**例外于「双语命名」约定**——前端
`diy.js` 以 `ASSET = "/diy-assets/CardMake/"` 硬编码引用，不得改名。来源 = 原版 diy-kard APK 解包
（`Kards-DIY/_extract/`），CardMake 图片 165 张 + OFL 字体 3（思源黑体 Bold/Normal、Roboto-Black）
+ 占位图 placeholder.jpg，入库合计 170 文件 / 50,741,414 B。逐目录许可、未迁清单、哈希校验
（179/179 一致）与字体回退链详见 **`diy-assets/README.md`**。注意：
`diy-assets/fonts-private/`（商业字体 16 件）**不入库**（决策 #46：公开仓用 OFL 替代），
已由根 `.gitignore` 排除，clone 后需按其 README §3 本地补齐。

## 更新流程（官方出新卡时）

1. 旧库跑流水线（parse→ingest→…→export）
2. 拷贝更新物：`official/` 五个文件、对应新增卡图到旧库正源 `02_卡牌图片库/`；md 数据库与 AI 索引资料件更新 `docs/reference/` 对应目录；`hqs.json` / `counts.json` 拷 `data/ai-index/`（运行时两件，决策 #100）
3. **重跑卡图容器脚本** `python tools/data/webp_containerize.py`（全量重转 + 重建 cards.zip，脚本校验正源存在、张数一致、CRC；新卡图放正源后再跑）
4. **重跑字体子集脚本** `python tools/data/subset_fonts.py`（新卡可能带来新字符；脚本自动断言 cmap 覆盖与 ≤4MB/字重，产出内嵌子集到 `crates/kz-app/assets/fonts/`，跑完需重编译生效——T08/决策 #18）
5. 重启程序生效（thumbs.zip 缓存带版本条目 `_kz_thumbs_v2`：容器内容换代或缓存口径变更时 bump 版本号即自动重建——known-pitfalls #65；不再需要人删缓存）
6. 跑 `cargo nextest run` 确认基线断言（1745 等计数按新基线更新）
