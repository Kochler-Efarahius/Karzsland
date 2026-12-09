//! 官方数据解析（决策 #27）：纯函数、零 std::fs——`impl Read` 进、模型出。
//! golden 测试用 `Cursor` 内联数据即可，不需要真实文件。

use std::io::{BufRead, BufReader};

use serde::{de::DeserializeOwned, Deserialize};

use crate::error::KzError;
use crate::model::{Card, Hq, Relation};

/// 逐行解析 jsonl；空行跳过，行号进错误消息。
fn jsonl<R: std::io::Read, T: DeserializeOwned>(reader: R, what: &str) -> Result<Vec<T>, KzError> {
    let mut out = Vec::new();
    for (n, line) in BufReader::new(reader).lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        out.push(
            serde_json::from_str(&line)
                .map_err(|e| KzError::Data(format!("{what} 第 {} 行: {e}", n + 1)))?,
        );
    }
    Ok(out)
}

/// cards.jsonl → 卡列表（契约入口，决策 #27）。
pub fn load_official_from_reader(reader: impl std::io::Read) -> Result<Vec<Card>, KzError> {
    jsonl(reader, "cards.jsonl")
}

/// relations.jsonl → 关系边列表。
pub fn load_relations_from_reader(reader: impl std::io::Read) -> Result<Vec<Relation>, KzError> {
    jsonl(reader, "relations.jsonl")
}

/// hqs.json → 总部列表；v1 只取 `is_default` 条目做 国家→默认总部名 占位（决策 #30）。
pub fn load_hq_placeholders_from_reader(reader: impl std::io::Read) -> Result<Vec<Hq>, KzError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct HqFile {
        hqs: Vec<Hq>,
    }
    let file: HqFile =
        serde_json::from_reader(reader).map_err(|e| KzError::Data(format!("hqs.json: {e}")))?;
    Ok(file.hqs)
}
