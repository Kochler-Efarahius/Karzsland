//! 卡组库压缩包的落盘与入库（T51）：zip 组装 / 解包、整包事务导入、导入前备份。
//! 内容层纯函数（条目 / manifest / 导入计划）在 kz-core packs——本层只做 IO 与事务。
//!
//! 压缩 = Stored（T40「zip 零增量」口径，与 kz-media 同款 features）：JSON 级别几
//! 十 KB 体积代价可忽略；本仓产出的包旧版 Python zipfile 可读，旧版 deflate 包
//! 反向不兼容（读侧报「zip 文件非法」，记验收文档）。

use std::io::{Cursor, Read as _, Write as _};
use std::path::{Path, PathBuf};

use kz_core::packs::{self, PackSkipped};
use kz_core::{Deck, OfficialData};

use crate::decks::{insert_deck_in_tx, new_deck_id};
use crate::{Error, Result, Store};

/// 导入前备份滚动保留份数（2026-12-15 拍板：5 份，与启动安全副本 3 份分开计数）。
const PACK_BACKUP_KEEP: usize = 5;

/// 导入成功的一套（结果浮层行）。
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedDeck {
    pub id: String,
    pub name: String,
    pub card_count: u16,
}

/// 导入报告（结果浮层 / 接口响应共用形状）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub imported: usize,
    pub decks: Vec<ImportedDeck>,
    pub skipped: Vec<PackSkipped>,
    pub errors: Vec<PackSkipped>,
    /// 本次导入前的安全副本路径；None = 备份失败（只告警不阻断，决策 #22 口径）。
    pub backup: Option<PathBuf>,
}

impl Store {
    /// 整库导出 zip 字节：只收官方卡组（DIY / 内容违规 → manifest.skipped），
    /// 高亮优先、更新新在前（[`packs::pack_order`]）。`image_of` 注入卡组图渲染
    /// （kz-media 依赖不进本 crate——UI / 接口各传自己的装配；失败 = 该卡组无图，
    /// 不影响数据导出，旧版同口径）。
    pub fn pack_export(
        &self,
        data: &OfficialData,
        include_images: bool,
        mut image_of: impl FnMut(&Deck) -> Option<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        let mut decks = self.deck_list()?;
        decks.sort_by(packs::pack_order);
        let mut entries = Vec::new();
        let mut skipped = Vec::new();
        let mut images: Vec<(String, Vec<u8>)> = Vec::new();
        let mut used_names = std::collections::BTreeSet::new();
        for d in &decks {
            match packs::pack_entry(d, data) {
                Ok(e) => {
                    if include_images {
                        if let Some(png) = image_of(d) {
                            images.push((packs::safe_image_name(&d.name, &mut used_names), png));
                        }
                    }
                    entries.push(e);
                }
                Err(reason) => skipped.push(PackSkipped {
                    name: Some(d.name.clone()),
                    reason,
                }),
            }
        }
        let manifest = packs::manifest_new(entries.len(), skipped, &crate::now_iso());
        let manifest_bytes =
            serde_json::to_string_pretty(&manifest).map_err(|e| Error::BadData(e.to_string()))?;
        let entries_bytes =
            serde_json::to_string_pretty(&entries).map_err(|e| Error::BadData(e.to_string()))?;

        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opt = zip::write::SimpleFileOptions::default();
            let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
                zw.start_file(name, opt).map_err(zip_err)?;
                zw.write_all(bytes)
                    .map_err(|e| Error::BadData(format!("zip 写入失败：{e}")))?;
                Ok(())
            };
            put("manifest.json", manifest_bytes.as_bytes())?;
            put("decks.json", entries_bytes.as_bytes())?;
            put("README.md", packs::PACK_README.as_bytes())?;
            for (file, png) in &images {
                put(&format!("images/{file}"), png)?;
            }
            zw.finish().map_err(zip_err)?;
        }
        Ok(buf.into_inner())
    }

    /// 整包导入：解包 → 校验 → **备份（失败只告警不阻断）** → 单事务逐条落库
    /// （任务卡步骤 2：一条失败不回滚整包——坏条目在 [`packs::plan_import`] 分流
    /// 进报告，好条目照常入库）。
    pub fn pack_import(
        &mut self,
        data: &OfficialData,
        bytes: &[u8],
        now: &str,
        backups_dir: &Path,
    ) -> Result<ImportReport> {
        let mut ar = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| Error::BadData("zip 文件非法".to_owned()))?;
        let mut decks_json = String::new();
        ar.by_name("decks.json")
            .map_err(|_| Error::BadData("zip 缺少 decks.json".to_owned()))?
            .read_to_string(&mut decks_json)
            .map_err(|e| Error::BadData(format!("decks.json 读取失败：{e}")))?;
        let items = packs::parse_entries(&decks_json).map_err(Error::BadData)?;

        let backup = match self.make_pack_backup(backups_dir) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!(error = %e, "导入前备份失败（不阻断导入）");
                None
            }
        };

        let names: Vec<String> = self.deck_list()?.iter().map(|d| d.name.clone()).collect();
        let plan = packs::plan_import(&items, &names, data);
        let (inserts, skipped, errors) = (plan.inserts, plan.skipped, plan.errors);
        let imported_count = inserts.len();
        let imported: Vec<ImportedDeck> = self.write_tx(|conn| {
            let mut out = Vec::with_capacity(inserts.len());
            for mut d in inserts {
                d.id = new_deck_id();
                d.created_at = now.to_owned();
                d.updated_at = now.to_owned();
                let card_count = d.total_count();
                let (id, name) = (d.id.clone(), d.name.clone());
                insert_deck_in_tx(conn, &d, now)?;
                out.push(ImportedDeck {
                    id,
                    name,
                    card_count,
                });
            }
            Ok(out)
        })?;
        tracing::info!(
            imported = imported_count,
            skipped = skipped.len(),
            errors = errors.len(),
            "pack imported"
        );
        Ok(ImportReport {
            imported: imported_count,
            decks: imported,
            skipped,
            errors,
            backup,
        })
    }

    /// 导入前一致性快照（`VACUUM INTO`，`before-pack-{millis}-{seq}` 独立前缀，
    /// 不与启动安全副本 `safe-*` 混计数）。
    fn make_pack_backup(&self, backups_dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(backups_dir)?;
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dest = backups_dir.join(format!("before-pack-{millis}-{seq:04}.db"));
        self.conn()
            .execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
        prune_pack_backups(backups_dir);
        Ok(dest)
    }
}

/// 滚动保留最近 [`PACK_BACKUP_KEEP`] 份；忽略非 `before-pack-*.db` 文件
/// （后缀过滤：用户自留的同前缀其他文件不进轮换，A1 审计 F6）。
fn prune_pack_backups(backups_dir: &Path) {
    let Ok(rd) = std::fs::read_dir(backups_dir) else {
        return;
    };
    let mut names: Vec<String> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("before-pack-") && n.ends_with(".db"))
        .collect();
    names.sort();
    while names.len() > PACK_BACKUP_KEEP {
        let oldest = names.remove(0);
        let _ = std::fs::remove_file(backups_dir.join(oldest));
    }
}

/// zip 错误 → 中文可读信息（含写入失败）。
fn zip_err(e: zip::result::ZipError) -> Error {
    Error::BadData(format!("zip 处理失败：{e}"))
}
