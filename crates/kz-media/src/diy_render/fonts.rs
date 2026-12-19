//! DIY 卡面字体加载（T75）：8 个卡面字族 + 三级回退链。
//!
//! 回退口径（T75 任务书第 1 条）：**字体根目录参数化、按序探测**——生产由调用方
//! 传「先 `data/diy-assets/fonts-private/`（本地原版：Frank/D-DAY/方正楷体等）后
//! `data/diy-assets/fonts/`（OFL：思源 Bold/Normal、Roboto-Black）」双根；测试只传
//! OFL 根即可验证回退。字族两个候选文件名都找不到时退下一个字族（见
//! [`DiyFonts`] 各 getter 的链），全部缺失时退 `fallback`（首个成功加载的字体，
//! 「ab_glyph 默认」的唯一可行落法——ab_glyph 不自带字体）；一份都没有时文字层
//! 整层跳过（渲染不报错：编辑器预览不能因字体缺失崩）。
//!
//! 5 个国家英文名字体仅总部英文名用（T76）：`locationEngNameFonts/{Ger|Eng|Jap|
//! Sov|Usa}.ttf`（T77b 第 0 步已由 woff2 离线转出 ttf 同目录落位；woff2 容器
//! ab_glyph 不可解码，本层只认 ttf）。五国键命中原版字体；ttf 缺失（无私有字体
//! 环境）退思源粗体（偏差 D9 回退链保留）。
//!
//! 字号口径：canvas `font = "62px X"` 的 px 是 **em**；ab_glyph `PxScale` 是字高
//! （ascent−descent），用 T45 `em_scale` 同一换算（em × height_unscaled / upem）。
//! 基线按 em 方框定位，纯数值独立以数字轮廓顶边定位。

use std::path::Path;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

/// 8 个卡面字族的解析结果（`None` = 三级回退都未命中）。
pub struct DiyFonts {
    /// 中文粗黑：SiYuanHeiTiBold（OFL 侧同名 SourceHanSansCN-Bold.otf）。
    cjk_bold: Option<FontArc>,
    /// 中文常规：SiYuanHeiTi-Normal.otf（OFL）。
    cjk_normal: Option<FontArc>,
    /// 拉丁 Demi Cond：Frank-Gothic-Demi-Cond（本地原版 FRADMCN.ttf）。
    latin_demi: Option<FontArc>,
    /// 拉丁 Medium Cond：Frank-Gothic-Medium-Cond（本地原版 FRAMDCN.ttf）。
    latin_med: Option<FontArc>,
    /// Roboto-Black（OFL）：数字与拉丁兜底。
    roboto: Option<FontArc>,
    /// D-DAY（本地原版）：纯非中文名的展示字体。
    dday: Option<FontArc>,
    /// 方正楷体（本地原版）：署名。
    kaiti: Option<FontArc>,
    /// 「ab_glyph 默认」：首个成功加载的字体（优先级 cjk_bold > cjk_normal >
    /// roboto > latin_demi > latin_med > dday > kaiti）。
    fallback: Option<FontArc>,
    /// 总部英文名五国原版字体（T77b：`locationEngNameFonts/{Key}.ttf`；缺失 =
    /// None → [`DiyFonts::location_eng_font`] 退思源粗体）。
    eng: [Option<FontArc>; 5],
}

/// 五国键 → ttf 基名（fonts-private 下 `locationEngNameFonts/` 子目录）。
const ENG_FONT_FILES: [&str; 5] = ["Ger", "Eng", "Jap", "Sov", "Usa"];

/// 字族 → 候选文件名（按序探测每个根目录；先私有名后 OFL 名）。
const CANDIDATES: [(&str, &[&str]); 7] = [
    (
        "cjk_bold",
        &["SiYuanHeiTiBold.otf", "SourceHanSansCN-Bold.otf"],
    ),
    ("cjk_normal", &["SiYuanHeiTi-Normal.otf"]),
    ("latin_demi", &["FRADMCN.ttf", "Frank-Gothic-Demi-Cond.ttf"]),
    (
        "latin_med",
        &["FRAMDCN.ttf", "Frank-Gothic-Medium-Cond.ttf"],
    ),
    ("roboto", &["Roboto-Black.ttf"]),
    ("dday", &["D-DAY.ttf"]),
    (
        "kaiti",
        &["FangZhengKaiTiJianTi-1.ttf", "FangZhengKaiTi.ttf"],
    ),
];

