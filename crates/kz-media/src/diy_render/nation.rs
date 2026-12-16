//! DIY 国家名 → 素材/字体映射（T76）：旧库 `frontend/js/pages/diy.js`
//! `NATIONS` 表（L15-24）+ `nationInfo`（L104，未命中退首项德国）+
//! `renderCanvas` 映射（L196-219）+ `diy-render.js` L457 英文名字体表。
//!
//! T75 偏差 D8（国家名→素材映射留调用方）在本层收口：kz-media 的调用方
//! （T77 编辑器）只传国家代码（"01德国"…"11中立"），本层负责——
//! - `asset_name`：澳新→英国（diy.js L196 `nation.name === "澳新" ? "英国" :
//!   nation.name`），总部遮罩/白徽记素材名；
//! - `short`：闪卡短名（澳新→eng，diy.js L211；中立→neutral 走
//!   `country/中立.png`、不画底部国家条）；
//! - 英文名字体键（diy-render.js L457：01德国→Ger、02英国→Eng、03日本→Jap、
//!   04苏联→Sov、05美国→Usa，其余→FangZhengKaiTi——**澳新英文名不映射 Eng**，
//!   它走素材映射不走字体表）。
//!
//! 闪卡框架分支（diy.js `frameAsset` L112-124 + diy-render.js L499）：
//! **按兵种推导，不由 flash_branch 字段决定**（该字段仅存档）——
//! 战斗机/轰炸机→air「空军」、指令/反制→command「指令」、其余→land「陆军」。

use super::fonts::EngNameFont;

/// 一行国家映射（diy.js NATIONS 表 + 派生字段）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nation {
    /// 国家代码（diy.js NATIONS.code，如 "01德国"）。
    pub code: &'static str,
    /// 素材名（diy.js `nationName`：澳新→英国；中立→中立）。
    pub asset_name: &'static str,
    /// 闪卡短名（diy.js `flashShort`：anz→eng；中立→neutral）。
    pub short: &'static str,
    /// 是否中立（闪卡徽记走 `country/中立.png`、不画底部国家条）。
    pub neutral: bool,
    /// 总部英文名字体键（diy-render.js L457）。
    pub eng_font: EngNameFont,
}

/// diy.js L15-24 NATIONS 表逐行转抄 + L196/L211/L457 派生字段。
/// 新增国家：NATIONS 表、素材目录、字体表三处同步（旧库同款约束）。
pub const NATIONS: [Nation; 11] = [
    Nation {
        code: "01德国",
        asset_name: "德国",
        short: "ger",
        neutral: false,
        eng_font: EngNameFont::Ger,
    },
    Nation {
        code: "02英国",
        asset_name: "英国",
        short: "eng",
        neutral: false,
        eng_font: EngNameFont::Eng,
    },
    Nation {
        code: "03日本",
        asset_name: "日本",
        short: "jap",
        neutral: false,
        eng_font: EngNameFont::Jap,
    },
    Nation {
        code: "04苏联",
        asset_name: "苏联",
        short: "sov",
        neutral: false,
        eng_font: EngNameFont::Sov,
    },
    Nation {
        code: "05美国",
        asset_name: "美国",
        short: "usa",
        neutral: false,
        eng_font: EngNameFont::Usa,
    },
    Nation {
        code: "06法国",
        asset_name: "法国",
        short: "fra",
        neutral: false,
        eng_font: EngNameFont::Kaiti,
    },
    Nation {
        code: "07意大利",
        asset_name: "意大利",
        short: "ita",
        neutral: false,
        eng_font: EngNameFont::Kaiti,
    },
    Nation {
        code: "08波兰",
        asset_name: "波兰",
        short: "pol",
        neutral: false,
        eng_font: EngNameFont::Kaiti,
    },
    Nation {
        code: "09芬兰",
        asset_name: "芬兰",
        short: "fin",
        neutral: false,
        eng_font: EngNameFont::Kaiti,
    },
    // 澳新：素材名→英国（L196）、短名→eng（L211），字体键不在 L457 表 → 楷体
    Nation {
        code: "10澳新",
        asset_name: "英国",
        short: "eng",
        neutral: false,
        eng_font: EngNameFont::Kaiti,
    },
    Nation {
        code: "11中立",
        asset_name: "中立",
        short: "neutral",
        neutral: true,
        eng_font: EngNameFont::Kaiti,
    },
];

/// 代码 → 映射行；未命中退首项德国（diy.js L104-106
/// `NATIONS.find(...) || NATIONS[0]` 同语义）。
pub fn nation(code: &str) -> &'static Nation {
    NATIONS
        .iter()
        .find(|n| n.code == code)
        .unwrap_or(&NATIONS[0])
}

/// 闪卡框架/种类分支（frameAsset L112-124：兵种推导）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FlashBranch {
    /// 框架目录名（land / air / command）。
    pub dir: &'static str,
    /// 框架文件后缀（陆军 / 空军 / 指令）。
    pub suffix: &'static str,
    /// `flashCard/type/` 种类素材名（反制→「反制」，非 common 的「反制指令」）。
    pub type_stem: &'static str,
    /// 指令型（type==="指令"||"反制"，diy-render.js L499）：复用 order 布局。
    pub command: bool,
    /// 空军型（战斗机/轰炸机）：徽记用 `_air` 变体。
    pub air: bool,
}

