//! `%%` 卡组码与文本卡表编解码（T41/T42；口径决策 #95）。
//!
//! 事实源 = 旧库 `03_系统/转录/scripts/kards_code.py`；往返基准 =
//! `资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt`（2026-12-14 实测：39 张 / 802 字节；决策 #100 迁出 data/）。
//!
//! - **卡组码**：`%%{主国}{盟国}|{1张区};{2张区};{3张区};{4张区}`，国码 `1–9` / `a`，
//!   每卡 2 字符导入码；张数 4 的倍数落第 4 区；HQ 不写入码。区内按导入码
//!   **大小写不敏感**字典序（实测实样 `8i` 在 `8O` 前，纯 ASCII 序会反）——
//!   实样即此序，故「解析 → 生成」逐字节一致。
//! - **文本卡表**：首行卡组名（#95①），`Major power:` / `Ally:` / `HQ:` 三行，空行，
//!   分段 `<English>:`, 每行 `Nx (CK) 卡名`，空行，末行卡组码。有中立卡时补
//!   `Neutral:` 段（解析侧与旧版 parse_text 均认，B6b-1 任务 2）；卡组码编不出 =
//!   整体报错（B6b-1 任务 1）。解析**保留文本顺序**，真实导出由调用方按清单排序
//!   传入（#95①：解码保序、导出交给界面排序）。
//! - `|DIY|` 段由本层切开后原样返回（T80 / M9 解析），本层不认 DIY 卡码。

use std::fmt;

use crate::index::OfficialData;
use crate::model::Nation;

/// DIY 段分隔符（旧库 `decks.py::DIY_SEG`）。
pub const DIY_SEG: &str = "|DIY|";
/// DIY 段内码分隔符（T80 拍板：逗号；每码一份，重复 N 次 = N 张——与官方段
/// 重复两位码同语义）。
pub const DIY_CODE_SEP: char = ',';

// ===== 国家码（码 1–9/a；中立无码，不写入卡组码）=====

/// 国家 → 卡组码国码；中立 = None。
pub fn nation_code(n: Nation) -> Option<char> {
    Some(match n {
        Nation::Germany => '1',
        Nation::UnitedKingdom => '2',
        Nation::Japan => '3',
        Nation::SovietUnion => '4',
        Nation::UnitedStates => '5',
        Nation::France => '6',
        Nation::Italy => '7',
        Nation::Poland => '8',
        Nation::Finland => '9',
        Nation::Anzac => 'a',
        Nation::Neutral => return None,
    })
}

/// 国码 → 国家（大小写不敏感，`A` 同 `a`）。
pub fn nation_from_code(c: char) -> Option<Nation> {
    Some(match c.to_ascii_lowercase() {
        '1' => Nation::Germany,
        '2' => Nation::UnitedKingdom,
        '3' => Nation::Japan,
        '4' => Nation::SovietUnion,
        '5' => Nation::UnitedStates,
        '6' => Nation::France,
        '7' => Nation::Italy,
        '8' => Nation::Poland,
        '9' => Nation::Finland,
        'a' => Nation::Anzac,
        _ => return None,
    })
}

/// 国家 → 文本卡表分段用的英文名（旧库 `NATION_EN` 反向表）。
pub fn nation_en(n: Nation) -> &'static str {
    match n {
        Nation::Germany => "Germany",
        Nation::UnitedKingdom => "Britain",
        Nation::Japan => "Japan",
        Nation::SovietUnion => "Soviet",
        Nation::UnitedStates => "USA",
        Nation::France => "France",
        Nation::Italy => "Italy",
        Nation::Poland => "Poland",
        Nation::Finland => "Finland",
        Nation::Anzac => "Anzac",
        Nation::Neutral => "Neutral",
    }
}

