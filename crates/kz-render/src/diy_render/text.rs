//! DIY 卡面文字引擎（T75）：旧库 `frontend/js/pages/diy-render.js` L40-220 的
//! 规则逐条复刻——逐字混排、原版关键词加粗、`#` 标记、856 折行、词条数字分流。
//!
//! 口径出处（行号 = diy-render.js）：
//! 1. 逐字分流（L104-114 drawMixed）：ASCII 拉丁/半角符号 → 拉丁字族，其余 →
//!    中文粗黑；拉丁基线可下移（`nameLatinOffset` 缺省 0 / `textLatinOffset`
//!    缺省 4 + symbolHeight——§6.2 所述「拉丁基线比中文低」在旧库即这两个
//!    可调字段，不是 0.6×字号的硬补偿，偏差清单有记）。
//! 2. 关键词表（L58-60 KEYWORDS，26 条）逐词转抄：正文命中自动切粗体；
//!    `#` 成对出现切换粗体（仅 `textCustom` 开时，L133）。
//! 3. 折行（L157-174 wrapMarkup）：按字符累计测宽，max 856；保留样式分段；
//!    末行居中、非末行左对齐 x=72（L196）；行距 = size+10（L191）。
//! 4. 词条（L201-219）：join(", ") 后按 `(\d+|,)` 分段，数字/逗号段用
//!    Frank-Demi 且绘制偏移 (+2,+5)，中文思源粗黑；整段按画布宽居中。
//!
//! kerning 口径：canvas 逐字 `fillText` 无跨字 kerning（混排/正文/署名）；
//! 整串 `fillText`（数值、词条分段）有——分别用关闭/开启 kerning 的两套测宽。

use ab_glyph::{Font, FontArc, ScaleFont};

use super::composite::Canvas;
use super::consts::{KW_NUM_DX, KW_NUM_DY, KW_SIZE, TEXT_LEFT_X, TEXT_LINE_GAP, TEXT_WRAP_MAX};
use super::fonts::{em_scale, Baseline, DiyFonts};
use super::CANVAS_W;

// ===== 字符分流 =====

/// ASCII 拉丁/半角符号类（L52 `ASCII_LATIN` = L55 `TEXT_LATIN`，两个正则同集）：
/// `[a-zA-Z\d!@#$%^&*()_+\-=\[\]{};':"\\|,.<>/?]`。空格与全角字符不在内。
pub fn is_ascii_latin(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '!' | '@'
                | '#'
                | '$'
                | '%'
                | '^'
                | '&'
                | '*'
                | '('
                | ')'
                | '_'
                | '+'
                | '-'
                | '='
                | '['
                | ']'
                | '{'
                | '}'
                | ';'
                | '\''
                | '"'
                | '\\'
                | '|'
                | ','
                | '.'
                | '<'
                | '>'
                | '/'
                | '?'
        )
}

/// 是否含中文字符（L56 `CJK_RE = /[\u4e00-\u9fff]/`）。
pub fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// 原版正文关键词表（L58-60 逐词转抄，**26 条**；任务书写「25 词」系笔误，
/// 以源码为准）。命中即整词切中文粗体。
pub const KEYWORDS: [&str; 26] = [
    "部署：",
    "闪击",
    "烟幕",
    "守护",
    "山地",
    "伏击",
    "老兵",
    "动员",
    "情报",
    "重甲",
    "流亡",
    "收缴",
    "奋战",
    "冲击",
    "隐蔽",
    "钳击",
    "亡计",
    "揭示",
    "压制",
    "撤退",
    "抑制",
    "抉择",
    "转换",
    "抽取",
    "溃军",
    "生产",
];

// ===== 样式分段 =====

/// 正文样式（L150-153 三类）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunStyle {
    /// 粗体中文（关键词命中 / `#` 段 / 加粗）。
    Bold,
    /// ASCII 符号 → Frank-Medium 侧。
    Latin,
    /// 普通中文 → 思源 Normal。
    Normal,
}