impl DiyFonts {
    /// 按 `roots` 顺序探测加载（根内候选文件名按序）。目录不存在=静默跳过。
    pub fn load(roots: &[&Path]) -> DiyFonts {
        let mut f = DiyFonts {
            cjk_bold: None,
            cjk_normal: None,
            latin_demi: None,
            latin_med: None,
            roboto: None,
            dday: None,
            kaiti: None,
            fallback: None,
            eng: [None, None, None, None, None],
        };
        let load = |root: &Path, file: &str| -> Option<FontArc> {
            let bytes = std::fs::read(root.join(file)).ok()?;
            FontArc::try_from_vec(bytes).ok()
        };
        for (key, files) in CANDIDATES {
            let mut hit = None;
            for root in roots {
                for file in files.iter() {
                    if let Some(font) = load(root, file) {
                        hit = Some(font);
                        break;
                    }
                }
                if hit.is_some() {
                    break;
                }
            }
            let font = hit;
            match key {
                "cjk_bold" => f.cjk_bold = font,
                "cjk_normal" => f.cjk_normal = font,
                "latin_demi" => f.latin_demi = font,
                "latin_med" => f.latin_med = font,
                "roboto" => f.roboto = font,
                "dday" => f.dday = font,
                _ => f.kaiti = font,
            }
        }
        f.fallback = f
            .cjk_bold
            .clone()
            .or(f.cjk_normal.clone())
            .or(f.roboto.clone())
            .or(f.latin_demi.clone())
            .or(f.latin_med.clone())
            .or(f.dday.clone())
            .or(f.kaiti.clone());
        // 五国英文名字体：各根下 locationEngNameFonts/{Key}.ttf 逐根探测（T77b
        // 第 0 步 woff2→ttf 落位后命中原版；缺失退 None）。
        for (slot, base) in f.eng.iter_mut().zip(ENG_FONT_FILES) {
            for root in roots {
                if let Some(font) = load(root, &format!("locationEngNameFonts/{base}.ttf")) {
                    *slot = Some(font);
                    break;
                }
            }
        }
        f
    }

    fn pick<'a>(
        &'a self,
        first: Option<&'a FontArc>,
        second: Option<&'a FontArc>,
    ) -> Option<&'a FontArc> {
        first.or(second).or(self.fallback.as_ref())
    }

    /// 中文粗黑（卡名 CJK / 正文加粗 / 词条中文）。
    pub fn cjk_bold(&self) -> Option<&FontArc> {
        self.pick(self.cjk_bold.as_ref(), None)
    }

    /// 中文常规（正文普通段）；缺失退 fallback（不拿粗体顶替常规，观感失真更大）。
    pub fn cjk_normal(&self) -> Option<&FontArc> {
        self.pick(self.cjk_normal.as_ref(), None)
    }

    /// 数字与统计值（费用/行动/攻/防）：Roboto-Black。
    pub fn digits(&self) -> Option<&FontArc> {
        self.pick(self.roboto.as_ref(), None)
    }

    /// 卡名拉丁字族：`dday_name` 且 D-DAY 在 → D-DAY；否则 Frank-Demi → Roboto。
    pub fn name_latin(&self, dday_name: bool) -> Option<&FontArc> {
        if dday_name {
            if let Some(f) = self.dday.as_ref() {
                return Some(f);
            }
        }
        self.pick(self.latin_demi.as_ref(), self.roboto.as_ref())
    }

    /// 正文 ASCII 段：Frank-Medium → Roboto（任务书第 3 条）。
    pub fn text_latin(&self) -> Option<&FontArc> {
        self.pick(self.latin_med.as_ref(), self.roboto.as_ref())
    }

    /// 词条数字/逗号段：Frank-Demi → Roboto（任务书第 6 条）。
    pub fn kw_latin(&self) -> Option<&FontArc> {
        self.pick(self.latin_demi.as_ref(), self.roboto.as_ref())
    }

    /// 署名：方正楷体 → OFL 思源常规（任务书第 7 条，记偏差：非楷体观感）。
    pub fn footer(&self) -> Option<&FontArc> {
        self.pick(self.kaiti.as_ref(), self.cjk_normal.as_ref())
    }

    /// 总部英文名字体（T76，diy-render.js L457 国家映射）：
    /// - 楷体键（法/意/波/芬/澳新/中立 + 映射表未命中）→ 方正楷体 → 思源常规
    ///   （与 [`DiyFonts::footer`] 同链，偏差 D3 同口径）；
    /// - 五国键（德/英/日/苏/美）→ `locationEngNameFonts/{Key}.ttf`（T77b
    ///   woff2→ttf 落位后命中原版）；ttf 缺失退思源粗体（偏差 D9 回退链保留）。
    pub fn location_eng_font(&self, key: EngNameFont) -> Option<&FontArc> {
        match key {
            EngNameFont::Kaiti => self.pick(self.kaiti.as_ref(), self.cjk_normal.as_ref()),
            EngNameFont::Ger
            | EngNameFont::Eng
            | EngNameFont::Jap
            | EngNameFont::Sov
            | EngNameFont::Usa => {
                let slot = match key {
                    EngNameFont::Ger => 0,
                    EngNameFont::Eng => 1,
                    EngNameFont::Jap => 2,
                    EngNameFont::Sov => 3,
                    _ => 4,
                };
                self.pick(self.eng[slot].as_ref(), self.cjk_bold.as_ref())
            }
        }
    }

    /// 五国键是否命中原版 ttf（缺 ttf = false，回退思源粗体；楷体键恒 false）。
    /// 测试 / 诊断用。
    pub fn location_eng_native(&self, key: EngNameFont) -> bool {
        let slot = match key {
            EngNameFont::Ger => 0,
            EngNameFont::Eng => 1,
            EngNameFont::Jap => 2,
            EngNameFont::Sov => 3,
            EngNameFont::Usa => 4,
            EngNameFont::Kaiti => return false,
        };
        self.eng[slot].is_some()
    }
}