/// 文本卡表英文名 → 国家。
pub fn nation_from_en(s: &str) -> Option<Nation> {
    let s = s.trim();
    [
        Nation::Germany,
        Nation::UnitedKingdom,
        Nation::Japan,
        Nation::SovietUnion,
        Nation::UnitedStates,
        Nation::France,
        Nation::Italy,
        Nation::Poland,
        Nation::Finland,
        Nation::Anzac,
        Nation::Neutral,
    ]
    .into_iter()
    .find(|&n| nation_en(n).eq_ignore_ascii_case(s))
}

// ===== 错误 =====

/// 卡组码错误（位置 = 区序号 1–4 + 区内第几个码，均 1 起算）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeError {
    /// 没找到 `%%` 开头的卡组码。
    MissingCode,
    /// 国码不认识（不是 `1–9` / `a`）。
    BadNationCode { ch: char },
    /// 国家没有卡组码（中立）。
    MissingNationCode,
    /// 某区长度为奇数（卡码必须 2 字符成对）。
    OddRegion { region: usize, len: usize },
    /// 段数超过 4。
    TooManyRegions { count: usize },
    /// 导入码不在官方数据里。
    UnknownCard {
        code: String,
        region: usize,
        index: usize,
    },
    /// 导入码对应不可构筑卡（老兵 / 衍生物）。
    Unbuildable { code: String },
    /// 生成时卡 id 不在官方数据里。
    UnknownCardId { id: String },
    /// 生成时卡的导入码为空或不是 2 字符。
    BadImportCode { id: String },
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCode => write!(f, "未找到 %% 卡组代码"),
            Self::BadNationCode { ch } => write!(f, "国码「{ch}」不认识（应为 1–9 或 a）"),
            Self::MissingNationCode => write!(f, "中立不能作为主国/盟国生成卡组码"),
            Self::OddRegion { region, len } => {
                write!(f, "第 {region} 区长度不是偶数（{len} 个字符）")
            }
            Self::TooManyRegions { count } => write!(f, "卡组码有 {count} 个区（最多 4 个）"),
            Self::UnknownCard {
                code,
                region,
                index,
            } => write!(f, "第 {region} 区第 {index} 个码「{code}」未知"),
            Self::Unbuildable { code } => write!(f, "导入码「{code}」不可构筑"),
            Self::UnknownCardId { id } => write!(f, "卡「{id}」不在官方数据里"),
            Self::BadImportCode { id } => write!(f, "卡「{id}」缺 2 字符导入码"),
        }
    }
}

/// 文本卡表错误（行号均 1 起算）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    /// 这一行既不是表头 / 分段 / 卡行，也不是卡组码。
    BadLine { line: usize, content: String },
    /// 卡名 + 费用 + 分段国家匹配不到唯一一张卡。
    UnknownCard { line: usize, name: String, cost: u8 },
    /// `HQ:` 后面的总部名不在总部表里。
    UnknownHq { line: usize, name: String },
    /// 分段名 / `Major power:` 后面的国家名不认识。
    UnknownNation { line: usize, value: String },
    /// 文本里的卡组码本身有错（位置见 `CodeError`）。
    BadCode { line: usize, detail: String },
    /// 表头缺主国或盟国。
    MissingNation,
    /// 主国与盟国相同。
    SameNation,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLine { line, content } => write!(f, "第 {line} 行无法解析：{content}"),
            Self::UnknownCard { line, name, cost } => {
                write!(f, "第 {line} 行无法匹配卡：{name}（{cost}K）")
            }
            Self::UnknownHq { line, name } => write!(f, "第 {line} 行未知 HQ：{name}"),
            Self::UnknownNation { line, value } => {
                write!(f, "第 {line} 行未知国家：{value}")
            }
            Self::BadCode { line, detail } => write!(f, "第 {line} 行卡组码有错：{detail}"),
            Self::MissingNation => write!(f, "缺少主国或盟国信息"),
            Self::SameNation => write!(f, "主国与盟国相同"),
        }
    }
}

// ===== 卡组码解析 / 生成 =====