/// 带样式的字符。
pub struct RunChar {
    pub ch: char,
    pub style: RunStyle,
}

/// 正文标记（L127-145 markupStyles）：`#` 成对切换粗体（`custom` 开才生效），
/// 关键词命中整词切粗体，其余按字符分流。
pub fn markup_styles(text: &str, custom: bool) -> Vec<RunChar> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut bold = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '#' && custom {
            bold = !bold;
            i += 1;
            continue;
        }
        if bold {
            out.push(RunChar {
                ch,
                style: RunStyle::Bold,
            });
            i += 1;
            continue;
        }
        let rest: String = chars[i..].iter().collect();
        let kw = KEYWORDS
            .iter()
            .find(|kw| rest.starts_with(**kw))
            .map(|kw| kw.chars().count())
            .unwrap_or(0);
        if kw > 0 {
            for kw_ch in &chars[i..i + kw] {
                out.push(RunChar {
                    ch: *kw_ch,
                    style: RunStyle::Bold,
                });
            }
            i += kw;
            continue;
        }
        out.push(RunChar {
            ch,
            style: if is_ascii_latin(ch) {
                RunStyle::Latin
            } else {
                RunStyle::Normal
            },
        });
        i += 1;
    }
    out
}

// ===== 测宽与绘制 =====

/// 单字符 advance（无 kerning；canvas 逐字 measureText 口径）。
fn adv_of(font: &FontArc, size: f32, ch: char) -> f32 {
    let scaled = font.as_scaled(em_scale(font, size));
    scaled.h_advance(font.glyph_id(ch))
}

/// 逐字混排测宽（L116-124 measureMixed）：无 kerning。
pub fn mixed_width(text: &str, size: f32, latin: Option<&FontArc>, cjk: Option<&FontArc>) -> f32 {
    let mut w = 0.0;
    for ch in text.chars() {
        let font = if is_ascii_latin(ch) { latin } else { cjk };
        if let Some(f) = font {
            w += adv_of(f, size, ch);
        }
    }
    w
}

/// 单字族逐字测宽（无 kerning；T76 总部 HP 的逐字符 measureText 口径——
/// canvas 对 HP 是逐字符 `measureText` 求和，与混排不同：全部字符同字体）。
pub fn single_font_width(text: &str, size: f32, font: Option<&FontArc>) -> f32 {
    let Some(f) = font else { return 0.0 };
    text.chars().map(|ch| adv_of(f, size, ch)).sum()
}

/// 逐字混排绘制（L104-114 drawMixed）：基线按各字形字体度量浮动；拉丁基线可
/// 下移 `latin_dy`。返回结束 x。
// 参数表与 canvas drawMixed 一一对应（canvas/字体/双字族/基线/偏移），打包成
// struct 只会把对应关系打散——T45 round_rect_outline 同款理由。
#[allow(clippy::too_many_arguments)]
pub fn draw_mixed(
    canvas: &mut Canvas,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    baseline: Baseline,
    latin_dy: f32,
    latin: Option<&FontArc>,
    cjk: Option<&FontArc>,
    color: [u8; 3],
) -> f32 {
    let mut caret = x;
    for ch in text.chars() {
        let latin_ch = is_ascii_latin(ch);
        let font = if latin_ch { latin } else { cjk };
        if let Some(f) = font {
            let by = baseline.baseline_y(f, size, y + if latin_ch { latin_dy } else { 0.0 });
            draw_glyph(canvas, f, size, ch, caret, by, color);
            caret += adv_of(f, size, ch);
        }
    }
    caret
}

/// 单字形光栅化进预乘画布（覆盖度 → blend_solid）。
fn draw_glyph(
    canvas: &mut Canvas,
    font: &FontArc,
    size: f32,
    ch: char,
    x: f32,
    baseline: f32,
    color: [u8; 3],
) {
    let scale = em_scale(font, size);
    let id = font.as_scaled(scale).glyph_id(ch);
    draw_glyph_at(canvas, font, scale, id, x, baseline, color);
}

