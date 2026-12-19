//! DIY 卡面坐标常量（T74 样张实测版，T75 渲染器直接复用）。
//!
//! 出处：§6.1 = Kards-DIY 原件下 `docs\diykard-apk-analysis.md`（根见本机路径表 `paths.kards_diy_dir`）
//! §6.1「图层顺序（单位 / 指令卡）」12 层表；「样张实测」=
//! 官方导出样张 = Kards-DIY 原件下 `_shots\exported_card.png`（根见本机路径表 `paths.kards_diy_dir`）
//! （SHA-256 fa302634…3812）逐像素反推。
//! **改任何一项都必须先对样张实测，并把修正写进
//! `plan/tasks/active/m09-diy-editor/t74-feasibility.md` ③的修正表。**

/// 画布宽（§6：Canvas 1000×1404）。
pub const CANVAS_W: u32 = 1000;
/// 画布高（§6）。整幅初始化 alpha=0（样张插画区/圆角外为透明，不是白底）。
pub const CANVAS_H: u32 = 1404;

/// 圆角裁剪半径（§6.1 末行：`moveTo/quadraticCurveTo` 圆角矩形 clip，半径约 29~60
/// 随模板；单位模板取 29——样张四角实测吻合）。
pub const CORNER_RADIUS: f32 = 29.0;

// ===== 图层 3（§6.1）：国标条 = `country/*.png`（样张为美国陆军）+ 可选底色条 =====

/// 国标条左上 x（§6.1 #3：`drawImage(set, 192, 25)`；样张实测吻合）。
pub const COUNTRY_X: i64 = 192;
/// 国标条左上 y（同上；素材尺寸 785×160 → 覆盖 192..977 / 25..185）。
pub const COUNTRY_Y: i64 = 25;
/// 国标底色条 `[x, y, w, h]`（§6.1 #3：`fillRect(192,28,784,154)`）。
/// 是否参与合成以样张实测为准（见 T74-可行性.md 修正表）。
pub const COUNTRY_BAR_RECT: [i64; 4] = [192, 28, 784, 154];
/// 国标底色条颜色（§6.1 #3：rgb(32,40,46)）。
pub const COUNTRY_BAR_RGB: [u8; 3] = [32, 40, 46];

// ===== 图层 5（§6.1）：卡号底图 = `cardNumber/K_0_9.png`（35×42）=====

/// 卡号底图左上 x。**样张实测 131**；§6.1 #5 原表「卡号 (163,937)/(455,909)」
/// 与样张不符（§6.1 该行实为兵种合图位置，见 T74-可行性.md 修正表）。
pub const CARD_NUM_X: i64 = 131;
/// 卡号底图左上 y（样张实测）。
pub const CARD_NUM_Y: i64 = 56;

// ===== 兵种合图 = `category/*.png` 整张（步兵 = 660×179，含底板/槽位）=====

/// 兵种合图左上 x（§6.1 #5「(163,937) 左下」位置；样张实测吻合）。
pub const CATEGORY_X: i64 = 163;
/// 兵种合图左上 y（同上；覆盖 163..823 / 937..1116）。
pub const CATEGORY_Y: i64 = 937;

// ===== 图层 12（§6.1）：稀有度/套装水印，底部居中 =====

/// 稀有度水印中心 x（§6.1 #12：`drawImage(..., 500-w/2, 1348)`；样张实测居中吻合）。
pub const RARITY_CENTER_X: i64 = 500;
/// 稀有度水印左上 y（同上；样张 = 精英.png 100×42 → x = 500−50 = 450，y1348..1389）。
/// **样张底部橙色翼徽是精英.png 不是普通.png**——APK JS 单位卡页默认稀有度
/// `Ne=b("精英")`（index-CTw2cKeY.js 实证）；普通.png（126×39）为灰翼，任务初判
/// 有误，见 T74-可行性.md ③修正表。
pub const RARITY_Y: i64 = 1348;

// ===== T75 常量：旧库 `frontend/js/pages/diy-render.js` L326-449（renderCommon）
// 与 L40-220（文字工具函数）逐行实读转抄。行号出处随注释标注（L###）。 =====

// --- 国标条分支（L332-345）---

