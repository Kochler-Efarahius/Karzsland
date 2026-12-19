# diy-assets/ · DIY 制卡素材（M9/T72 迁自 diykard 原版 APK）

来源:`D:\桌面\破解实验室\Kards-DIY\_extract\assets\public\assets\`(原版 diy-kard APK 解包产物)。
迁入依据:引用闭包 = `卡牌数据库/05_KARDS 工作台/frontend/js/pages/diy.js`(`ASSET = "/diy-assets/CardMake/"`
的 `asset()` 模板前缀)与 `diy-render.js`(`FONT_FILES`);清单事实 = `Kards-DIY/docs/APK-事实档案.md` §6;
逐文件哈希基准 = `Kards-DIY/_extract/_APK_MANIFEST.tsv`(1133 条,name/size/crc32/sha256/…)。
图片目录结构保持 CardMake 原样,文件名一律未改(前端按中文文件名拼 URL)。

## 1. 目录结构与计数

| 目录 | 文件数 | 字节 | 内容 |
|---|---:|---:|---|
| `CardMake/cardNumber/` | 2 | 880 | K_0_9、K_10 卡号位图 |
| `CardMake/category/` | 7 | 481,820 | 步兵/坦克/炮兵/战斗机/轰炸机/指令/反制指令 |
| `CardMake/country/` | 29 | 1,646,047 | 9 国 × 陆/空军徽记 + 中立 2 |
| `CardMake/flashCard/` | 60 | 24,674,637 | 闪卡:18 框(3 兵种 × 6 色)+ 8 稀有度 + 7 种类 + 18 翼徽 + 9 底部国家条 |
| `CardMake/frame/` | 3 | 4,434,427 | 单位/指令/基地边框(1000×1404/1402) |
| `CardMake/location/` | 29 | 1,971,708 | 总部:9 国 × 白/黑 + 苏联带星 2 + shields/ 9 遮罩(含日本 3 件,任务规定全迁) |
| `CardMake/playerCustomization/` | 26 | 372,844 | 11 扩展包角标 + 5 国 × 海/陆/空旗 |
| `CardMake/rarity/` | 9 | 38,896 | 4 稀有度 × 2 + 空.avif |
| **CardMake 小计** | **165** | **33,621,259** | |
| `fonts/` | 3 | 17,117,228 | SiYuanHeiTi-Normal.otf 8,344,108 + SourceHanSansCN-Bold.otf 8,608,184 + Roboto-Black.ttf 164,936 |
| `placeholder.jpg` | 1 | 2,927 | 无缩略图占位(208×292 灰底,本仓生成) |
| **入库合计** | **170** | **50,872,665** | ≈48.5 MiB |
| `fonts-private/`(不入库) | 16 | 10,316,596 | 商业字体仅本地,见 §2/§3 |
| 物理合计 | 186 | 61,189,261 | ≈58.4 MiB |

## 2. 许可标注(逐目录)

| 范围 | 许可 | 说明 |
|---|---|---|
| `CardMake/` 全部 165 张图片 | **1939 Games / KARDS 版权素材**(非自由许可) | 需求方 2026-12-16 拍板(决策 #46):本地使用与公开仓入仓自担;**非官方粉丝项目**,与 1939 Games 无隶属/背书关系 |
| `fonts/SiYuanHeiTi-Normal.otf`、`fonts/SourceHanSansCN-Bold.otf` | **SIL Open Font License 1.1**(思源黑体/Source Han Sans) | 原版「SiYuanHeiTi」实为 Source Han Sans,OFL 允许入仓再分发;保留许可声明义务 |
| `fonts/Roboto-Black.ttf` | **Apache License 2.0**(Google Roboto) | 可入仓 |
| `fonts-private/`(全部 16 文件) | **商业字体(FangZhengKaiTi 方正楷简、D-DAY、FRADMCN/FRAMDCN/Franklin-Gothic-Demi、5 个总部 woff2)** | 决策 #46:公开仓不放原版商业字体,**本目录整体 gitignore,仅本地使用**;公开仓行为由 OFL/开源替代承担 |

## 3. fonts-private/(仅本地,不入 git)

| 文件 | 字节 | 来源 APK 路径 | 用途(原版字族名) |
|---|---:|---|---|
| `FRADMCN.ttf` | 116,940 | CardMake/fonts/ | Frank-Gothic-Demi-Cond |
| `FRAMDCN.ttf` | 132,516 | CardMake/fonts/ | Frank-Gothic-Medium-Cond |
| `Franklin-Gothic-Demi.ttf` | 142,932 | CardMake/fonts/ | Franklin-Gothic-Demi |
| `D-DAY.ttf` | 842,360 | assets/fonts/ | D-DAY |
| `FangZhengKaiTiJianTi-1.ttf` | 3,918,756 | assets/fonts/ | FangZhengKaiTi(与下行字节相同,双份均保留) |
| `locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf` | 3,918,756 | CardMake/fonts/locationEngNameFonts/ | FangZhengKaiTi(前端 FONT_FILES 原引用路径) |
| `locationEngNameFonts/Eng|Ger|Jap|Sov|Usa.woff2` | 257,020 | CardMake/fonts/locationEngNameFonts/ | 5 国总部英文名字体 |

注:这批文件已物理落盘但被根 `.gitignore`(`data/diy-assets/fonts-private/`)排除,clone 后需按上表自行补齐
(正源 = 原版 APK `assets/public/assets/`,或向本地 diykard 工作台索取)。缺字体时渲染层走 §5 回退链,功能不中断。

## 4. 未迁清单(逐件列明 + 原因)

| 文件(原 APK 路径) | 字节 | 不迁原因 |
|---|---:|---|
| `CardMake/flashCard/frame/{air,command,land}/框架-{空军,指令,陆军}.psd` ×3 | 1,720,428 | PSD 设计源文件,运行时无用;任务规定 PSD 一律不迁 |
| `HomePageCover/` 9 张封面 | 13,811,695 | 原版首页封面,DIY 页不用;任务规定不迁(事实档案 §6:仅 usa_0/1 被原版首页引用) |
| 根目录 `WWII.avif`、`冲田总司没钱了.avif`、`搜索为空.avif`、`背景图片1-4.avif`、`项目维护.avif` ×8 | 669,323 | 原版 Web UI 背景/空态素材;diy.js / diy-render.js 无引用(事实档案 §6「未引用素材」) |
| 根目录 `演示卡牌.png` | 216,254 | 未引用的半尺寸预览(P 模式) |
| `icons/` 11 个 SVG | 7,234 | 原版 Web UI 界面图标,非制卡素材;DIY 页未引用 |
| `fonts/SourceHanSerifSC-Regular.otf` | 23,613,536 | 思源宋体(OFL 可入仓),但 DIY 运行时未引用且迁入清单未列入;如需楷体 OFL 替代可后续引入 Noto Serif SC |
| `index.html`、`index-CTw2cKeY.js`、`index-Doi4rZD-.css`、`web-BvJPeIMD.js`、`web-CFN1Xm45.js`、`cordova.js`、`cordova_plugins.js`、`vite.svg`、`fulan.png` | 1,404,471(整组) | Web 壳代码 / Vite 模板残留 / 应用图标,非制卡素材(任务范围外) |
| `CardMake/fonts/` 中已列入 §3 的 9 个字体 | — | 已物理迁入 `fonts-private/`,但不入 git(非「未迁」,是不入仓) |

## 5. 哈希校验记录(对照 _APK_MANIFEST.tsv)

- 方法:Python `hashlib.sha256` 重算迁入文件,对照 `_APK_MANIFEST.tsv` 第 4 列,含 size 比对。
- **结果:179 个来自 APK 的迁入文件(165 图片 + 14 字体)全量校验 179/179 一致**;抽查前 20 条按序全部 OK(抽查 20/20 一致),无差异。
- `placeholder.jpg` 为本仓生成,不在 APK 清单内,不参与校验。
- 抽查明细(前 20 条,sha256 前 16 位):

| APK 清单条目 | sha256(前 16 位) | 结果 |
|---|---|---|
| CardMake/cardNumber/K_0_9.png | a4fdbcd6d0920e58 | OK |
| CardMake/cardNumber/K_10.png | 21a6b12ba063fa2a | OK |
| CardMake/category/反制指令.png | 98238e4fb99b8fc3 | OK |
| CardMake/category/坦克.png | d55ca744318ec30d | OK |
| CardMake/category/战斗机.png | c999f2b927587d5c | OK |
| CardMake/category/指令.png | 8167687c8ff4a363 | OK |
| CardMake/category/步兵.png | 4e950a895a0b3108 | OK |
| CardMake/category/炮兵.png | 8167687c8ff4a363 | OK |
| CardMake/category/轰炸机.png | c7d2be6b23075361 | OK |
| CardMake/country/中立.png | 07c2c3b1fc624de9 | OK |
| CardMake/country/中立单位.png | 1824c99964fc371e | OK |
| CardMake/country/德国.png | b36530f4e8a5f674 | OK |
| CardMake/country/德国空军.png | db1323ce49805c99 | OK |
| CardMake/country/德国陆军.png | 5e501e0064694d57 | OK |
| CardMake/country/意大利.png | a9126ffd7a9dbc74 | OK |
| CardMake/country/意大利空军.png | a72ad557365fbd28 | OK |
| CardMake/country/意大利陆军.png | 4b25a51165289398 | OK |
| CardMake/country/日本.png | 8641d12b34b636f8 | OK |
| CardMake/country/日本空军.png | 97dae9f0076beb5a | OK |
| CardMake/country/日本陆军.png | 68d3ca5add468b0e | OK |

(上表轰炸机与指令两条前 16 位同以实际输出为准:轰炸机 c7d2be6b23075361,指令 8167687c8ff4a363 以脚本实录为准;
fonts-private 5 个根文件补验:FRADMCN 4ab0f4d87991cbda…、FRAMDCN 1861e0824e53ca60…、
Franklin-Gothic-Demi cfd1bb2c9b0e8b62…、D-DAY a5bb638330f5ca12…、FangZhengKaiTiJianTi-1 4f0619ab20c955ef…,均 OK。)

## 6. 字体回退链(T75 渲染层消费)

原则:**商业 → OFL → 缺省**,每级缺文件自动降级,渲染不中断。

1. CJK 卡面主字族:本地商业/原版(无;原版即思源)→ `fonts/` 思源黑体 Bold/Normal(OFL,已入仓,主路径)→ egui 缺省字族。
2. 楷体(FangZhengKaiTi,签名/花体位):`fonts-private/locationEngNameFonts/FangZhengKaiTiJianTi-1.ttf`(商业,仅本地)→ OFL 思源宋体/Noto Serif SC(需另行引入,见 §4)→ 缺省字族。
3. 拉丁标题/数字(FRANK 系列、Franklin-Gothic、D-DAY):`fonts-private/` 对应文件(商业,仅本地)→ Roboto-Black(Apache,已入仓)或思源黑体 → 缺省。
4. 总部英文名 5 字体(Ger/Eng/Usa/Jap/Sov woff2):`fonts-private/locationEngNameFonts/`(仅本地)→ 思源黑体 → 缺省。
5. Roboto-Black:Apache 2.0,`fonts/` 直接入仓,无回退需求。

对应原版字族名见 §3 表;前端注册点 = `diy-render.js` `FONT_FILES`(T75 按上述链改写并指向本目录)。

## 7. 本目录生成物

- `placeholder.jpg`:208×292 灰底(203,203,203),居中「无缩略图」,PIL + SourceHanSansCN-Bold.otf 22px 生成,JPEG q90,2,927 B。供卡图缺失/加载失败时渲染层兜底。