fn draw_glyph_at(
    canvas: &mut Canvas,
    font: &FontArc,
    scale: ab_glyph::PxScale,
    id: ab_glyph::GlyphId,
    x: f32,
    baseline: f32,
    color: [u8; 3],
) {
    let glyph = id.with_scale_and_position(scale, ab_glyph::point(x, baseline));
    if let Some(outlined) = font.outline_glyph(glyph) {
        let bounds = outlined.px_bounds();
        outlined.draw(|gx, gy, cov| {
            let a = (cov * 255.0) as u8;
            if a > 0 {
                canvas.blend_solid(
                    bounds.min.x as i64 + gx as i64,
                    bounds.min.y as i64 + gy as i64,
                    color,
                    a,
                );
            }
        });
    }
}

/// 整串绘制（canvas `fillText(整串)` 同义：含跨字 kerning）。返回结束 x。
// 参数表 = canvas fillText(font/文本/x/y/baseline/fill) 的直译，理由同 draw_mixed。
#[allow(clippy::too_many_arguments)]
pub fn draw_string(
    canvas: &mut Canvas,
    font: Option<&FontArc>,
    size: f32,
    text: &str,
    x: f32,
    y: f32,
    baseline: Baseline,
    color: [u8; 3],
) -> f32 {
    let Some(font) = font else { return x };
    let by = baseline.baseline_y(font, size, y);
    let scale = em_scale(font, size);
    let scaled = font.as_scaled(scale);
    let mut caret = x;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        let mut adv = scaled.h_advance(id);
        if let Some(p) = prev {
            adv += scaled.kern(p, id);
        }

        draw_glyph_at(canvas, font, scale, id, caret, by, color);
        caret += adv;
        prev = Some(id);
    }
    caret
}

/// 整串测宽（含 kerning；canvas measureText(整串) 口径）。
fn string_width(font: &FontArc, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(em_scale(font, size));
    let mut w = 0.0;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        let mut adv = scaled.h_advance(id);
        if let Some(p) = prev {
            adv += scaled.kern(p, id);
        }
        w += adv;
        prev = Some(id);
    }
    w
}

/// 样式行测宽（L147-154 lineWidth；三类各归其字体，无 kerning）。
fn styled_line_width(chars: &[RunChar], size: f32, fonts: &DiyFonts) -> f32 {
    let mut w = 0.0;
    for c in chars {
        let font = match c.style {
            RunStyle::Latin => fonts.text_latin(),
            RunStyle::Bold => fonts.cjk_bold(),
            RunStyle::Normal => fonts.cjk_normal(),
        };
        if let Some(f) = font {
            w += adv_of(f, size, c.ch);
        }
    }
    w
}

/// 样式行绘制（L176-185 drawLine）：textBaseline=top，Latin 段基线下移
/// `latin_dy`。返回结束 x。参数表与 canvas drawLine 直译对应，理由同 draw_mixed。
#[allow(clippy::too_many_arguments)]
fn draw_styled_line(
    canvas: &mut Canvas,
    chars: &[RunChar],
    x: f32,
    y: f32,
    size: f32,
    latin_dy: f32,
    fonts: &DiyFonts,
    color: [u8; 3],
) -> f32 {
    let mut caret = x;
    for c in chars {
        let font = match c.style {
            RunStyle::Latin => fonts.text_latin(),
            RunStyle::Bold => fonts.cjk_bold(),
            RunStyle::Normal => fonts.cjk_normal(),
        };
        if let Some(f) = font {
            let dy = if c.style == RunStyle::Latin {
                latin_dy
            } else {
                0.0
            };
            draw_glyph(
                canvas,
                f,
                size,
                c.ch,
                caret,
                Baseline::Top.baseline_y(f, size, y + dy),
                color,
            );
            caret += adv_of(f, size, c.ch);
        }
    }
    caret
}