/// 总部英文名的五国展示字体 + 楷体兜底（diy-render.js L457 映射表；
/// woff2 仅指名字体文件，解码退化见 [`DiyFonts::location_eng_font`]）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EngNameFont {
    /// 01德国 → Ger.woff2。
    Ger,
    /// 02英国 → Eng.woff2。
    Eng,
    /// 03日本 → Jap.woff2。
    Jap,
    /// 04苏联 → Sov.woff2。
    Sov,
    /// 05美国 → Usa.woff2。
    Usa,
    /// 其余国家 → FangZhengKaiTi（OFL 环境退思源常规）。
    Kaiti,
}

/// em 字号 → ab_glyph `PxScale`（T45 `em_scale` 同口径：PxScale 是字高，
/// canvas px 是 em）。
pub fn em_scale(font: &FontArc, em_px: f32) -> PxScale {
    let height = font.height_unscaled();
    let upem = font.units_per_em().unwrap_or(height);
    PxScale::from(em_px * height / upem)
}

/// 卡面文字和数字的纵向锚点。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Baseline {
    /// 费用、攻防和总部耐久，按数字 0 顶缘对齐，同字号数字共用基线。
    DigitTop,
    /// `top`：y = em 方框顶（正文/词条/署名/指令卡名）。
    Top,
    /// `middle`：y = em 方框竖直中点（单位卡名）。
    Middle,
}