/// 指令卡国标条左上（L335：`drawImage(barCountry, 844, 49)`；素材=国徽方图）。
pub const ORDER_BAR_POS: (i64, i64) = (844, 49);
/// 右上徽记中心（L339：`drawImage(country, 895-w*s/2+ox, 105-h*s/2+oy, …)`）。
pub const EMBLEM_CENTER: (i64, i64) = (895, 105);
/// 徽记缩放下限（L337：`clamp(num(s.countryScale, 1), 0.2, 3)`；countryScale 缺省 1）。
pub const COUNTRY_SCALE_DEFAULT: f32 = 1.0;
/// 符号高度系数换算（L78 `pctScale`）：`clamp(1 + v/100, 0.05, 3)`（v=百分数）。
pub const SYMBOL_SCALE_MIN: f32 = 0.05;
/// 符号高度系数上限（同上）。
pub const SYMBOL_SCALE_MAX: f32 = 3.0;

// --- 卡号底图（L347-354）---

/// 卡号底图（cost<10 → K_0_9.png 35×42）左上（L352）。
pub const K_SMALL_POS: (i64, i64) = (131, 56);
/// 卡号底图（cost≥10 → K_10.png 25×30）左上（L353 实读 **(144,68)**；
/// 任务书误写「≥10 也 @131,56」，以源码为准）。
pub const K_BIG_POS: (i64, i64) = (144, 68);

// --- 种类底板 / 合图（L356-375、L222-254）---

/// 指令卡种类图（90×90 中格）左上（L374）。
pub const ORDER_CATEGORY_POS: (i64, i64) = (455, 909);
/// 自定义种类图（typeCustom）盒宽基准（L364：`w = 120 * sc`）。
pub const TYPE_CUSTOM_BOX: f32 = 120.0;
/// 自定义种类图中心（L365：`(500-w/2+ox, 1030-h/2+oy)`）。
pub const TYPE_CUSTOM_CENTER: (i64, i64) = (500, 1030);
/// 种类缩放缺省与上下限（L363：`clamp(num(s.categoryScale, 1), 0.2, 3)`）。
pub const CATEGORY_SCALE_DEFAULT: f32 = 1.0;
/// 种类缩放下限（同上）。
pub const CATEGORY_SCALE_MIN: f32 = 0.2;
/// 种类缩放上限（同上）。
pub const CATEGORY_SCALE_MAX: f32 = 3.0;
/// 圆形底板（L369：`plateCircle(259, 1026, 70)`）。
pub const PLATE_CIRCLE: (i64, i64, f32) = (259, 1026, 70.0);
/// 方形底板（L370：`plateSquare(500, 1032, 70, 16)`——半边长 70、角半径 16）。
pub const PLATE_SQUARE: (i64, i64, f32) = (500, 1032, 70.0);
/// 方形底板角半径（同上）。
pub const PLATE_SQUARE_RADIUS: f32 = 16.0;
/// 盾形底板（L371：`plateShield(740, 1026, 70)`）。
pub const PLATE_SHIELD: (i64, i64, f32) = (740, 1026, 70.0);
/// 底板填充色（L224 等：`rgb(46,51,47)`）。
pub const PLATE_RGB: [u8; 3] = [46, 51, 47];
/// 底板描边色（L225：`#d9d5c8`）。
pub const PLATE_STROKE_RGB: [u8; 3] = [217, 213, 200];
/// 底板描边宽（L225：`lineWidth = 7`）。
pub const PLATE_STROKE_W: f32 = 7.0;

// --- 费用数字（L377-389；Roboto-Black，textBaseline=top，色 #b9b8a0）---

/// 费用数字色（L378：`#b9b8a0`；行动/攻/防同色）。
pub const NUM_RGB: [u8; 3] = [185, 184, 160];
/// 费用 <10：字号（L383：160px）。
pub const COST_SMALL_SIZE: f32 = 160.0;
/// 费用 <10：左上（L384：`(32, 45+costOffset)`）。
pub const COST_SMALL_POS: (i64, i64) = (32, 45);
/// 费用 ≥10：字号（L386：109px）。
pub const COST_BIG_SIZE: f32 = 109.0;
/// 费用 ≥10：十位左上（L387：`(28, 60+costOffset)`）。
pub const COST_BIG_TENS_POS: (i64, i64) = (28, 60);
/// 费用 ≥10：个位左上（L388：`(79, 60+costOffset)`）。
pub const COST_BIG_UNITS_POS: (i64, i64) = (79, 60);