/// 856 折行（L157-174 wrapMarkup）：`\n` 分段；逐字符累计测宽超限即断行，
/// 样式随字符保留（宽度 = 各字符 advance 之和、无 kerning，与逐字符 lineWidth
/// 逐位等价——增量累计是同一算式的流水化）。
pub fn wrap_markup(text: &str, size: f32, custom: bool, fonts: &DiyFonts) -> Vec<Vec<RunChar>> {
    let mut lines: Vec<Vec<RunChar>> = Vec::new();
    for para in text.split('\n') {
        let chars = markup_styles(para, custom);
        let mut cur: Vec<RunChar> = Vec::new();
        let mut cur_w = 0.0;
        for c in chars {
            let font = match c.style {
                RunStyle::Latin => fonts.text_latin(),
                RunStyle::Bold => fonts.cjk_bold(),
                RunStyle::Normal => fonts.cjk_normal(),
            };
            let adv = font.map(|f| adv_of(f, size, c.ch)).unwrap_or(0.0);
            if cur_w + adv > TEXT_WRAP_MAX && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            cur_w += adv;
            cur.push(c);
        }
        lines.push(cur);
    }
    lines
}

/// 正文块（L188-199 drawText）：非末行左对齐 x=72，末行整幅居中；
/// 行距 = size + [`TEXT_LINE_GAP`]。参数表与 canvas drawText(opts) 直译对应，
/// 理由同 draw_mixed。
#[allow(clippy::too_many_arguments)]
pub fn draw_text_block(
    canvas: &mut Canvas,
    text: &str,
    y_first: f32,
    size: f32,
    custom: bool,
    latin_dy: f32,
    fonts: &DiyFonts,
    color: [u8; 3],
) {
    draw_text_block_leading(
        canvas,
        text,
        y_first,
        size,
        custom,
        latin_dy,
        fonts,
        color,
        size + TEXT_LINE_GAP,
    );
}

/// 固定行距变体（T76：总部 L491 / 闪卡 L583 均 `lineH: 70` 恒定，不随字号）。
#[allow(clippy::too_many_arguments)]
pub fn draw_text_block_leading(
    canvas: &mut Canvas,
    text: &str,
    y_first: f32,
    size: f32,
    custom: bool,
    latin_dy: f32,
    fonts: &DiyFonts,
    color: [u8; 3],
    line_h: f32,
) {
    if text.is_empty() {
        return;
    }
    let lines = wrap_markup(text, size, custom, fonts);
    let last = lines.len().saturating_sub(1);
    for (i, chars) in lines.iter().enumerate() {
        let y = y_first + i as f32 * line_h;
        let w = styled_line_width(chars, size, fonts);
        let x = if i == last {
            (CANVAS_W as f32 - w) / 2.0
        } else {
            TEXT_LEFT_X as f32
        };
        draw_styled_line(canvas, chars, x, y, size, latin_dy, fonts, color);
    }
}

/// 词条按 `(\d+|,)` 分段（L204）：数字串与单个逗号各自成段且 `is_num=true`。
fn split_num_parts(text: &str) -> Vec<(String, bool)> {
    let mut parts: Vec<(String, bool)> = Vec::new();
    let mut cur = String::new();
    let mut cur_num = false;
    let flush = |parts: &mut Vec<(String, bool)>, cur: &mut String, num: &mut bool| {
        if !cur.is_empty() {
            parts.push((std::mem::take(cur), *num));
        }
        *num = false;
    };
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !cur_num && !cur.is_empty() {
                flush(&mut parts, &mut cur, &mut cur_num);
            }
            cur_num = true;
            cur.push(ch);
        } else if ch == ',' {
            flush(&mut parts, &mut cur, &mut cur_num);
            parts.push((",".to_owned(), true));
        } else {
            if cur_num {
                flush(&mut parts, &mut cur, &mut cur_num);
            }
            cur.push(ch);
        }
    }
    flush(&mut parts, &mut cur, &mut cur_num);
    parts
}

