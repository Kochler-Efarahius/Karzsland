# data/ · 官方只读数据（运行必需收敛形态，决策 #100）

> 一句话用途：程序运行必需的官方数据全在本目录——导出五件套＋卡图容器＋运行时 AI 索引两件；只读，程序与人都不要修改，更新走文末流程。

## 结构图（本目录）

```
data/
├── official/     cards.jsonl（唯一事实源 #7）、cards.csv、relations.jsonl、kards.sqlite（备查）、metadata.json
├── cards.zip     卡图容器：WebP q80、文件名保留 .jpg（卡 ID 禁改名）、条目=imageRel、版本条目 _kz_cards_v1；仅本地不入库 #52
├── ai-index/     运行时两件：hqs.json（启动装配）＋counts.json（数据条版本号）
├── diy-assets/   DIY 制卡素材（CardMake/ 路径被前端 diy.js 硬编码禁改名；fonts-private/ 商业字体不入库 #46，clone 后按其 README §3 本地补齐）
└── INDEX.md      本文件
```

## 简要说明

- 目录名全英文（程序消费路径，决策 #26 双语命名已废止）；旧版程序读不了新 `data/`，回退必须用旧版发行包整体回退。
- 卡牌 md 数据库（1829 md）与 AI 索引纯资料件已迁 `../docs/reference/`（决策 #100，内容逐字保真禁改写）。
- 来源（2026-12-09 自旧库迁移已校验）：official/＝旧库 04_导出（jsonl 1745 行／relations 403 行）；cards.zip＝旧库 02_卡牌图片库 经 `tools/data/webp_containerize.py` 打包（1762 张，CRC 全过）；个人 DIY、thumbs、旧库会话入口等已排除不入仓。
- diy-assets 逐目录许可、未迁清单、哈希校验（179/179）与字体回退链见 `diy-assets/README.md`。

## 更新流程（官方出新卡时）

1. 旧库跑流水线（parse→ingest→…→export）；拷 official/ 五件，新卡图放旧库正源 `02_卡牌图片库/`，资料件更新 `../docs/reference/`，hqs.json／counts.json 拷入 `ai-index/`
2. 重跑 `python tools/data/webp_containerize.py`（全量重转＋重建 cards.zip，脚本自校验张数与 CRC）
3. 重跑 `python tools/data/subset_fonts.py`（新字符断言 cmap 覆盖与 ≤4MB/字重，产出内嵌子集，需重编译生效）
4. 重启程序生效（thumbs.zip 缓存版本条目 `_kz_thumbs_v2` 自动重建）；`cargo nextest run` 确认基线断言（1745 等计数按新基线更新）