/// 卡组码解析结果：主/盟国可能缺（错误里会报），卡表 = 区内码序 + 区序。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedCode {
    pub main_nation: Option<Nation>,
    pub ally_nation: Option<Nation>,
    /// (卡 id, 张数)；同一张卡多区出现按首次出现序累加。
    pub cards: Vec<(String, u8)>,
    pub errors: Vec<CodeError>,
    /// `|DIY|` 之后的内容（原样，T80 解析）。
    pub diy_segment: Option<String>,
    /// `|DIY|` 段的 (码, 张数)（首见序累加；T80；库外码 = 缺卡条目，不进官方卡表）。
    pub diy_cards: Vec<(String, u8)>,
}

/// 解析 `|DIY|` 段内容（T80）：逗号切分、去首尾空白、丢空项、保序。
/// 重复码不在这里合并——张数语义交给 [`diy_code_counts`]（解析侧）或原样保留。
pub fn parse_diy_segment(seg: &str) -> Vec<String> {
    seg.split(DIY_CODE_SEP)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// DIY 码列表 → (码, 张数)（首见序累加；与官方段「同卡多区首见序累加」同口径）。
pub fn diy_code_counts(codes: &[String]) -> Vec<(String, u8)> {
    let mut out: Vec<(String, u8)> = Vec::new();
    for code in codes {
        if let Some(e) = out.iter_mut().find(|(k, _)| k == code) {
            e.1 = e.1.saturating_add(1);
        } else {
            out.push((code.clone(), 1));
        }
    }
    out
}

/// 解析卡组码（可夹在任意文本里，取 `%%` 起第一个连续非空白串）。
pub fn parse_code(text: &str, data: &OfficialData) -> ParsedCode {
    let mut out = ParsedCode::default();
    let Some(pos) = text.find("%%") else {
        out.errors.push(CodeError::MissingCode);
        return out;
    };
    let rest: Vec<char> = text[pos + 2..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    let (Some(&mc), Some(&ac)) = (rest.first(), rest.get(1)) else {
        out.errors.push(CodeError::MissingCode);
        return out;
    };
    out.main_nation = nation_from_code(mc);
    out.ally_nation = nation_from_code(ac);
    for (c, ok) in [
        (mc, out.main_nation.is_some()),
        (ac, out.ally_nation.is_some()),
    ] {
        if !ok {
            out.errors.push(CodeError::BadNationCode { ch: c });
        }
    }
    if rest.get(2).copied() != Some('|') {
        out.errors.push(CodeError::MissingCode);
        return out;
    }
    let body: String = rest[3..].iter().collect();
    let (code_part, diy) = match body.split_once(DIY_SEG) {
        Some((a, b)) => (a, Some(b.to_string())),
        None => (body.as_str(), None),
    };
    out.diy_segment = diy;
    if let Some(seg) = &out.diy_segment {
        out.diy_cards = diy_code_counts(&parse_diy_segment(seg));
    }

    let regions: Vec<&str> = code_part.split(';').collect();
    if regions.len() > 4 {
        out.errors.push(CodeError::TooManyRegions {
            count: regions.len(),
        });
    }
    for (ri, region) in regions.iter().take(4).enumerate() {
        let chars: Vec<char> = region.chars().collect();
        if !chars.len().is_multiple_of(2) {
            out.errors.push(CodeError::OddRegion {
                region: ri + 1,
                len: chars.len(),
            });
        }
        let count = (ri + 1).min(4) as u8; // 第 4 区 = 4 张的倍数
        for (pi, pair) in chars.as_chunks::<2>().0.iter().enumerate() {
            let code: String = pair.iter().collect();
            let Some(id) = data.by_import_code.get(&code) else {
                out.errors.push(CodeError::UnknownCard {
                    code,
                    region: ri + 1,
                    index: pi + 1,
                });
                continue;
            };
            let Some(card) = data.card(id) else {
                continue;
            };
            if !card.buildable() {
                out.errors.push(CodeError::Unbuildable { code });
                continue;
            }
            push_count(&mut out.cards, id, count);
        }
    }
    out
}

/// 追加张数：同卡先见序累加。
fn push_count(cards: &mut Vec<(String, u8)>, id: &str, n: u8) {
    if let Some(e) = cards.iter_mut().find(|(k, _)| k == id) {
        e.1 = e.1.saturating_add(n);
    } else {
        cards.push((id.to_owned(), n));
    }
}

/// 生成卡组码（只含官方可构筑卡；DIY 段由调用方追加）。区内按导入码 ASCII 升序。
pub fn build_code(
    main: Nation,
    ally: Nation,
    cards: &[(String, u8)],
    data: &OfficialData,
) -> Result<String, CodeError> {
    let (Some(mc), Some(ac)) = (nation_code(main), nation_code(ally)) else {
        return Err(CodeError::MissingNationCode);
    };
    let mut regions: [Vec<&str>; 4] = Default::default();
    for (id, n) in cards {
        if *n == 0 {
            continue;
        }
        let Some(card) = data.card(id) else {
            return Err(CodeError::UnknownCardId { id: id.clone() });
        };
        if !card.buildable() {
            return Err(CodeError::Unbuildable {
                code: card.import_code.clone().unwrap_or_default(),
            });
        }
        let Some(code) = card.import_code.as_deref() else {
            return Err(CodeError::BadImportCode { id: id.clone() });
        };
        if code.chars().count() != 2 {
            return Err(CodeError::BadImportCode { id: id.clone() });
        }
        let n = *n;
        let (q, r) = (n / 4, n % 4);
        if r > 0 {
            regions[r as usize - 1].extend(std::iter::repeat_n(code, 1));
        }
        regions[3].extend(std::iter::repeat_n(code, q as usize));
    }
    let body: Vec<String> = regions
        .iter_mut()
        .map(|r| {
            // 实样区内序 = 大小写不敏感字典序（`8i` 在 `8O` 前；纯 ASCII 序会反）；
            // 同小写键再按原串兜底，保证确定性。这是逐字节往返的前提。
            r.sort_by_key(|code| (code.to_ascii_lowercase(), *code));
            r.concat()
        })
        .collect();
    Ok(format!("%%{mc}{ac}|{}", body.join(";")))
}

/// 生成含 DIY 段的卡组码（T80 / 产品 88 / §5-6）：官方部分 = [`build_code`]；
/// `diy` 非空 → 码尾追加 `|DIY|码,码…`（每码一份，`n` 份 = `n` 张，零张条目跳过）；
/// `diy` 空 = 整段省略，与 [`build_code`] 输出**逐字节一致**（M5 往返不破的合同）。
/// 库外码（缺卡）原样写入——导出码保留原码，不丢。
pub fn build_code_with_diy(
    main: Nation,
    ally: Nation,
    cards: &[(String, u8)],
    diy: &[(String, u8)],
    data: &OfficialData,
) -> Result<String, CodeError> {
    let mut out = build_code(main, ally, cards, data)?;
    let seg = diy
        .iter()
        .filter(|(_, n)| *n > 0)
        .flat_map(|(code, n)| std::iter::repeat_n(code.as_str(), *n as usize))
        .collect::<Vec<_>>()
        .join(&DIY_CODE_SEP.to_string());
    if !seg.is_empty() {
        out.push_str(DIY_SEG);
        out.push_str(&seg);
    }
    Ok(out)
}

// ===== 文本卡表解析 / 生成 =====

/// 文本卡表解析结果。`cards` 保留**文本顺序**（#95①：逐字节往返靠它）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedText {
    pub name: Option<String>,
    pub main_nation: Option<Nation>,
    pub ally_nation: Option<Nation>,
    pub hq_name: Option<String>,
    pub cards: Vec<(String, u8)>,
    /// `[DIY:码]` 行（T80：保文本序；官方卡表不混算，§5-5）。
    pub diy_cards: Vec<(String, u8)>,
    pub errors: Vec<TextError>,
}

/// 文本卡表分段：官方国家段（main / ally / 其他国家行）或 `DIY:` 段（T80）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Nation(Nation),
    Diy,
}