/// 词条行（L201-219 drawKeywords）：整段按画布宽居中；数字/逗号段 Frank-Demi
/// 且偏移 (+2,+5)，其余思源粗黑；textBaseline=top，latin_dy=0。
pub fn draw_keywords_line(
    canvas: &mut Canvas,
    keywords: &[String],
    y: f32,
    fonts: &DiyFonts,
    color: [u8; 3],
) {
    if keywords.is_empty() {
        return;
    }
    let size = KW_SIZE;
    let text = keywords.join(", ");
    let parts = split_num_parts(&text);
    let total: f32 = parts
        .iter()
        .map(|(p, is_num)| {
            let font = if *is_num {
                fonts.kw_latin()
            } else {
                fonts.cjk_bold()
            };
            font.map(|f| string_width(f, size, p)).unwrap_or(0.0)
        })
        .sum();
    let mut x = (CANVAS_W as f32 - total) / 2.0;
    for (p, is_num) in parts {
        let font = if is_num {
            fonts.kw_latin()
        } else {
            fonts.cjk_bold()
        };
        let Some(f) = font else { continue };
        let (dx, dy) = if is_num {
            (KW_NUM_DX, KW_NUM_DY)
        } else {
            (0.0, 0.0)
        };
        draw_part(canvas, f, size, &p, x + dx, y + dy, color);
        x += string_width(f, size, &p);
    }
}