// --- 行动费 / 攻 / 防（L391-403；仅单位卡且 attack 非空才画）---

/// 行动费 <10：字号（L397：65px）。
pub const ACT_SMALL_SIZE: f32 = 65.0;
/// 行动费 <10：左上（L398：`(128, 111+actionOffset)`）。
pub const ACT_SMALL_POS: (i64, i64) = (128, 111);
/// 行动费 ≥10：字号（同上：40px）。
pub const ACT_BIG_SIZE: f32 = 40.0;
/// 行动费 ≥10：左上（同上：`(144, 109+actionOffset)`）。
pub const ACT_BIG_POS: (i64, i64) = (144, 109);
/// 攻 <10：字号（L399：124px）。
pub const ATK_SMALL_SIZE: f32 = 124.0;
/// 攻 <10：左上（L400：`(223, 986+statOffset)`）。
pub const ATK_SMALL_POS: (i64, i64) = (223, 986);
/// 攻 ≥10：字号（同上：84px）。
pub const ATK_BIG_SIZE: f32 = 84.0;
/// 攻 ≥10：左上（同上：`(208, 1001+statOffset)`）。
pub const ATK_BIG_POS: (i64, i64) = (208, 1001);
/// 防 <10：字号（L401：124px）。
pub const DEF_SMALL_SIZE: f32 = 124.0;
/// 防 <10：左上（L402：`(705, 986+statOffset)`）。
pub const DEF_SMALL_POS: (i64, i64) = (705, 986);
/// 防 ≥10：字号（同上：84px）。
pub const DEF_BIG_SIZE: f32 = 84.0;
/// 防 ≥10：左上（同上：`(690, 1001+statOffset)`）。
pub const DEF_BIG_POS: (i64, i64) = (690, 1001);

// --- 卡名（L405-420）---

/// 单位卡名锚点（L415：x=`521-w/2`、y=105，textBaseline=middle）。
pub const NAME_UNIT_POS: (i64, i64) = (521, 105);
/// 指令卡名 y（L418：y=1010、x=整幅居中，textBaseline=top）。
pub const NAME_ORDER_Y: i64 = 1010;
/// 卡名字号缺省（L407：`clamp(num(s.nameSize, 72), 20, 200)`）。
pub const NAME_SIZE_DEFAULT: f32 = 72.0;
/// 卡名字号下限（同上）。
pub const NAME_SIZE_MIN: f32 = 20.0;
/// 卡名字号上限（同上）。
pub const NAME_SIZE_MAX: f32 = 200.0;
/// 卡名深色（L409：单位卡默认 `#3b3a40`）。
pub const NAME_DARK_RGB: [u8; 3] = [59, 58, 64];
/// 卡名浅色（L409：`nameColor==="light"` 时 `#afae94`）。
pub const NAME_LIGHT_RGB: [u8; 3] = [175, 174, 148];
/// 指令卡名/词条/正文/署名色（L409/L424/L432：`#4e4e4e`）。
pub const TEXT_INK_RGB: [u8; 3] = [78, 78, 78];
/// 卡名拉丁基线偏移缺省（L415：`num(s.nameLatinOffset)` 缺省 0）。
pub const NAME_LATIN_OFFSET_DEFAULT: f32 = 0.0;

// --- 词条（L201-219、L423-425）---

/// 词条字号（L425：60px）。
pub const KW_SIZE: f32 = 60.0;
/// 单位卡词条 y（L423：`1114 + keywordHeight`）。
pub const KW_UNIT_Y: i64 = 1114;
/// 指令卡词条 y 基（L423：`1010 + nameSize + keywordHeight`）。
pub const KW_ORDER_BASE_Y: i64 = 1010;
/// 词条数字/逗号段偏移（L216：x+2、y+5）。
pub const KW_NUM_DX: f32 = 2.0;
/// 词条数字/逗号段 y 偏移（同上）。
pub const KW_NUM_DY: f32 = 5.0;

// --- 正文（L127-145、L156-199、L428-438）---