/// 卡名匹配用归一化：去空白 + 小写（旧库 `norm`）。
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

/// 卡名 + 费用 + 分段国家 → 唯一卡 id（精确名优先，其次归一化名）。
fn resolve_card<'a>(
    data: &'a OfficialData,
    name: &str,
    cost: u8,
    nation: Option<Nation>,
) -> Option<&'a crate::model::Card> {
    let mut cands: Vec<&crate::model::Card> = data
        .cards
        .iter()
        .filter(|c| c.name == name || c.official_name == name)
        .collect();
    if cands.is_empty() {
        let n = norm(name);
        cands = data
            .cards
            .iter()
            .filter(|c| norm(&c.name) == n || norm(&c.official_name) == n)
            .collect();
    }
    if let Some(nation) = nation {
        cands.retain(|c| c.nation == nation);
    }
    cands.retain(|c| c.cost == Some(cost));
    if cands.len() == 1 {
        cands.first().copied()
    } else {
        None
    }
}

/// 解析文本卡表。文本里的卡组码只做补充：表头缺主/盟国时补，卡行为空时当卡表来源。
/// T80：`DIY:` 分段与行尾 `[DIY:码]` 后缀 → `diy_cards`（官方卡表不混算，§5-5）。
pub fn parse_text(text: &str, data: &OfficialData) -> ParsedText {
    let mut out = ParsedText::default();
    let mut section: Option<Section> = None;
    let mut seen_content = false;
    let mut code_line: Option<ParsedCode> = None;

    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let first = !seen_content;
        seen_content = true;

        if t.starts_with("%%") {
            let parsed = parse_code(t, data);
            for e in &parsed.errors {
                out.errors.push(TextError::BadCode {
                    line,
                    detail: e.to_string(),
                });
            }
            code_line = Some(parsed);
            continue;
        }
        if let Some(v) = header_value(t, "Major power:") {
            match nation_from_en(v) {
                Some(n) => out.main_nation = Some(n),
                None => out.errors.push(TextError::UnknownNation {
                    line,
                    value: v.to_owned(),
                }),
            }
            continue;
        }
        if let Some(v) = header_value(t, "Ally:") {
            match nation_from_en(v) {
                Some(n) => out.ally_nation = Some(n),
                None => out.errors.push(TextError::UnknownNation {
                    line,
                    value: v.to_owned(),
                }),
            }
            continue;
        }
        if let Some(v) = header_value(t, "HQ:") {
            if data.hqs.iter().any(|h| h.name == v) {
                out.hq_name = Some(v.to_owned());
            } else {
                out.errors.push(TextError::UnknownHq {
                    line,
                    name: v.to_owned(),
                });
            }
            continue;
        }
        if let Some(seg) = t.strip_suffix(':') {
            if seg == "DIY" {
                section = Some(Section::Diy);
            } else {
                match nation_from_en(seg) {
                    Some(n) => section = Some(Section::Nation(n)),
                    None => out.errors.push(TextError::UnknownNation {
                        line,
                        value: seg.to_owned(),
                    }),
                }
            }
            continue;
        }
        if let Some((n, cost, name)) = parse_card_line(t) {
            // 行尾 `[DIY:码]` 后缀（T80）：码是唯一键，官方名匹配不参与。
            match diy_line_code(name) {
                Some(code) => {
                    if n > 0 {
                        push_count(&mut out.diy_cards, code, n);
                    }
                }
                None if section == Some(Section::Diy) => {
                    out.errors.push(TextError::BadLine {
                        line,
                        content: t.to_owned(),
                    });
                }
                None => match resolve_card(data, name, cost, nation_of(section)) {
                    Some(card) => push_count(&mut out.cards, &card.id, n),
                    None => out.errors.push(TextError::UnknownCard {
                        line,
                        name: name.to_owned(),
                        cost,
                    }),
                },
            }
            continue;
        }
        // 首行非识别内容 = 卡组名（决策 #95①：实样首行即卡组名）。
        if first && out.name.is_none() {
            out.name = Some(t.to_owned());
            continue;
        }
        out.errors.push(TextError::BadLine {
            line,
            content: t.to_owned(),
        });
    }

    if let Some(code) = code_line {
        if out.main_nation.is_none() {
            out.main_nation = code.main_nation;
        }
        if out.ally_nation.is_none() {
            out.ally_nation = code.ally_nation;
        }
        if out.cards.is_empty() {
            out.cards = code.cards;
        }
        if out.diy_cards.is_empty() {
            out.diy_cards = code.diy_cards;
        }
    }
    if out.main_nation.is_none() || out.ally_nation.is_none() {
        out.errors.push(TextError::MissingNation);
    } else if out.main_nation == out.ally_nation {
        out.errors.push(TextError::SameNation);
    }
    out
}

