# SKILL：KARDS 卡牌库维护（2026-11-26 全量版）

工作区：D:/桌面/卡兹陆/卡牌数据库
- 数据：01_卡牌数据库/{国家}/{费用}/{卡名}.md（1646 官方卡 + DIY）
- 图片：02_卡牌图片库/{国家}/{费用}/{卡名}/卡图.jpg
- 系统：03_系统/转录/scripts；官方数据 03_系统/转录/data/official
- 导出：04_导出；软件：05_KARDS 工作台；归档：06_归档；AI：00_AI速读

## 0. 当前状态

- 官方 1646：官方 1517、老兵 44、衍生物 85；可构筑 1561。
- 382 条关系：303 canCreate + 44 老兵 + 35 惩戒池人工边。
- 全中文描述；令牌术语废弃；UN 御蔵号已纠正 IJN 御藏号（无别名）。
- 0 待转录、0 存疑、0 断链；check.py 0 错误。

## 1. 铁律

1. 不手改已生成 md；改 transcripts/card_fields 后跑 ingest。
2. 不改卡图文件名；文件名是来源文件 ID。
3. 旧版/旧图进 06_归档；不静默删。
4. 同名用路径链接；不要裸 卡名。
5. 描述中文；卡名可含型号/英文缩写。
6. 大改前备份；本库已建 git（`main`），回滚用 git。

## 2. 流水线

    $py = "C:\Users\Ktu67\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe"
    $sk = "D:\桌面\卡兹陆\卡牌数据库\03_系统\转录\scripts"

    & $py "$sk\parse.py"
    & $py "$sk\ingest.py"
    & $py "$sk\validate.py"
    & $py "$sk\check.py"
    & $py "$sk\language_check.py"
    & $py "$sk\relations_check.py"
    & $py "$sk\build_pages.py"
    & $py "$sk\export.py"
    & $py "$sk\build_ai_pack.py"
    & $py "$sk\thumbs.py"
    & $py "$sk\hq_check.py"
    & $py "$sk\link_check.py"

## 3. 脚本

| 脚本 | 用途 |
|---|---|
| parse.py | 扫卡图 -> index.json |
| ingest.py | 生成 md/索引；写类别/可构筑/关系；保留评价 |
| validate.py | md 与源图一一对应 |
| check.py | 全库硬性自检 |
| language_check.py | 中文描述检查 |
| relations_check.py | 关系图检查 |
| build_pages.py | 总索引/类别/关键词/系列/关系索引 |
| export.py | cards.jsonl/csv/sqlite/relations/metadata |
| build_ai_pack.py | 00_AI速读 |
| thumbs.py | 208px 缩略图 |
| link_check.py | 双链/图链/裸链接检查 |
| hq.py | 官方/DIY/通用 HQ 接口 |
| hq_check.py | 官方/DIY 总部校验 |
| test_hq.py | HQ 接口测试 |
| build_tag_pages.py | 标签索引/高频复核页 |
| tags_check.py | 标签覆盖率/枚举检查 |
| derive_tags.py | 从正文派生触发/效果/目标 |
| kards_code.py | 卡组代码/文本卡表解析与生成 |
| deck.py | 卡组校验、曲线、统计 |
| add_missing_official.py | 131 张全量入库/关系 |
| fix_ijn_name.py | UN 御蔵号 -> IJN 御藏号（无别名） |

## 4. 新增卡

1. 图放 02_卡牌图片库/{国家}/{费用}/{卡名}/。
2. parse.py。
3. 写 transcripts/zz_fixups 记录（id=文件名去 .jpg）。
4. card_fields.json 补官方ID/导入码/卡池/英文名/类别/可构筑/关系；卡图文件名里的稀有度段/费用段写错时加 `"rarity"` / `"cost"` 覆盖（parse/ingest 都认，例：燃烧的天空 金卡→铁卡、B-29 费用 15→12）。
5. ingest + check + export + AI pack。

## 5. DIY

- 01_卡牌数据库/DIY；02_卡牌图片库/DIY。
- 字段：卡牌来源、设计者、DIY状态、DIY版本、平衡说明、国家代码、版本图标、关键词来源。
- 不占官方 1646、不进口官方卡组代码。
- 注册表：03_系统/数据/nations.json、keywords.json、tags.json。

## 5.1 系列

- OceaniaStorm = 澳新风暴；OnlySpawnable 本地标为衍生物。
- 装甲楔形阵、第14装甲掷弹兵团已改澳新风暴；B-24D 已改衍生物/银卡/不可构筑。

## 6. 已知

- 软件是 stdlib MVP；FastAPI/React 可替换。
- 触发/效果/目标标签已派生（1646/1646）；tags_check.py 0 错误。
- 15 个官方 HQ 已入库；支持 DIY/通用 HQ；HQ 可选，不写入 %% 代码。
- 旧图已删除 15,208 张；活动库 1646 张官方图。
- karsenal 个别中文名有笔误（vanguard 作“先峰”），库内保留正确名。
