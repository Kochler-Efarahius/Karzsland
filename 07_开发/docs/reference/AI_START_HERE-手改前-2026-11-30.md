# AI_START_HERE

> 本库的 AI 入口。任何任务先读本文件，再按需读 00_AI速读 的其他文件；不要先全库扫描。

## 数据版本

- 官方卡：1646 张（官方 1517、老兵 44、衍生物 85）。
- 总部：15 个，独立计数；不写入 %% 代码。
- 官方版本：karsenal V54 / 官方卡图 v54。
- 全部描述中文；卡名可含型号/英文缩写。
- DIY 单独一套，不在这 1646 张里。

## 读取顺序

1. 本文件。
2. 00_AI速读/counts.json（总量/分类/国家）。
3. 00_AI速读/schema.json（字段/枚举/命名）。
4. 00_AI速读/cards.index.jsonl（一行一卡，定位用）。
5. 00_AI速读/cards.text.jsonl（正文检索用）。
6. 00_AI速读/relations.jsonl（从属/衍生关系）。
7. 00_AI速读/hqs.json（15 个总部；HQ 不进 1646 和 %% 代码）。
8. 00_AI速读/deck-rules.json（40 张、盟国、同名、HQ 规则）。
9. 00_AI速读/tags.json（触发/效果/目标定义与计数）。
10. 00_AI速读/diy_hqs.json（DIY HQ；接口见 hq.py）。
11. 需要精确正文/图片时，再打开 cards.index 里的 path 对应 md。

## 不要做

- 不要 cat 整个 01_卡牌数据库 或 02_卡牌图片库。
- 不要先读 cards.jsonl（1.7MB）；先读 index/text。
- 不要把“令牌”当术语；统一叫“衍生物”。
- 不要把卡片“官方名”当别名；UN 御蔵号已纠正为 IJN 御藏号，不保留。
- 不要把衍生物算进可构筑卡；是否可构筑字段为准。
- 不要修改本目录；由 build_ai_pack.py 生成。

## 常用查询

按名字定位：

    rg '"name":"M10 狼獾"' 00_AI速读/cards.index.jsonl

按类别：

    rg '"category":"衍生物"' 00_AI速读/cards.index.jsonl

按国家 + 费用：

    rg '"nation":"04苏联","cost":2' 00_AI速读/cards.index.jsonl

按正文：

    rg '抽 2 张反制' 00_AI速读/cards.text.jsonl

按导入码：

    rg '"importCode":"dt"' 00_AI速读/cards.index.jsonl

按关系：

    rg '"source":"outrage"' 00_AI速读/relations.jsonl

用 Python 过滤：

    import json
    rows=[json.loads(x) for x in open('00_AI速读/cards.index.jsonl',encoding='utf-8')]
    out=[r for r in rows if r['nation']=='04苏联' and r['cost']<=2 and r['playable']]

## 字段约定

- id：官方ID；DIY 用 DIY- 前缀。
- category：官方/老兵/衍生物/DIY。
- variant：无/老兵。
- playable：是否可构筑；衍生物为 false。
- pool：活跃/预备/衍生/中立/DIY。
- importCode：2 字符；1 张衍生物 1 字符；衍生物不进卡组代码。
- relations：source→target，type=衍生物/老兵/衍生。
- HQ：15 个，独立 hqs.json；HQ 可选，文本卡表 HQ 行不写入 %% 代码。
- tags：triggers/effects/targets/tagSource；每卡至少一个“其他”兜底；自动标签可人工覆盖。

## 备注

- 04_导出/cards.jsonl 是完整导出；00_AI速读 是给 AI 的轻量索引。
- 需要写代码/软件时，接口与字段见 00_AI速读/schema.json 和 05_KARDS 工作台/README.md。