/// 分段的国家值（DIY 段 = None——官方名匹配不带国家过滤）。
fn nation_of(section: Option<Section>) -> Option<Nation> {
    match section {
        Some(Section::Nation(n)) => Some(n),
        _ => None,
    }
}

/// 卡行名的 `[DIY:码]` 后缀提取（T80）：`名字[DIY:ABC…]` → Some(码)。
/// 后缀必须闭合（`]` 收尾）；码去首尾空白，空码 = None（落官方名匹配 → 报未知卡）。
fn diy_line_code(name: &str) -> Option<&str> {
    let inner = name.strip_suffix(']')?;
    let pos = inner.rfind("[DIY:")?;
    let code = inner[pos + "[DIY:".len()..].trim();
    if code.is_empty() {
        return None;
    }
    // 名字区 = 后缀之前的部分剥去尾部空白（解析侧不需要，只校验非空名字区）。
    let name_part = inner[..pos].trim_end();
    if name_part.is_empty() {
        return None;
    }
    Some(code)
}

/// `Key: value` 形式取值（键名大小写不敏感）。
fn header_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.get(..key.len())?;
    if !rest.eq_ignore_ascii_case(key) {
        return None;
    }
    Some(line[key.len()..].trim())
}

/// `Nx (CK) 卡名` → (张数, 费用, 卡名)；`x` / `×` 均可，空格任意。
fn parse_card_line(line: &str) -> Option<(u8, u8, &str)> {
    let (n, rest) = take_digits(line)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('x').or_else(|| rest.strip_prefix('×'))?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('(')?;
    let (cost, rest) = take_digits(rest)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('K').or_else(|| rest.strip_prefix('k'))?;
    let rest = rest.trim_start().strip_prefix(')')?;
    let name = rest.trim_start();
    if name.is_empty() || n == 0 {
        return None;
    }
    Some((n, cost, name))
}

