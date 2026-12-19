//! 应用持久化状态（T22-①，决策 #56⑤）：落 `userdata/state.json`（旧名
//! `用户数据_user` 存在则沿用）。
//!
//! 定位 = **体验加速器，不是数据资产**：损坏 / 缺失一律静默回默认，绝不因此崩或弹窗
//! （用户库 user.db 才走决策 #22 的备份基线，两者不混）。
//!
//! 兼容口径：schema 版本化——读入时 `schema` 不符即整体重置（未来破坏性变更在
//! load 里加迁移分支，而不是直接丢）；未知新字段由 serde 默认忽略、缺字段
//! `#[serde(default)]` 补齐，向前向后双向兼容。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 当前结构版本。字段语义不变的新增不改它；破坏性变更 +1。
const SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    pub schema: u32,
    /// 上次退出所在页（[`crate::pages::Page::key`]，含 home）——下次启动落点（#56）；
    /// None = 首次运行 → 落 Home（新默认落点页，决策 #56）。
    #[serde(default)]
    pub last_page: Option<String>,
    /// 上次会话最后所在的**功能页**（不含 home）——首页第二屏轮播中图所属页（#56）；
    /// None → 显示默认功能页 Cards。
    #[serde(default)]
    pub last_function_page: Option<String>,
    /// 各页最后位置（键 = Page::key；值语义随页自定：home = 吸附屏序，其余页接入时定）。
    #[serde(default)]
    pub positions: BTreeMap<String, f32>,
    /// 各页「上一次」对象名（首页第三屏动态列，#56；机制先行，数据随 M3/M7/M8/M9 接入）。
    #[serde(default)]
    pub recents: BTreeMap<String, RecentEntry>,
    /// 上次编辑的卡组 id（决策 #84「继续编辑」卡；只用于卡片显示，不恢复编辑器）。
    #[serde(default)]
    pub last_edited_deck: Option<String>,
    /// 上次所在的测评白板 id（T62「继续上次的白板」：进过白板页就记录；首页动态列
    /// 点白板项 → 跳回白板页并切到这块板。板已删 = 跳回时回默认兜底）。
    #[serde(default)]
    pub last_board: Option<String>,
}

/// 动态列一项：`object = None` 显示「无」（DIY 默认「新建卡」= 存常量名，#56）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentEntry {
    /// 对象名（卡名 / 卡组名 / 白板名…）；None = 该页还没有「上一次」。
    pub object: Option<String>,
    /// 类型标签（展示「上一次 xx」的 xx；文案随轮 3 动态列 UI 定稿微调）。
    pub kind: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            last_page: None,
            last_function_page: None,
            positions: BTreeMap::new(),
            recents: BTreeMap::new(),
            last_edited_deck: None,
            last_board: None,
        }
    }
}

impl AppState {
    /// 状态文件落点（`userdata/` 唯一可写区，决策 #29）。
    pub fn state_path() -> PathBuf {
        crate::app::user_root().join("state.json")
    }

    /// 读取；文件不存在 / 解析失败 / schema 不符 → 默认值（见模块注释「体验加速器」）。
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<AppState>(&text) {
            Ok(s) if s.schema == SCHEMA => s,
            _ => Self::default(),
        }
    }

    /// 写盘；调用方（App 退出路径）失败只打日志不阻断退出。
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::other(format!("序列化 state 失败: {e}")))?;
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("kz_state_test_{}_{}.json", tag, std::process::id()))
    }

    /// 往返：save → load 字段无损。
    #[test]
    fn roundtrip() {
        let mut s = AppState {
            last_page: Some("cards".into()),
            last_function_page: Some("cards".into()),
            ..AppState::default()
        };
        s.positions.insert("home".into(), 2.0);
        s.recents.insert(
            "cards".into(),
            RecentEntry {
                object: Some("T-34".into()),
                kind: "卡".into(),
            },
        );
        let p = tmp_path("roundtrip");
        s.save(&p).expect("save 应成功");
        let back = AppState::load(&p);
        std::fs::remove_file(&p).ok();
        assert_eq!(s, back);
    }

    /// 不存在 / 垃圾内容 / schema 不符 → 默认（体验加速器纪律）。
    #[test]
    fn bad_file_falls_back_to_default() {
        let p = tmp_path("bad");
        std::fs::write(&p, "not json at all").expect("写入测试文件");
        assert_eq!(AppState::load(&p), AppState::default());
        std::fs::write(&p, r#"{"schema": 99, "last_page": "decks"}"#).expect("写入测试文件");
        assert_eq!(AppState::load(&p), AppState::default());
        std::fs::remove_file(&p).ok();
    }

    /// 向前兼容：新版本多出来的未知字段不炸旧读取（serde 默认忽略）。
    #[test]
    fn unknown_fields_ignored() {
        let p = tmp_path("future");
        std::fs::write(
            &p,
            r#"{"schema": 1, "last_page": "home", "future_thing": {"x": 1}}"#,
        )
        .expect("写入测试文件");
        let s = AppState::load(&p);
        std::fs::remove_file(&p).ok();
        assert_eq!(s.last_page.as_deref(), Some("home"));
    }
}