impl Baseline {
    /// 该基线下 `fillText(x, y)` 对应的书写基线 y（按字形字体的度量浮动）。
    pub fn baseline_y(self, font: &FontArc, size: f32, y: f32) -> f32 {
        let scaled = font.as_scaled(em_scale(font, size));
        match self {
            Baseline::DigitTop => {
                let zero = scaled.scaled_glyph('0');
                let top = font
                    .outline_glyph(zero)
                    .map_or(scaled.ascent(), |g| -g.px_bounds().min.y);
                y + top
            }
            // 字体行高包含上下留白。与 Middle 共用中心，避免将留白压到下方。
            Baseline::Top => y + (size + scaled.ascent() + scaled.descent()) / 2.0,
            Baseline::Middle => y + (scaled.ascent() + scaled.descent()) / 2.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OFL 根（仓库内 data/diy-assets/fonts）。
    fn ofl_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/diy-assets/fonts")
    }

    #[test]
    fn ofl_root_resolves_three_families_and_fallback() {
        let f = DiyFonts::load(&[ofl_root().as_path()]);
        // OFL 只有三份：思源 Bold/Normal + Roboto
        assert!(f.cjk_bold.is_some(), "OFL 思源粗体应命中");
        assert!(f.cjk_normal.is_some(), "OFL 思源常规应命中");
        assert!(f.roboto.is_some(), "OFL Roboto-Black 应命中");
        // 商业字族缺失 → 链式回退到 Roboto/fallback
        assert!(f.latin_demi.is_none());
        assert!(f.text_latin().is_some(), "Frank 缺失退 Roboto");
        assert!(f.kw_latin().is_some());
        assert!(f.name_latin(true).is_some(), "D-DAY 缺失退 Frank→Roboto");
        assert!(f.digits().is_some());
        assert!(f.footer().is_some(), "楷体缺失退 OFL 思源常规");
        // fallback = cjk_bold（首个成功加载者）
        let fb = f.fallback.clone().expect("至少一份字体");
        let bold = f.cjk_bold().expect("粗体在");
        assert_eq!(
            bold.height_unscaled(),
            fb.height_unscaled(),
            "fallback 应就是 cjk_bold 同一份字体"
        );
    }

    #[test]
    fn missing_root_means_no_fonts() {
        let f = DiyFonts::load(&[Path::new("不存在的字体目录占位")]);
        assert!(f.cjk_bold.is_none());
        assert!(f.fallback.is_none());
        assert!(f.digits().is_none(), "一份字体都没有 → None（文字层跳过）");
    }

    /// T76：总部英文名字体链——OFL 根下楷体键退思源常规（D3 同口径）；
    /// 五国键按 ttf 在否分流：fonts-private `locationEngNameFonts/` 有 ttf（T77b
    /// 第 0 步落位，仅本地）→ 断言命中原版；无（公开仓）→ 退思源粗体（D9 链）。
    #[test]
    fn location_eng_font_falls_back_per_key() {
        let f = DiyFonts::load(&[ofl_root().as_path()]);
        let kaiti = f
            .location_eng_font(EngNameFont::Kaiti)
            .expect("楷体退思源常规");
        let normal = f.cjk_normal().expect("OFL 思源常规在");
        assert_eq!(kaiti.height_unscaled(), normal.height_unscaled());
        for key in [
            EngNameFont::Ger,
            EngNameFont::Eng,
            EngNameFont::Jap,
            EngNameFont::Sov,
            EngNameFont::Usa,
        ] {
            assert!(f.location_eng_font(key).is_some());
            assert!(!f.location_eng_native(key), "仅 OFL 根不应命中原版 ttf");
        }
        // 本地私有字体在（五国 ttf 已落位）→ 双根加载命中原版。
        let private = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/diy-assets/fonts-private");
        if private.join("locationEngNameFonts").exists() {
            let fp = DiyFonts::load(&[private.as_path(), ofl_root().as_path()]);
            for key in [
                EngNameFont::Ger,
                EngNameFont::Eng,
                EngNameFont::Jap,
                EngNameFont::Sov,
                EngNameFont::Usa,
            ] {
                assert!(
                    fp.location_eng_native(key),
                    "fonts-private 五国 ttf 应命中:{key:?}"
                );
                assert!(fp.location_eng_font(key).is_some());
            }
            assert!(
                !fp.location_eng_native(EngNameFont::Kaiti),
                "楷体键不走五国槽位"
            );
        }
    }

    #[test]
    fn baseline_math_matches_canvas_em_box() {
        let f = DiyFonts::load(&[ofl_root().as_path()]);
        let font = f.roboto.as_ref().expect("Roboto 在");
        let scaled = font.as_scaled(em_scale(font, 100.0));
        // 同一 em 方框，从顶边和中心计算出的基线应重合。
        let top = Baseline::Top.baseline_y(font, 100.0, 1000.0);
        assert!((top - Baseline::Middle.baseline_y(font, 100.0, 1050.0)).abs() < 1e-4);
        let digit = Baseline::DigitTop.baseline_y(font, 100.0, 1000.0);
        assert!((1070.0..1075.0).contains(&digit));
        // middle：基线 = y + (ascent+descent)/2，descent 为负 → 在 y 下方半高以内
        let mid = Baseline::Middle.baseline_y(font, 100.0, 1000.0);
        assert!(mid > 1000.0 && mid < 1000.0 + scaled.ascent());
    }
}
