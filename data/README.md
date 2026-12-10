# data/ · 官方只读数据

本目录是官方卡牌数据：三个文本子目录随 git 入库；`卡牌图片_images/`（1763 张）**仅本地不入库**（决策 #52，克隆后需按下表来源映射自备放入）。**程序与人都不要修改这些文件**；
官方出新卡/平衡调整时，在旧库（`D:\桌面\卡兹陆\卡牌数据库`）跑 Python 流水线更新，
再按文末「更新流程」同步过来。

> 目录命名：`data/` 根为程序消费路径（保持英文），子目录按「中文名_英文名」双语命名（决策 #26）。

## 来源映射（2026-12-09 迁移自旧库，已校验）

| 子目录 | 来源 | 内容 | 校验数 |
|---|---|---|---|
| `官方导出_official/` | 旧库 `04_导出/` | cards.jsonl、cards.csv、relations.jsonl、kards.sqlite（存档备查）、metadata.json | jsonl 1745 行 / relations 403 行 |
| `卡牌图片_images/` | 旧库 `02_卡牌图片库/` | 官方卡图 416×585（**文件名即稳定 ID，不可改名**）、HQ 图、国家/版本图标 | 1762 张 |
| `卡牌数据库_cards-md/` | 旧库 `01_卡牌数据库/` | 卡牌 md（frontmatter 结构化源，Obsidian 兼容）+ 索引 + 关系索引 | 1829 个 md |
| `AI索引_ai-index/` | 旧库 `00_AI速读/` | AI 轻量索引（cards.index / cards.text / relations / schema / counts / deck-rules / hqs 等） | — |

## 迁移时排除的（个人数据 / 旧库会话入口，不进本仓）

- `04_导出/thumbs/`（可再生缩略图）、`cards_diy.jsonl`（个人 DIY 导出）
- `00_AI速读/cards.diy*.jsonl`（个人 DIY 索引）、`AI_START_HERE.md`、`DO_NOT_EDIT.md`（旧库会话入口，本项目入口见 `docs/current-state.md`）
- `01_卡牌数据库/DIY/`（个人 DIY 内容）、`卡组/*.txt` 仅保留公开样例「宇 宙 苏.txt」

## 更新流程（官方出新卡时）

1. 旧库跑流水线（parse→ingest→…→export）
2. 拷贝更新物：`官方导出_official/` 五个文件、对应新增卡图到 `卡牌图片_images/`、更新 `卡牌数据库_cards-md/` 与 `AI索引_ai-index/`
3. **重跑字体子集脚本** `python 脚本_scripts/subset-fonts.py`（新卡可能带来新字符；脚本自动断言 cmap 覆盖与 ≤4MB/字重，产出内嵌子集到 `crates/kz-app/assets/fonts/`，跑完需重编译生效——T08/决策 #18）
4. **删除缩略图缓存 `用户数据_user/cache/thumbs.zip`**（程序启动会按新数据重建；不删则显示旧图——known-pitfalls #12 字体子集同款约定）
5. 重启程序生效；跑 `cargo nextest run` 确认基线断言（1745 等计数按新基线更新）