/// 正文折行宽上限（L157/L192：`max = 856`）。
pub const TEXT_WRAP_MAX: f32 = 856.0;
/// 非末行左对齐 x（L196：`72`）。
pub const TEXT_LEFT_X: i64 = 72;
/// 正文字号缺省（L434：`clamp(num(s.textSize, 62), 20, 120)`）。
pub const TEXT_SIZE_DEFAULT: f32 = 62.0;
/// 正文字号下限（同上）。
pub const TEXT_SIZE_MIN: f32 = 20.0;
/// 正文字号上限（同上）。
pub const TEXT_SIZE_MAX: f32 = 120.0;
/// 正文行距增量（L435：`lineH = size + 10`）。
pub const TEXT_LINE_GAP: f32 = 10.0;
/// 单位卡正文首行 y（有词条 / 无词条，L429-430：1177 / 1117）。
pub const TEXT_UNIT_WITH_KW_Y: i64 = 1177;
/// 单位卡正文首行 y（无词条）。
pub const TEXT_UNIT_NO_KW_Y: i64 = 1117;
/// 指令卡正文首行 y 基（L431：`1010 + nameSize + (kw?60:0) + 5`）。
pub const TEXT_ORDER_BASE_Y: i64 = 1010;
/// 正文首行附加（L431：`+ 1`）。
pub const TEXT_FIRST_EXTRA: f32 = 1.0;
/// 正文拉丁基线偏移缺省（L436：`num(s.textLatinOffset, 4)`）。
pub const TEXT_LATIN_OFFSET_DEFAULT: f32 = 4.0;

// --- 署名（L601-612）---

/// 署名左上（L606-607：`(65+ox, 1320+oy)`，textBaseline=top）。
pub const FOOTER_POS: (i64, i64) = (65, 1320);
/// 署名字号缺省（L605：`clamp(num(s.footerSize, 16), 8, 40)`）。
pub const FOOTER_SIZE_DEFAULT: f32 = 16.0;
/// 署名字号下限（同上）。
pub const FOOTER_SIZE_MIN: f32 = 8.0;
/// 署名字号上限（同上）。
pub const FOOTER_SIZE_MAX: f32 = 40.0;

// --- 套装角标（L271-298、L442-446）---

/// 角标中心（L445：`(950-w/2+ox, 1360-h/2+oy)`）。
pub const CORNER_CENTER: (i64, i64) = (950, 1360);
/// 角标缩放缺省（L285：`clamp(num(s.setIconScale, 1.25), 0, 3)`）。
pub const SET_ICON_SCALE_DEFAULT: f32 = 1.25;
/// 角标缩放下限（同上，含 0=不画）。
pub const SET_ICON_SCALE_MIN: f32 = 0.0;
/// 角标缩放上限（同上）。
pub const SET_ICON_SCALE_MAX: f32 = 3.0;
/// 未知套装回退名（diy.js L207：不在 SETS 里加载 `基础.png`）。
pub const SET_ICON_FALLBACK: &str = "基础";

/// 内置套装角标基准宽表（L279-282 逐条转抄；盒宽 = 基准宽 × setIconScale，
/// 与素材实际像素解耦——素材按 1×/4× 重生成时盒子不漂）。新增套装同步此表。
pub const SET_ICON_BASE_W: [(&str, i64); 11] = [
    ("基础", 52),
    ("军团", 54),
    ("冬季战争", 42),
    ("忠诚", 42),
    ("战区", 56),
    ("战友", 42),
    ("秘密行动", 48),
    ("突破", 54),
    ("血与铁", 47),
    ("海战", 47),
    ("世纪大战", 48),
];

/// 查套装基准宽；未知套装退「基础」行（L292 语义）。
pub fn set_icon_base_w(set: &str) -> i64 {
    SET_ICON_BASE_W
        .iter()
        .find(|(name, _)| *name == set)
        .map(|(_, w)| *w)
        .unwrap_or(SET_ICON_BASE_W[0].1)
}

// --- 总部模板（T76；旧库 diy-render.js L451-496 renderLocation 逐行实读）---