/// 分段绘制（整串口径，含 kerning），textBaseline=top。
fn draw_part(
    canvas: &mut Canvas,
    font: &FontArc,
    size: f32,
    text: &str,
    x: f32,
    y: f32,
    color: [u8; 3],
) {
    let scale = em_scale(font, size);
    let scaled = font.as_scaled(scale);
    let mut caret = x;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        let mut adv = scaled.h_advance(id);
        if let Some(p) = prev {
            adv += scaled.kern(p, id);
        }
        draw_glyph_at(
            canvas,
            font,
            scale,
            id,
            caret,
            Baseline::Top.baseline_y(font, size, y),
            color,
        );
        caret += adv;
        prev = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ofl_fonts() -> DiyFonts {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/diy-assets/fonts");
        DiyFonts::load(&[root.as_path()])
    }

    #[test]
    fn keyword_table_transcribed_from_source() {
        assert_eq!(KEYWORDS.len(), 26, "旧版 diy-render.js L58-60 实读 26 条");
        assert_eq!(KEYWORDS[0], "部署：");
        assert_eq!(KEYWORDS[9], "重甲");
        assert_eq!(KEYWORDS[25], "生产");
    }

    #[test]
    fn ascii_latin_class_matches_source_regex() {
        for ch in [
            'a', 'Z', '0', '9', '!', '@', '#', '$', '%', '^', '&', '*', '(', ')', '_', '+', '-',
            '=', '[', ']', '{', '}', ';', '\'', '"', '\\', '|', ',', '.', '<', '>', '/', '?',
        ] {
            assert!(is_ascii_latin(ch), "{ch} 应为拉丁类");
        }
        for ch in [' ', '。', '中', '　', '，', '：', 'é'] {
            assert!(!is_ascii_latin(ch), "{ch} 不应为拉丁类");
        }
    }

    #[test]
    fn cjk_detection_gates_dday() {
        assert!(has_cjk("步兵"));
        assert!(has_cjk("混合A1连"));
        assert!(!has_cjk("Airborne!"));
        assert!(!has_cjk(""));
    }

    #[test]
    fn markup_bold_rules() {
        // # 成对切换（custom 开）
        let runs = markup_styles("甲#乙#丙", true);
        let styles: Vec<RunStyle> = runs.iter().map(|c| c.style).collect();
        assert_eq!(
            styles,
            vec![RunStyle::Normal, RunStyle::Bold, RunStyle::Normal]
        );
        // custom 关：# 是普通 ASCII → Latin
        let runs = markup_styles("甲#乙", false);
        assert_eq!(runs[1].style, RunStyle::Latin);
        // 关键词整词加粗
        let runs = markup_styles("闪击先手", false);
        assert_eq!(runs[0].style, RunStyle::Bold);
        assert_eq!(runs[1].style, RunStyle::Bold);
        assert_eq!(runs[2].style, RunStyle::Normal);
        // 「部署：」含全角冒号整词命中
        let runs = markup_styles("部署：先手", false);
        assert!(runs.iter().take(3).all(|c| c.style == RunStyle::Bold));
        assert_eq!(runs[3].style, RunStyle::Normal);
    }

    #[test]
    fn wrap_breaks_at_856() {
        let fonts = ofl_fonts();
        // 思源 CJK advance = 1em：先校准 62px 单字 ≈62（em_scale 口径自检）
        let f = fonts.cjk_bold().expect("OFL 思源粗体在");
        let adv = adv_of(f, 62.0, '一');
        assert!(
            (adv - 62.0).abs() < 1.0,
            "CJK advance 应≈em（实测 {adv}），em_scale 口径失效"
        );
        // 13×62=806 ≤ 856 < 14×62=868 → 20 字折成 13+7
        let lines = wrap_markup(&"一".repeat(20), 62.0, false, &fonts);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 13);
        assert_eq!(lines[1].len(), 7);
        // \n 分段各自折行
        let lines = wrap_markup("一二三\n四五", 62.0, false, &fonts);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 3);
        assert_eq!(lines[1].len(), 2);
    }

    #[test]
    fn num_parts_split_like_capture_regex() {
        let parts = split_num_parts("2次,抽3张");
        assert_eq!(
            parts,
            vec![
                ("2".to_owned(), true),
                ("次".to_owned(), false),
                (",".to_owned(), true),
                ("抽".to_owned(), false),
                ("3".to_owned(), true),
                ("张".to_owned(), false)
            ]
        );
        let parts = split_num_parts("12,34");
        assert_eq!(
            parts,
            vec![
                ("12".to_owned(), true),
                (",".to_owned(), true),
                ("34".to_owned(), true)
            ]
        );
        let parts = split_num_parts("闪击");
        assert_eq!(parts, vec![("闪击".to_owned(), false)]);
        let parts = split_num_parts("");
        assert!(parts.is_empty());
    }

    #[test]
    fn text_layer_draws_visible_pixels() {
        let fonts = ofl_fonts();
        let mut canvas = Canvas::new(CANVAS_W, super::super::CANVAS_H);
        let ink = [78, 78, 78];
        // 逐字混排（中文+英文）
        draw_mixed(
            &mut canvas,
            "空降A1连",
            100.0,
            105.0,
            72.0,
            Baseline::Middle,
            0.0,
            fonts.name_latin(false),
            fonts.cjk_bold(),
            ink,
        );
        // 正文块（关键词 + # 标记 + 数字）
        draw_text_block(
            &mut canvas,
            "闪击。#加粗#你的单位部署：时，抽 2 张牌。",
            1180.0,
            62.0,
            true,
            4.0,
            &fonts,
            ink,
        );
        // 词条行（数字偏移路径）
        draw_keywords_line(
            &mut canvas,
            &["闪击".to_owned(), "部署 2".to_owned()],
            1114.0,
            &fonts,
            ink,
        );
        let img = canvas.to_rgba8();
        let inked = img.pixels().filter(|p| p[3] > 0 && p[0] < 120).count();
        assert!(inked > 200, "文字层应产出可见像素（实测 {inked}）");
    }
}