const LAND_INFANTRY: FlashBranch = FlashBranch {
    dir: "land",
    suffix: "陆军",
    type_stem: "步兵",
    command: false,
    air: false,
};

/// 兵种（diy.js TYPES 全集 7 种）→ 闪卡分支；未命中退步兵
/// （diy.js `typeShort`：`TYPES.find(...) || TYPES[0]` 同语义）。
pub fn flash_branch(unit_type: &str) -> FlashBranch {
    match unit_type {
        "坦克单位" => FlashBranch {
            type_stem: "坦克",
            ..LAND_INFANTRY
        },
        "火炮单位" => FlashBranch {
            type_stem: "炮兵",
            ..LAND_INFANTRY
        },
        "战斗机单位" => FlashBranch {
            dir: "air",
            suffix: "空军",
            type_stem: "战斗机",
            command: false,
            air: true,
        },
        "轰炸机单位" => FlashBranch {
            dir: "air",
            suffix: "空军",
            type_stem: "轰炸机",
            command: false,
            air: true,
        },
        "指令" => FlashBranch {
            dir: "command",
            suffix: "指令",
            type_stem: "指令",
            command: true,
            air: false,
        },
        "反制" => FlashBranch {
            dir: "command",
            suffix: "指令",
            type_stem: "反制",
            command: true,
            air: false,
        },
        // 步兵单位 / 未知 → TYPES[0].short = 步兵
        _ => LAND_INFANTRY,
    }
}

/// 闪卡框架相对路径（diy.js frameAsset：`flashCard/frame/{dir}/{色}框架-{suffix}.png`）。
pub fn flash_frame_path(branch: &FlashBranch, color: &str) -> String {
    format!(
        "flashCard/frame/{}/{}框架-{}.png",
        branch.dir, color, branch.suffix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nation_table_matches_diy_js() {
        assert_eq!(NATIONS.len(), 11, "diy.js L15-24 实读 11 国");
        assert_eq!(nation("04苏联").asset_name, "苏联");
        assert_eq!(nation("04苏联").eng_font, EngNameFont::Sov);
        assert_eq!(nation("01德国").eng_font, EngNameFont::Ger);
        assert_eq!(nation("05美国").eng_font, EngNameFont::Usa);
        // 澳新：素材名→英国、短名→eng、字体键→楷体（L457 表无澳新）
        let anz = nation("10澳新");
        assert_eq!(anz.asset_name, "英国");
        assert_eq!(anz.short, "eng");
        assert_eq!(anz.eng_font, EngNameFont::Kaiti);
        // 中立：中立素材、无底部条
        let neutral = nation("11中立");
        assert!(neutral.neutral);
        assert_eq!(neutral.short, "neutral");
        // 未命中退德国（nationInfo || NATIONS[0]）
        assert_eq!(nation("99不存在").asset_name, "德国");
        // 法/意/波/芬 → 楷体键
        for code in ["06法国", "07意大利", "08波兰", "09芬兰"] {
            assert_eq!(nation(code).eng_font, EngNameFont::Kaiti, "{code} → 楷体键");
        }
    }

    #[test]
    fn flash_branch_matrix_matches_frame_asset() {
        // 兵种 → (dir, suffix, type_stem, command, air)
        let cases = [
            ("步兵单位", ("land", "陆军", "步兵", false, false)),
            ("坦克单位", ("land", "陆军", "坦克", false, false)),
            ("火炮单位", ("land", "陆军", "炮兵", false, false)),
            ("战斗机单位", ("air", "空军", "战斗机", false, true)),
            ("轰炸机单位", ("air", "空军", "轰炸机", false, true)),
            ("指令", ("command", "指令", "指令", true, false)),
            ("反制", ("command", "指令", "反制", true, false)),
        ];
        for (input, (dir, suffix, stem, command, air)) in cases {
            let b = flash_branch(input);
            assert_eq!(
                (b.dir, b.suffix, b.type_stem, b.command, b.air),
                (dir, suffix, stem, command, air),
                "{input} 分支映射"
            );
        }
        // 未知兵种退步兵（typeShort || TYPES[0]）
        let b = flash_branch("不存在的兵种");
        assert_eq!((b.dir, b.type_stem), ("land", "步兵"));
    }

    #[test]
    fn flash_frame_path_matrix_6_colors_x_3_branches() {
        const COLORS: [&str; 6] = ["金色", "红色", "绿色", "蓝色", "黑色", "青色"];
        for color in COLORS {
            let land = flash_frame_path(&flash_branch("步兵单位"), color);
            assert_eq!(land, format!("flashCard/frame/land/{color}框架-陆军.png"));
            let air = flash_frame_path(&flash_branch("轰炸机单位"), color);
            assert_eq!(air, format!("flashCard/frame/air/{color}框架-空军.png"));
            let cmd = flash_frame_path(&flash_branch("指令"), color);
            assert_eq!(cmd, format!("flashCard/frame/command/{color}框架-指令.png"));
        }
    }
}