/// 总部卡名字号缺省（L453：`clamp(num(s.nameSize, 62), 20, 200)`——与 common 的
/// 72 不同，上下限共用 NAME_SIZE_MIN/MAX）。
pub const LOC_NAME_SIZE_DEFAULT: f32 = 62.0;
/// 总部英文名 y（L461：y=58，textBaseline=top；画在遮罩/徽记/边框之前）。
pub const LOC_ENG_NAME_Y: i64 = 58;
/// 总部英文名字号增量（L456：`clamp(nameSize + 120, 40, 300)`）。
pub const LOC_ENG_NAME_SIZE_ADD: f32 = 120.0;
/// 总部英文名字号下限（同上）。
pub const LOC_ENG_NAME_SIZE_MIN: f32 = 40.0;
/// 总部英文名字号上限（同上）。
pub const LOC_ENG_NAME_SIZE_MAX: f32 = 300.0;
/// 总部英文名色（L458：`#dbd5c8`）。
pub const LOC_ENG_NAME_RGB: [u8; 3] = [219, 213, 200];
/// 总部遮罩中心 x（L466：`500 - w*s/2 + countryOffsetX`）。
pub const LOC_SHIELD_CENTER_X: i64 = 500;
/// 总部遮罩 y（L466：`100 + countryOffsetY`，左上）。
pub const LOC_SHIELD_Y: i64 = 100;
/// 总部白徽记中心 x（L471：`500 - w*s/2 + categoryOffsetX`——偏移用
/// **categoryOffset**，旧版特殊行为照抄）。
pub const LOC_EMBLEM_CENTER_X: i64 = 500;
/// 总部白徽记 y（L471：`202 + categoryOffsetY`）。
pub const LOC_EMBLEM_Y: i64 = 202;
/// 总部 HP 字号（L476：180px Roboto-Black，逐字符测宽居中）。
pub const LOC_HP_SIZE: f32 = 180.0;
/// 总部 HP 居中 x（L479：`500 - Σ/2`）。
pub const LOC_HP_CENTER_X: i64 = 500;
/// 总部 HP y（L480：y=777，textBaseline=top）。
pub const LOC_HP_Y: i64 = 777;
/// 总部 HP 缺省（L475：`num(s.hqDefense, 20)`——字段缺省 20）。
pub const LOC_HP_DEFAULT: u32 = 20;
/// 总部卡名 y（L485：y=1056，textBaseline=top，恒 #4e4e4e）。
pub const LOC_NAME_Y: i64 = 1056;
/// 总部正文基（L491：`1056 + nameSize + 5 + textOffset + overallHeight`）。
pub const LOC_TEXT_GAP: f32 = 5.0;
/// 总部正文行距（L491：`lineH: 70` 恒定，非 size+10）。
pub const LOC_TEXT_LINE_H: f32 = 70.0;

// --- 闪卡模板（T76；旧库 diy-render.js L498-599 renderFlash 逐行实读）---

/// 闪卡徽记中心（L507：`900 - w*s/2, 105 - h*s/2`；仅 symbolHeight 系数、无偏移）。
pub const FLASH_EMBLEM_CENTER: (i64, i64) = (900, 105);
/// 闪卡字色白（L531：`rgb(255,255,255)`；只作用卡名/词条/正文/署名）。
pub const FLASH_TEXT_WHITE: [u8; 3] = [255, 255, 255];
/// 闪卡字色黑（L531：`rgb(0,0,0)`；同上；费用/行动/攻/防恒白）。
pub const FLASH_TEXT_BLACK: [u8; 3] = [0, 0, 0];
/// 闪卡正文行距（L583：`lineH: 70` 恒定）。
pub const FLASH_TEXT_LINE_H: f32 = 70.0;
/// 闪卡稀有度 y（L591：y=1342；素材 `flashCard/rarity/{r}_黑.png`）。
pub const FLASH_RARITY_Y: i64 = 1342;
/// 闪卡稀有度 x：精英（L590）。
pub const FLASH_RARITY_X_ELITE: i64 = 450;
/// 闪卡稀有度 x：特殊（L590）。
pub const FLASH_RARITY_X_SPECIAL: i64 = 462;
/// 闪卡稀有度 x：限定（L590）。
pub const FLASH_RARITY_X_LIMITED: i64 = 450;
/// 闪卡稀有度 x：普通/未知（L590 兜底分支）。
pub const FLASH_RARITY_X_DEFAULT: i64 = 437;

// --- 插画（L256-269 drawArt 非占位分支）---

/// 插画中心（L267：中心 (500,600)，非画布几何中心）。
pub const ART_CENTER: (i64, i64) = (500, 600);
/// 插画缩放缺省与上下限（L263：`clamp(num(s.artScale, 1), 0.2, 3)`）。
pub const ART_SCALE_DEFAULT: f32 = 1.0;
/// 插画缩放下限（同上）。
pub const ART_SCALE_MIN: f32 = 0.2;
/// 插画缩放上限（同上）。
pub const ART_SCALE_MAX: f32 = 3.0;