/// 取开头连续数字（u8 范围内；超界截到 255）。
fn take_digits(s: &str) -> Option<(u8, &str)> {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let n: u32 = s[..end].parse().ok()?;
    Some((n.min(255) as u8, &s[end..]))
}

/// 文本卡表输入。`cards` 顺序 = 输出顺序（清单排序由调用方决定，决策 #95①）。
/// T80：DIY 卡不进 `cards`（§5-5 官方不混算）——走 [`format_text_with_diy`]。
pub struct DeckText<'a> {
    pub name: &'a str,
    pub main: Nation,
    pub ally: Nation,
    pub hq_name: Option<&'a str>,
    pub cards: &'a [(String, u8)],
}

/// 文本卡表 DIY 行输入（T80）：行 = `{n}x ({cost}K) {name}[DIY:{code}]`，
/// 归入 `DIY:` 分段；`cost = None` 按 0 写（官方行同口径）。
pub struct DiyTextLine<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub cost: Option<u8>,
    pub n: u8,
}

/// 生成文本卡表（逐字节对齐实样：名称行 + 三行表头 + 空段 + 末行卡组码 + 单个结尾换行）。
///
/// # Errors
/// 末行卡组码编不出时整体报错（[`build_code_with_diy`] 的 [`CodeError`] 原样上抛，
/// 如卡组含不可构筑卡）——不产出缺末行码的文本（B6b-1 任务 1）。
pub fn format_text(deck: &DeckText<'_>, data: &OfficialData) -> Result<String, CodeError> {
    let none: &[DiyTextLine<'_>] = &[];
    format_text_with_diy(deck, none, data)
}

/// 同 [`format_text`]，`diy` 非空时在中立 / 官方段之后追加 `DIY:` 分段（每行行尾
/// `[DIY:码]`），末行卡组码改走 [`build_code_with_diy`]；`diy` 空 = 输出与
/// [`format_text`] 逐字节一致（M5 实样往返合同）。
///
/// # Errors
/// 末行卡组码编不出时整体报错（[`build_code_with_diy`] 的 [`CodeError`] 原样上抛）。
pub fn format_text_with_diy(
    deck: &DeckText<'_>,
    diy: &[DiyTextLine<'_>],
    data: &OfficialData,
) -> Result<String, CodeError> {
    // 卡组名为空 = 不写名称行（避免输出以空行开头；实样恒有名称）。
    let mut lines = Vec::new();
    if !deck.name.is_empty() {
        lines.push(deck.name.to_owned());
    }
    lines.push(format!("Major power: {}", nation_en(deck.main)));
    lines.push(format!("Ally: {}", nation_en(deck.ally)));
    if let Some(hq) = deck.hq_name {
        lines.push(format!("HQ: {hq}"));
    }
    lines.push(String::new());
    // 中立段（B6b-1 任务 2）：有中立卡才补 `Neutral:` 段，标题与行格式 = 主/盟段同一
    // 套（解析侧 `nation_from_en("Neutral")`、旧版 parse_text `NATION_EN["Neutral"]`
    // 都认；正文不写则按文本重导入丢卡）。实样无中立卡，黄金往返不破。
    let has_neutral = deck
        .cards
        .iter()
        .any(|(id, _)| data.card(id).is_some_and(|c| c.nation == Nation::Neutral));
    let sections = [
        Some(deck.main),
        Some(deck.ally),
        has_neutral.then_some(Nation::Neutral),
    ];
    for nation in sections.into_iter().flatten() {
        lines.push(format!("{}:", nation_en(nation)));
        for (id, n) in deck.cards {
            let Some(card) = data.card(id) else { continue };
            if card.nation != nation {
                continue;
            }
            let cost = card.cost.unwrap_or(0);
            lines.push(format!("{n}x ({cost}K) {}", card.name));
        }
        lines.push(String::new());
    }
    if !diy.is_empty() {
        lines.push("DIY:".to_owned());
        for d in diy {
            let cost = d.cost.unwrap_or(0);
            lines.push(format!(
                "{}x ({}K) {}[DIY:{}]",
                d.n.max(1),
                cost,
                d.name,
                d.code
            ));
        }
        lines.push(String::new());
    }
    let diy_codes: Vec<(String, u8)> = diy
        .iter()
        .map(|d| (d.code.to_owned(), d.n.max(1)))
        .collect();
    let code = build_code_with_diy(deck.main, deck.ally, deck.cards, &diy_codes, data)?;
    lines.push(code);
    let mut out = lines.join("\n");
    out.truncate(out.trim_end().len());
    out.push('\n');
    Ok(out)
}

/// T47 / 产品 110：剪贴板批量导入解析。含 ≥1 个 `%%` 码 = 每个码一套（码段 = `%%` 起
/// 到下一个 `%%` 或段尾，段内空白由 parse_code 自行容忍）；整段无码 = 走文本卡表单套。
/// 返回顺序 = 出现顺序；错误进各批次的 `errors`（界面按「第 N 段解析失败」汇总上报）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeckBatch {
    pub name: Option<String>,
    pub main: Option<Nation>,
    pub ally: Option<Nation>,
    pub hq: Option<String>,
    pub cards: Vec<(String, u8)>,
    /// `|DIY|` 段的 (码, 张数)（T80；码是否在 DIY 库由调用方判，缺码按缺卡入卡表）。
    pub diy: Vec<(String, u8)>,
    pub errors: Vec<String>,
}

pub fn parse_deck_batch(text: &str, data: &OfficialData) -> Vec<DeckBatch> {
    let positions: Vec<usize> = text.match_indices("%%").map(|(i, _)| i).collect();
    if positions.is_empty() {
        let p = parse_text(text, data);
        return vec![DeckBatch {
            name: p.name,
            main: p.main_nation,
            ally: p.ally_nation,
            hq: p.hq_name,
            cards: p.cards,
            diy: p.diy_cards,
            errors: p.errors.iter().map(ToString::to_string).collect(),
        }];
    }
    positions
        .iter()
        .enumerate()
        .map(|(n, &pos)| {
            let end = positions.get(n + 1).copied().unwrap_or(text.len());
            let p = parse_code(text[pos..end].trim(), data);
            DeckBatch {
                name: None,
                main: p.main_nation,
                ally: p.ally_nation,
                hq: None,
                cards: p.cards,
                diy: p.diy_cards,
                errors: p.errors.iter().map(ToString::to_string).collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nation_codes_roundtrip() {
        for n in [
            Nation::Germany,
            Nation::UnitedKingdom,
            Nation::Japan,
            Nation::SovietUnion,
            Nation::UnitedStates,
            Nation::France,
            Nation::Italy,
            Nation::Poland,
            Nation::Finland,
            Nation::Anzac,
        ] {
            let c = nation_code(n).expect("有码");
            assert_eq!(nation_from_code(c), Some(n));
            assert_eq!(nation_from_en(nation_en(n)), Some(n));
        }
        assert_eq!(nation_code(Nation::Neutral), None);
        assert_eq!(
            nation_from_code('A'),
            Some(Nation::Anzac),
            "国码大小写不敏感"
        );
        assert_eq!(nation_from_code('0'), None);
    }

    #[test]
    fn card_line_parser() {
        assert_eq!(
            parse_card_line("1x (1K) 柏林之路"),
            Some((1, 1, "柏林之路"))
        );
        assert_eq!(
            parse_card_line("3x (10K) 小国成员"),
            Some((3, 10, "小国成员"))
        );
        assert_eq!(parse_card_line("2× (3K) 阅兵"), Some((2, 3, "阅兵")));
        assert_eq!(parse_card_line("1x(4K)严冬"), Some((1, 4, "严冬")));
        assert_eq!(parse_card_line("Soviet:"), None);
        assert_eq!(parse_card_line("0x (1K) 坏行"), None);
        assert_eq!(parse_card_line("1x (1) 缺 K"), None);
    }

    /// T80：`|DIY|` 段切分（逗号 / 空白 / 空项）与码计数（首见序累加）。
    #[test]
    fn diy_segment_split_and_counts() {
        let seg = "202612161200AAAA, 202612161200BBBB,,202612161200AAAA";
        assert_eq!(
            parse_diy_segment(seg),
            vec![
                "202612161200AAAA".to_owned(),
                "202612161200BBBB".to_owned(),
                "202612161200AAAA".to_owned(),
            ]
        );
        assert!(parse_diy_segment("").is_empty());
        assert_eq!(diy_code_counts(&parse_diy_segment(seg)).len(), 2);
        assert_eq!(
            diy_code_counts(&parse_diy_segment(seg))[0],
            ("202612161200AAAA".to_owned(), 2)
        );
    }

    /// T80：`[DIY:码]` 行尾后缀提取（闭合括号 / 空码 / 无后缀）。
    #[test]
    fn diy_line_suffix_extraction() {
        assert_eq!(
            diy_line_code("试作一号[DIY:202612161200AAAA]"),
            Some("202612161200AAAA")
        );
        assert_eq!(diy_line_code("试作一号[DIY:]"), None, "空码不当 DIY 行");
        assert_eq!(diy_line_code("[DIY:ABC]"), None, "缺名字区不当 DIY 行");
        assert_eq!(diy_line_code("柏林之路"), None);
        assert_eq!(diy_line_code("括号在中间(测试)卡"), None);
    }
}
