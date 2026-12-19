//! DIY 数据层 · zip 导入导出（T79；旧库 diy.py export_zip / import_zip 同构）：整包
//! 导出、解包导入（查重改号 / 旧版版式换算 / 失败回滚）、只读探测、base64 解码与
//! 报告类型。行读写走 [`super::crud`]，清旧图借 [`super::files`]。

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read as _, Write as _};
use std::path::PathBuf;

use kz_core::diy::{DiyCardFull, DiyPresetKind, DiyTemplatePreset};
use kz_core::Rng;

use super::crud::{card_write_in_conn, new_diy_template_id};
use super::files::remove_prefixed;
use super::{diy_rel_ok, diy_template_id_ok, is_client_code};
use crate::db::{Error, Result, Store};

impl Store {
    /// zip base64 整包导入（T81 接口第 7 册 `POST /diy/import` 的 store 出口）：
    /// 请求体 = `{"zip_base64": …}`（严格标准字母表，[`zip_base64_decode`]）；解码
    /// 失败 → [`Error::BadData`]（接口侧 400），其余走 [`Store::diy_zip_import`]。
    pub fn diy_zip_import_base64(
        &mut self,
        zip_base64: &str,
        note: &str,
        rng: &mut Rng,
        now: &str,
    ) -> Result<DiyImportReport> {
        let bytes = zip_base64_decode(zip_base64)
            .ok_or_else(|| Error::BadData("zip base64 非法".into()))?;
        self.diy_zip_import(&bytes, note, rng, now)
    }

    // ========================================================================
    // zip 导出 / 导入（T79；旧库 diy.py export_zip L546-604 / import_zip L607-773）
    // ========================================================================

    /// 整包导出 zip 字节（旧库 export_zip 同构，schema 3）。包内容：
    /// `manifest.json`（schema_version / app / kind / count / created_at /
    /// templateCount）；`cards.json`（全部非软删卡全字段——旧版剔除的是 data URL
    /// 三字段，本模型无 URL 字段；图路径字段 = 导入查图唯一线索，按码派生名回写，
    /// 旧版 cards.json 同样保留）；`templates.json`（预设全量，图文件名保留
    /// image 字段——旧版同构）；`nations.json` / `keywords.json` / `README.md`；
    /// `images/`（插画 / 缩略 / 种类 / 角标按码派生文件名平铺）；
    /// `template-images/`；`icons/`（包内卡用到的国家 `{short}_k.png`，源 =
    /// `icons_dir`（App 装配注入）；short 用旧版表命名——中立 neu → neutral）。
    /// 缺失的图 / 图标跳过不中断（旧版 exists() 同口径）。压缩 = Stored（T40
    /// 「zip 零增量」口径，与卡组包同款）。
    pub fn diy_zip_export(&self, icons_dir: &std::path::Path) -> Result<Vec<u8>> {
        let cards = self.diy_card_list()?;
        let templates = self.diy_template_list()?;
        let root = self.diy_root();
        let mut payload = Vec::with_capacity(cards.len());
        let mut images: Vec<(String, Vec<u8>)> = Vec::new();
        let dir_names = diy_dir_names(&root);
        for card in &cards {
            // 卡图收集：路径字段优先，缺字段（现行 do_save 落盘不回填插画路径）
            // 按码派生文件名在 diy 根目录兜底匹配；发现的文件名回写 cards.json
            // 路径字段（旧版 cards.json 同构——旧版导入查图的唯一线索）。
            let pick = |field: Option<&str>, prefix: String| -> Option<String> {
                // 越界闸（fix-B2 F3 读侧）：形状非法的 rel（反斜杠 / `..` 等，
                // basename 回落也拦不住 Windows join）不读盘，回落到码派生前缀
                // 兜底匹配（文件名来自目录列举，天然在根内）。
                let valid = field.filter(|rel| diy_rel_ok(rel));
                if let Some(rel) = valid {
                    let name = rel.rsplit('/').next().unwrap_or(rel).to_owned();
                    if root.join(&name).is_file() {
                        return Some(name);
                    }
                }
                dir_names.iter().find(|n| n.starts_with(&prefix)).cloned()
            };
            let art = pick(card.image_rel.as_deref(), format!("{}.", card.code));
            let typ = pick(
                card.type_image_rel.as_deref(),
                format!("{}_type.", card.code),
            );
            let cor = pick(
                card.corner_image_rel.as_deref(),
                format!("{}_corner.", card.code),
            );
            let thb = dir_names
                .iter()
                .find(|n| n.starts_with(&format!("{}_thumb.", card.code)))
                .cloned();
            let mut item = serde_json::to_value(card).map_err(|e| Error::BadData(e.to_string()))?;
            if let Some(obj) = item.as_object_mut() {
                for (key, val) in [
                    ("imagePath", art.as_ref()),
                    ("typeImagePath", typ.as_ref()),
                    ("cornerImagePath", cor.as_ref()),
                    ("thumb", thb.as_ref()),
                ] {
                    if let Some(name) = val {
                        obj.insert(key.to_owned(), serde_json::Value::String(name.clone()));
                    }
                }
            }
            payload.push(item);
            for name in [art, typ, cor, thb].into_iter().flatten() {
                push_diy_file(&mut images, &root, &name);
            }
        }
        let mut tpl_payload = Vec::with_capacity(templates.len());
        let mut tpl_images: Vec<(String, Vec<u8>)> = Vec::new();
        for tpl in &templates {
            let mut item = serde_json::to_value(tpl).map_err(|e| Error::BadData(e.to_string()))?;
            // 越界闸（fix-B2 F3 读侧）：形状非法的 rel 不读盘不进包（脏 rel 原样
            // join 会把 DIY 根外的文件内容打进导出 zip）。
            if let Some(rel) = tpl.image_rel.as_deref().filter(|rel| diy_rel_ok(rel)) {
                // 预设图在 diy/templates/ 子目录——按 rel 相对路径读（basename
                // 只取 zip 条目名）；文件名回写 templates.json `image` 字段
                // （旧版 templates.json 同构保留——导入查预设图的唯一线索，
                // 旧版读侧 os.path.basename 兼容裸文件名）。
                let sub = rel.strip_prefix("diy/").unwrap_or(rel);
                if let Ok(bytes) = std::fs::read(root.join(sub)) {
                    let name = sub.rsplit('/').next().unwrap_or(sub).to_owned();
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert("image".to_owned(), serde_json::Value::String(name.clone()));
                    }
                    tpl_images.push((name, bytes));
                }
            }
            tpl_payload.push(item);
        }
        let mut used = BTreeSet::new();
        for card in &cards {
            if let Some(stem) = card.nation.icon_stem() {
                used.insert(stem);
            }
        }
        let mut icons: Vec<(String, Vec<u8>)> = Vec::new();
        for stem in &used {
            let short = if *stem == "neu" { "neutral" } else { *stem };
            if let Ok(bytes) = std::fs::read(icons_dir.join(format!("{stem}_k.png"))) {
                icons.push((format!("{short}_k.png"), bytes));
            }
        }
        let count = payload.len();
        let tpl_count = tpl_payload.len();
        let manifest = serde_json::json!({
            "schema_version": 3,
            "app": "卡兹大陆",
            "kind": "diy",
            "created_at": crate::now_iso(),
            "count": count,
            "templateCount": tpl_count,
        });
        let bytes_of = |v: &serde_json::Value| -> Result<Vec<u8>> {
            serde_json::to_string_pretty(v)
                .map(|s| s.into_bytes())
                .map_err(|e| Error::BadData(e.to_string()))
        };
        let manifest_bytes = bytes_of(&manifest)?;
        let cards_bytes = bytes_of(&serde_json::Value::Array(payload))?;
        let tpl_bytes = bytes_of(&serde_json::Value::Array(tpl_payload))?;
        let nations_bytes = bytes_of(&diy_nations_table())?;
        let keywords_bytes = bytes_of(&serde_json::json!(kz_core::diy::DIY_KEYWORDS.to_vec()))?;
        let readme = diy_pack_readme(count, tpl_count);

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
            put("manifest.json", &manifest_bytes)?;
            put("cards.json", &cards_bytes)?;
            put("templates.json", &tpl_bytes)?;
            put("nations.json", &nations_bytes)?;
            put("keywords.json", &keywords_bytes)?;
            put("README.md", readme.as_bytes())?;
            for (name, bytes) in &images {
                put(&format!("images/{name}"), bytes)?;
            }
            for (name, bytes) in &tpl_images {
                put(&format!("template-images/{name}"), bytes)?;
            }
            for (name, bytes) in &icons {
                put(&format!("icons/{name}"), bytes)?;
            }
            zw.finish().map_err(zip_err)?;
        }
        tracing::info!(cards = count, templates = tpl_count, "diy zip exported");
        Ok(buf.into_inner())
    }

    /// 整包导入（旧库 import_zip L607-773 同构）：
    /// 1) 缺 cards.json 报错；manifest 缺失 / 损坏按 schema 1；
    /// 2) 上限 500 卡 / 200 预设，超出记入 skipped 不中断；
    /// 3) 查重改号：16 位 ASCII 大写码未占用则保留，冲突 / 非法 →
    ///    [`kz_core::diy::next_code`] 改号 + `mapping`{旧:新}；
    /// 4) schema 1/2 字段迁移复用 [`kz_core::diy::convert_legacy_snapshot`]；
    /// 5) 图片按旧码派生文件名从 images/ 查找 → 魔数校验 → 落盘
    ///    `userdata/diy/`（缺失 / 非法只记 reasons 不中断）；
    /// 6) 预设去重 = 同 id 或同名同类型已存在跳过；预设图落 templates/；
    /// 7) 整包事务：卡写入任一步失败 → 回滚 + 清理已落盘图片；
    /// 8) 成功写 diy_packs 记录，返回报告。
    pub fn diy_zip_import(
        &mut self,
        bytes: &[u8],
        note: &str,
        rng: &mut Rng,
        now: &str,
    ) -> Result<DiyImportReport> {
        let mut ar = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| Error::BadData("zip 文件非法".to_owned()))?;
        let cards_data: Vec<serde_json::Value> = match read_zip_string(&mut ar, "cards.json") {
            Some(s) => serde_json::from_str(&s)
                .map_err(|_| Error::BadData("cards.json 结构非法".to_owned()))?,
            None => return Err(Error::BadData("zip 缺少 cards.json".to_owned())),
        };
        // manifest：缺失 / 损坏按 schema 1 容忍（读侧不做分支——版式换算按条目
        // 自带 layoutVersion 走 [`kz_core::diy::convert_legacy_snapshot`]，对
        // schema 1/2/3 一致幂等；此处只读取记录）。
        let schema_version = read_zip_string(&mut ar, "manifest.json")
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("schema_version").and_then(|x| x.as_u64()))
            .map_or(1, |v| v.max(1) as u32);
        tracing::debug!(schema_version, "diy zip manifest read");
        // images/ 文件名索引（码派生平铺；Stored-only zip 读旧版 deflate 包会
        // 在读条目时报错——与卡组包同款口径，记验收文档）。
        let mut image_names: Vec<String> = Vec::new();
        for i in 0..ar.len() {
            let Ok(f) = ar.by_index_raw(i) else {
                continue;
            };
            // zip 9.x name() = Result<Cow<str>>；into_owned 脱离借用以续用。
            let Ok(name) = f.name() else {
                continue;
            };
            let name = name.into_owned();
            if name.starts_with("images/") && !name.ends_with('/') {
                let base = name.rsplit('/').next().unwrap_or("");
                if !base.is_empty() && base != ".." {
                    image_names.push(base.to_owned());
                }
            }
        }

        let mut seen = self.diy_taken_codes()?;
        let prefix: String = now
            .chars()
            .filter(|c| c.is_ascii_digit())
            .take(12)
            .collect();
        let mut mapping = BTreeMap::new();
        let mut reasons: BTreeMap<String, String> = BTreeMap::new();
        let mut skipped: Vec<DiySkipped> = Vec::new();
        let mut plans: Vec<ZipCardPlan> = Vec::new();
        let default_json = serde_json::to_value(DiyCardFull::default())
            .map_err(|e| Error::BadData(e.to_string()))?;
        for item in cards_data.iter().take(500) {
            let Some(obj) = item.as_object() else {
                skipped.push(DiySkipped {
                    code: String::new(),
                    reason: "条目不是对象".to_owned(),
                });
                continue;
            };
            let old_id = obj
                .get("id")
                .or_else(|| obj.get("code"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let mut keep = is_client_code(&old_id);
            let mut conflict_reason = None;
            if keep && seen.contains(&old_id) {
                keep = false;
                conflict_reason = Some("码已被占用（本库或包内重复）".to_owned());
            }
            // 字段合并：先对包内条目原样做旧版版式换算（schema 1/2 → v2 pct /
            // art_height；默认卡带着 layoutVersion=2 / artHeight，先并后换算会被
            // 默认值挡住），再用默认卡兜底缺失字段（旧版 payload 同口径）。
            let mut raw = item.clone();
            kz_core::diy::convert_legacy_snapshot(&mut raw);
            let mut merged = default_json.clone();
            if let (Some(dst), Some(src)) = (merged.as_object_mut(), raw.as_object()) {
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
            if let Some(dst) = merged.as_object_mut() {
                dst.insert("code".to_owned(), serde_json::Value::String(old_id.clone()));
                let name_empty = dst
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().is_empty())
                    .unwrap_or(true);
                if name_empty {
                    dst.insert(
                        "name".to_owned(),
                        serde_json::Value::String("导入卡".to_owned()),
                    );
                }
                // 旧版遗留 URL / 路径字段不入模型（图重挂靠第 5 步按码落盘）。
                for key in ["thumb", "image", "typeImage", "cornerImage"] {
                    dst.remove(key);
                }
            }
            let mut card: DiyCardFull = match serde_json::from_value(merged) {
                Ok(c) => c,
                Err(e) => {
                    skipped.push(DiySkipped {
                        code: old_id,
                        reason: format!("字段解析失败：{e}"),
                    });
                    continue;
                }
            };
            if let Err(e) = kz_core::diy::validate_card(&card) {
                skipped.push(DiySkipped {
                    code: old_id.clone(),
                    reason: e,
                });
                continue;
            }
            card = card.normalized();
            card.thumb_rel = None;
            let code = if keep {
                old_id.clone()
            } else {
                match kz_core::diy::next_code_with_rng(&prefix, rng, &seen) {
                    Some(c) => c,
                    None => {
                        skipped.push(DiySkipped {
                            code: old_id.clone(),
                            reason: "导入码发号失败：后缀空间已满".to_owned(),
                        });
                        continue;
                    }
                }
            };
            card.code = code.clone();
            seen.insert(code.clone());

            // 图片：按旧码派生文件名查包（插画 / 种类 / 角标按声明字段；缩略
            // 恒尝试——缩略不落列，无声明可查）。缺失 / 非法记 reasons 不中断。
            let has_str = |key: &str| {
                obj.get(key)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty())
            };
            let want_art = has_str("imagePath") || has_str("image");
            let want_type = has_str("typeImagePath") || has_str("typeImage");
            let want_corner = has_str("cornerImagePath") || has_str("cornerImage");
            let grab = |want: bool,
                        prefix: String,
                        what: &str,
                        ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
                        names: &[String],
                        reasons: &mut BTreeMap<String, String>|
             -> Option<(Vec<u8>, &'static str)> {
                if !want {
                    return None;
                }
                match zip_side_image(ar, names, &prefix) {
                    Some(ok) => Some(ok),
                    None => {
                        reasons
                            .entry(old_id.clone())
                            .or_insert_with(|| format!("{what}文件缺失或非法，已跳过该图"));
                        None
                    }
                }
            };
            let art = grab(
                want_art,
                format!("{old_id}."),
                "插画",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let type_img = grab(
                want_type,
                format!("{old_id}_type."),
                "种类图",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let corner = grab(
                want_corner,
                format!("{old_id}_corner."),
                "角标图",
                &mut ar,
                &image_names,
                &mut reasons,
            );
            let thumb = zip_side_image(&mut ar, &image_names, &format!("{old_id}_thumb."));
            // 图路径一律按最终码重挂（改号后旧路径不残留）。
            card.image_rel = art.as_ref().map(|(_, ext)| format!("diy/{code}.{ext}"));
            card.type_image_rel = type_img
                .as_ref()
                .map(|(_, ext)| format!("diy/{code}_type.{ext}"));
            card.corner_image_rel = corner
                .as_ref()
                .map(|(_, ext)| format!("diy/{code}_corner.{ext}"));

            let mut images: Vec<(String, Vec<u8>)> = Vec::new();
            if let Some((bytes, ext)) = art {
                images.push((format!("{code}.{ext}"), bytes));
            }
            if let Some((bytes, ext)) = type_img {
                images.push((format!("{code}_type.{ext}"), bytes));
            }
            if let Some((bytes, ext)) = corner {
                images.push((format!("{code}_corner.{ext}"), bytes));
            }
            if let Some((bytes, _)) = thumb {
                images.push((format!("{code}_thumb.png"), bytes));
            }
            plans.push(ZipCardPlan {
                card,
                changed_reason: conflict_reason,
                old_id,
                images,
            });
        }
        if cards_data.len() > 500 {
            skipped.push(DiySkipped {
                code: String::new(),
                reason: format!("包内卡数超过 500，已跳过 {} 张", cards_data.len() - 500),
            });
        }

        // 图片落盘（事务前）：任一写失败 → 清掉本批已写文件后报错（库未动）。
        let root = self.diy_root();
        let mut written: Vec<std::path::PathBuf> = Vec::new();
        let write_ok = (|| -> Result<()> {
            std::fs::create_dir_all(&root)?;
            for plan in &plans {
                for (name, bytes) in &plan.images {
                    if let Some((stem, _)) = name.rsplit_once('.') {
                        if !stem.ends_with("_thumb") {
                            remove_prefixed(&root, &format!("{stem}."));
                        }
                    }
                    let path = root.join(name);
                    std::fs::write(&path, bytes)?;
                    written.push(path);
                }
            }
            Ok(())
        })();
        if let Err(e) = write_ok {
            cleanup_files(&written);
            return Err(e);
        }

        // 整包事务：任一卡写失败 → 回滚 + 清理已落盘图片（旧库 except 分支同款）。
        let tx_res = self.write_tx(|conn| {
            for plan in &plans {
                card_write_in_conn(conn, &plan.card, 1, false, now)?;
            }
            Ok(())
        });
        if let Err(e) = tx_res {
            cleanup_files(&written);
            return Err(e);
        }
        // 改号对照（fix-B6a 任务 1，A2 挂账拍板 A）：mapping 键唯一，同包重复
        // 旧 id 时首条保住（含保留码的「旧→旧」），后续改号并列记进 reasons。
        for plan in &plans {
            if plan.old_id.is_empty() {
                continue;
            }
            if plan.old_id != plan.card.code {
                reasons.entry(plan.old_id.clone()).or_insert_with(|| {
                    plan.changed_reason
                        .clone()
                        .unwrap_or_else(|| "自动改号".to_owned())
                });
            }
            if mapping.contains_key(&plan.old_id) {
                if plan.old_id != plan.card.code {
                    let note = reasons.entry(plan.old_id.clone()).or_default();
                    if !note.is_empty() {
                        note.push('；');
                    }
                    note.push_str(&format!("同包重复码，另一张改号 → {}", plan.card.code));
                }
                continue;
            }
            mapping.insert(plan.old_id.clone(), plan.card.code.clone());
        }

        // 预设导入（卡事务后逐条，失败计数不中断；去重 = 同 id 或同名同类型）。
        // fix-B2 F3：templates.json 存在但解析失败不再静默当空表——记 skipped 且
        // partial = true（partial = !skipped.is_empty() 自动成立）；文件缺失 =
        // 无预设段，仍是合法形态（现状保持）。
        let mut templates_imported = 0usize;
        let mut template_failures = 0usize;
        let tpl_data: Vec<serde_json::Value> = match read_zip_string(&mut ar, "templates.json") {
            None => Vec::new(),
            Some(s) => match serde_json::from_str(&s) {
                Ok(v) => v,
                Err(_) => {
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: "templates.json 解析失败，预设整段跳过".to_owned(),
                    });
                    Vec::new()
                }
            },
        };
        // 卡事务已提交、图已落盘：这里的读失败不再让整个导入报 Err（fix-B6a
        // 任务 2，A2 挂账拍板 A）——报失败调用方会按「导入失败」重导，出改号
        // 重复卡。降级 = 记一笔 skipped、按空表去重继续。
        let existing_tpls = match self.diy_template_list() {
            Ok(v) => v,
            Err(e) => tpl_list_degraded(e, &mut skipped),
        };
        let mut used_ids: BTreeSet<String> = existing_tpls.iter().map(|t| t.id.clone()).collect();
        let mut used_pairs: BTreeSet<(String, String)> = existing_tpls
            .iter()
            .map(|t| (t.name.clone(), t.kind.as_str().to_owned()))
            .collect();
        let tpl_root = root.join("templates");
        for item in tpl_data.iter().take(200) {
            // 非对象条目不再静默跳过（fix-B2 F3）：与卡侧「条目不是对象」同款
            // 记 skipped，并计入预设失败数（与「类型非法」分支同口径）。
            let Some(obj) = item.as_object() else {
                template_failures += 1;
                skipped.push(DiySkipped {
                    code: String::new(),
                    reason: "预设条目不是对象".to_owned(),
                });
                continue;
            };
            let tid_raw = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
            // id 闸（fix-B2 F1）：字符集与 [`new_diy_template_id`] 产出一致才采用
            // ——id 会拼进模板图文件名（`diy/templates/{id}.{ext}`），`..` /
            // 反斜杠 / 字符集外 id 原样采用可穿越 DIY 根写盘。非法 id 走既有
            // 「重新发号」分支保留预设本体，改号对照记入 reasons（键 = 包内旧 id）。
            let tid = if diy_template_id_ok(tid_raw) {
                tid_raw.to_owned()
            } else {
                let reissued = new_diy_template_id(rng);
                if !tid_raw.is_empty() {
                    reasons
                        .entry(tid_raw.to_owned())
                        .or_insert_with(|| format!("预设 id 非法，已重新发号：{reissued}"));
                }
                reissued
            };
            if used_ids.contains(&tid) {
                skipped.push(DiySkipped {
                    code: tid,
                    reason: "预设已存在，跳过".to_owned(),
                });
                continue;
            }
            let kind_val = obj.get("kind").cloned().unwrap_or(serde_json::Value::Null);
            let kind: DiyPresetKind = match serde_json::from_value(kind_val) {
                Ok(k) => k,
                Err(_) => {
                    template_failures += 1;
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: "预设导入失败：类型非法".to_owned(),
                    });
                    continue;
                }
            };
            let name = obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("导入预设")
                .trim()
                .to_owned();
            if used_pairs.contains(&(name.clone(), kind.as_str().to_owned())) {
                skipped.push(DiySkipped {
                    code: tid,
                    reason: "同名同类型预设已存在，跳过".to_owned(),
                });
                continue;
            }
            let color_rgb = match obj.get("colorRgb") {
                Some(serde_json::Value::String(s)) => kz_core::diy::parse_rgb(s),
                Some(v) => v.as_array().and_then(|a| {
                    if a.len() != 3 {
                        return None;
                    }
                    Some([
                        a[0].as_u64().map_or(0, |x| x.min(255)) as u8,
                        a[1].as_u64().map_or(0, |x| x.min(255)) as u8,
                        a[2].as_u64().map_or(0, |x| x.min(255)) as u8,
                    ])
                }),
                None => None,
            };
            let fnum = |key: &str, dflt: f64| obj.get(key).and_then(|v| v.as_f64()).unwrap_or(dflt);
            let text = obj
                .get("text")
                .and_then(|v| v.as_str())
                .map(|s| s.to_owned());
            let mut image_rel = None;
            let mut tpl_img: Option<std::path::PathBuf> = None;
            let declared = obj
                .get("image")
                .or_else(|| obj.get("imageRel"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            if let Some(base) = declared.map(|s| s.rsplit('/').next().unwrap_or(s)) {
                if let Some((bytes, ext)) =
                    zip_side_image_by_name(&mut ar, &format!("template-images/{base}"))
                {
                    if std::fs::create_dir_all(&tpl_root).is_ok() {
                        let fname = format!("{tid}.{ext}");
                        let path = tpl_root.join(&fname);
                        if std::fs::write(&path, &bytes).is_ok() {
                            image_rel = Some(format!("diy/templates/{fname}"));
                            tpl_img = Some(path);
                        }
                    }
                }
            }
            let tpl = DiyTemplatePreset {
                id: tid.clone(),
                kind,
                name: name.clone(),
                image_rel,
                color_rgb,
                offset_x: fnum("offsetX", 0.0),
                offset_y: fnum("offsetY", 0.0),
                scale: fnum("scale", 1.0),
                text,
                created_at: String::new(),
                updated_at: String::new(),
            };
            match self.diy_template_save(&tpl, now) {
                Ok(()) => {
                    templates_imported += 1;
                    used_ids.insert(tid);
                    used_pairs.insert((name, tpl.kind.as_str().to_owned()));
                }
                Err(e) => {
                    template_failures += 1;
                    if let Some(p) = tpl_img {
                        let _ = std::fs::remove_file(p);
                    }
                    let msg: String = e.to_string().chars().take(60).collect();
                    skipped.push(DiySkipped {
                        code: String::new(),
                        reason: format!("预设导入失败：{msg}"),
                    });
                }
            }
        }
        if tpl_data.len() > 200 {
            skipped.push(DiySkipped {
                code: String::new(),
                reason: format!("包内预设超过 200，已跳过 {} 条", tpl_data.len() - 200),
            });
        }

        if let Err(e) = self.diy_pack_log(plans.len(), templates_imported, note, now) {
            tracing::warn!(error = %e, "DIY 导入包历史记录失败");
        }
        let imported = plans.len();
        let partial = !skipped.is_empty();
        tracing::info!(
            imported,
            templates = templates_imported,
            skipped = skipped.len(),
            "diy zip imported"
        );
        Ok(DiyImportReport {
            imported,
            mapping,
            reasons,
            skipped,
            templates_imported,
            template_failures,
            partial,
        })
    }
}

/// 卡事务提交后预设清单读失败的降级（fix-B6a 任务 2，A2 挂账拍板 A）：
/// 记一笔 skipped（partial 随之置真）、按空表继续，不算导入失败。
fn tpl_list_degraded(e: crate::Error, skipped: &mut Vec<DiySkipped>) -> Vec<DiyTemplatePreset> {
    tracing::warn!(error = %e, "卡事务已提交，预设清单读取失败按空表继续");
    skipped.push(DiySkipped {
        code: String::new(),
        reason: "预设去重清单读取失败，按空表继续".to_owned(),
    });
    Vec::new()
}

/// zip 导入跳过条目（旧版 API `skipped` 数组同构：码 + 中文原因）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiySkipped {
    pub code: String,
    pub reason: String,
}

/// zip 导入报告（旧版 import_zip 返回形状同构；kz-store 无 serde derive——
/// 结果浮层 / 测试直接读字段，接口层随 T81 各自序列化）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiyImportReport {
    pub imported: usize,
    /// 旧码 → 新码（含未改号的保留码；旧版同口径全量入表）。
    pub mapping: BTreeMap<String, String>,
    /// 改号 / 跳图原因（键 = 旧码；旧版 reasons 同构）。
    pub reasons: BTreeMap<String, String>,
    pub skipped: Vec<DiySkipped>,
    pub templates_imported: usize,
    pub template_failures: usize,
    /// 有任何跳过 / 失败 = true（旧版 partial 同口径）。
    pub partial: bool,
}

/// zip 导入计划条目（规划期定稿：换算后的卡 + 旧码 + 码派生图片字节）。
struct ZipCardPlan {
    card: DiyCardFull,
    old_id: String,
    changed_reason: Option<String>,
    images: Vec<(String, Vec<u8>)>,
}

/// nations.json 内容（旧库 diy.py `NATIONS` 原样 11 行；旧版 Web UI 消费字段，
/// 中立 short/icon = "neutral"——icons/ 内文件名对齐此表）。T81 起接口
/// `GET /diy/meta` 与 zip 导出共用同一份（界面词表零漂移）。
pub fn diy_nations_table() -> serde_json::Value {
    serde_json::json!([
        { "code": "01德国", "name": "德国", "short": "ger", "icon": "ger" },
        { "code": "02英国", "name": "英国", "short": "eng", "icon": "eng" },
        { "code": "03日本", "name": "日本", "short": "jap", "icon": "jap" },
        { "code": "04苏联", "name": "苏联", "short": "sov", "icon": "sov" },
        { "code": "05美国", "name": "美国", "short": "usa", "icon": "usa" },
        { "code": "06法国", "name": "法国", "short": "fra", "icon": "fra" },
        { "code": "07意大利", "name": "意大利", "short": "ita", "icon": "ita" },
        { "code": "08波兰", "name": "波兰", "short": "pol", "icon": "pol" },
        { "code": "09芬兰", "name": "芬兰", "short": "fin", "icon": "fin" },
        { "code": "10澳新", "name": "澳新", "short": "anz", "icon": "anz" },
        { "code": "11中立", "name": "中立", "short": "neutral", "icon": "neutral" }
    ])
}

/// README.md（旧库 export_zip 文案照抄；卡数 / 预设数注入）。
fn diy_pack_readme(count: usize, templates: usize) -> String {
    format!(
        "# 卡兹大陆 · DIY 卡包\n\n\
         - kind: diy\n- schema_version: 3\n- 卡数: {count}\n- 预设数: {templates}\n\n\
         ## 内容\n\n\
         | 文件 | 说明 |\n|---|---|\n\
         | manifest.json | 包元信息（schema_version/count/created_at） |\n\
         | cards.json | 卡片字段；id 即 16 位导入码 |\n\
         | templates.json | 模板预设（国标底色/种类/词条/角标） |\n\
         | nations.json | 国家表（代码/名称/图标键） |\n\
         | keywords.json | 词条表 |\n\
         | icons/ | 卡面用到的国家图标 |\n\
         | images/ | 插画、缩略图、种类/角标图 |\n\
         | template-images/ | 预设图 |\n\n\
         导入：同名卡不会覆盖，冲突码自动改号并在报告里给出「旧码 → 新码」与原因。\n"
    )
}

/// 读 `diy/` 相对路径文件进 (basename, bytes)（缺文件跳过——旧版 exists() 同口径）。
fn push_diy_file(out: &mut Vec<(String, Vec<u8>)>, root: &std::path::Path, rel: &str) {
    let name = rel.rsplit('/').next().unwrap_or(rel).to_owned();
    if let Ok(bytes) = std::fs::read(root.join(&name)) {
        out.push((name, bytes));
    }
}

/// diy 根目录顶层文件名清单（导出卡图码派生前缀匹配兜底用；目录不可读 = 空）。
fn diy_dir_names(root: &std::path::Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    rd.flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// 标准 base64 解码（T81 接口第 7 册 import 请求体用；零依赖 ~35 行，决策 #25
/// 同款不引 base64 crate）。严格校验 = kz-core `diy::base64_decode` 同口径（旧库
/// `validate=True`）：非字母表字符（含空白）、中间 `=`、长度非 4 倍数、`=` 超过
/// 2 个一律 None。kz-core 那份是私有 fn 且 kz-core 非本轮可写面，故此处按同算法
/// 复刻，测试对拍标准向量（含 kz-core 测试用例同款三组）。
pub(crate) fn zip_base64_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut pad = 0usize;
    for ch in s.chars() {
        let v = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            'a'..='z' => ch as u32 - 'a' as u32 + 26,
            '0'..='9' => ch as u32 - '0' as u32 + 52,
            '+' => 62,
            '/' => 63,
            '=' => {
                pad += 1;
                continue;
            }
            _ => return None,
        };
        if pad > 0 {
            return None; // `=` 之后不允许再出现字母表字符
        }
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    if pad > 2 {
        return None;
    }
    Some(out)
}

/// zip 错误 → 中文可读信息（packs::zip_err 同款）。
fn zip_err(e: zip::result::ZipError) -> Error {
    Error::BadData(format!("zip 处理失败：{e}"))
}

/// 包内读文本条目（缺条目 / 读失败 = None）。
fn read_zip_string(ar: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut f = ar.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

/// DIY zip 探测结果（「导入确认浮层」数据源，fix-B6a 任务 5；只读探测不写库）。
#[derive(Clone, Debug, PartialEq)]
pub struct DiyZipProbe {
    /// 全部条目解压后总字节数（中央目录声明值之和）。
    pub total_bytes: u64,
    /// DIY 卡张数（cards.json 数组条目数）；None = 没数出来（原因在 `card_note`）。
    pub card_count: Option<usize>,
    pub card_note: Option<String>,
    /// 模板预设个数（templates.json 数组条目数）；None = 没数出来（`template_note`）。
    pub template_count: Option<usize>,
    pub template_note: Option<String>,
}

/// DIY zip 探测（fix-B6a 任务 5）：只读 zip 中央目录，不解压全包、不写库。
/// cards.json / templates.json 条目缺失、解压后超过
/// [`crate::packs::PROBE_MANIFEST_BYTES`] 或解析失败 → 对应计数 None + 原因
/// （templates.json 缺失 = 合法无预设段，计 0，与 [`Store::diy_zip_import`]
/// 同口径）；总体积照常，只有 zip 本身打不开才 Err。
pub fn diy_zip_probe(path: &std::path::Path) -> Result<DiyZipProbe> {
    let file = std::fs::File::open(path)?;
    let mut ar =
        zip::ZipArchive::new(file).map_err(|_| Error::BadData("zip 文件非法".to_owned()))?;
    let total_bytes = crate::packs::zip_uncompressed_total(&mut ar);
    let (card_count, card_note) =
        probe_count_json(&mut ar, "cards.json", Some("zip 缺少 cards.json"))?;
    let (template_count, template_note) = probe_count_json(&mut ar, "templates.json", None)?;
    Ok(DiyZipProbe {
        total_bytes,
        card_count,
        card_note,
        template_count,
        template_note,
    })
}

/// 探测清点单清单（卡组包 / DIY 包两形态同构；fix-B6a 任务 5）：条目缺失
/// （`missing_note` 给了才记）、解压后超过 [`crate::packs::PROBE_MANIFEST_BYTES`]、
/// 读取 / 解析失败 → (None, 原因)；`missing_note` 为 None 的缺失 = 合法空表，
/// 计 Some(0)。
fn probe_count_json<R: std::io::Read + std::io::Seek>(
    ar: &mut zip::ZipArchive<R>,
    name: &str,
    missing_note: Option<&str>,
) -> Result<(Option<usize>, Option<String>)> {
    let mut entry = match ar.by_name(name) {
        Ok(e) => e,
        Err(_) => {
            return Ok(match missing_note {
                Some(reason) => (None, Some(reason.to_owned())),
                None => (Some(0), None),
            });
        }
    };
    let size = entry.size();
    if size > crate::packs::PROBE_MANIFEST_BYTES {
        return Ok((
            None,
            Some(format!(
                "{name} 解压后 {size} 字节，超过清点上限 {} 字节，未清点",
                crate::packs::PROBE_MANIFEST_BYTES
            )),
        ));
    }
    let mut buf = String::new();
    if let Err(e) = entry.read_to_string(&mut buf) {
        return Ok((None, Some(format!("{name} 读取失败：{e}"))));
    }
    match serde_json::from_str::<Vec<serde_json::Value>>(&buf) {
        Ok(items) => Ok((Some(items.len()), None)),
        Err(e) => Ok((None, Some(format!("{name} 解析失败：{e}")))),
    }
}

/// images/ 内按文件名前缀取图（码派生平铺；缺失 / 读失败 / 魔数非法 = None）。
fn zip_side_image(
    ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
    names: &[String],
    prefix: &str,
) -> Option<(Vec<u8>, &'static str)> {
    let idx = names.iter().find(|n| n.starts_with(prefix))?;
    zip_side_image_by_name(ar, &format!("images/{idx}"))
}

/// 按完整包内路径取图并做魔数校验。
fn zip_side_image_by_name(
    ar: &mut zip::ZipArchive<Cursor<&[u8]>>,
    full: &str,
) -> Option<(Vec<u8>, &'static str)> {
    let mut f = ar.by_name(full).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let ext = kz_core::diy::image_ext(&bytes)?;
    Some((bytes, ext))
}

/// 导入失败回滚的孤儿图片清理（旧库 except 分支 glob 清同款语义；失败仅日志）。
fn cleanup_files(paths: &[PathBuf]) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(p) {
            tracing::warn!(error = %e, file = %p.display(), "DIY 导入孤儿图清理失败");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diy::test_support::{b64, data_url, make_card, TempDb};
    use kz_core::diy::DiySideImage;
    use rusqlite::params;
    use std::time::{SystemTime, UNIX_EPOCH};

    // ========================================================================
    // zip 导出 / 导入（T79）
    // ========================================================================

    const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    /// 手工组 zip（Stored；与实现同款 options——旧版 Python zipfile 可读同构）。
    fn craft_zip(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            for (name, body) in entries {
                zw.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zw.write_all(body).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    fn json_bytes(v: &serde_json::Value) -> Vec<u8> {
        v.to_string().into_bytes()
    }

    fn card_json(id: &str, name: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "name": name,
            "template": "unit",
            "type": "步兵单位",
            "nation": "04苏联",
            "cost": 3,
            "attack": 2,
            "defense": 4,
            "keywords": ["闪击", "老兵"],
            "layoutVersion": 2,
        })
    }

    fn manifest_json(schema: u64) -> serde_json::Value {
        serde_json::json!({ "schema_version": schema, "kind": "diy", "app": "卡兹大陆" })
    }

    /// 临时国家图标目录（ger/sov 两枚；导入导出测试解耦真实 assets）。
    fn icons_dir(tag: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "kz-store-diy-icons-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let ger = dir.join("ger_k.png");
        std::fs::write(&ger, PNG_MAGIC).unwrap();
        let sov = dir.join("sov_k.png");
        std::fs::write(&sov, PNG_MAGIC).unwrap();
        (dir, ger)
    }

    /// zip 条目名集合（含目录跳过；断言结构用）。
    fn zip_names(bytes: &[u8]) -> BTreeSet<String> {
        let ar = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        ar.file_names().flatten().map(|s| s.into_owned()).collect()
    }

    /// zip_base64_decode（T81 接口 import 请求体）：标准向量 + 严格拒收口径
    /// （非字母表 / 中间 `=` / 长度非 4 倍数 / pad>2），与 kz-core 解码器同算法。
    #[test]
    fn zip_base64_decode_strict_vectors() {
        assert_eq!(zip_base64_decode(&b64(b"Hello")), Some(b"Hello".to_vec()));
        assert_eq!(zip_base64_decode(&b64(b"a")), Some(b"a".to_vec()));
        assert_eq!(zip_base64_decode(&b64(&[0, 0, 4])), Some(vec![0, 0, 4]));
        // 手写向量（RFC 4648）
        assert_eq!(zip_base64_decode("SGVsbG8="), Some(b"Hello".to_vec()));
        assert_eq!(zip_base64_decode(""), Some(Vec::new()));
        // 拒收口径
        assert_eq!(zip_base64_decode("A"), None, "长度非 4 倍数");
        assert_eq!(zip_base64_decode("AB="), None, "长度非 4 倍数");
        assert_eq!(zip_base64_decode("A==="), None, "pad > 2");
        assert_eq!(zip_base64_decode("AB=C"), None, "`=` 后又出字母表字符");
        assert_eq!(zip_base64_decode("AB C="), None, "空白按非字母表拒");
        assert_eq!(zip_base64_decode("AB-C"), None, "非法字符");
        // zip 头字节经测试编码器往返
        let zip = [0x50u8, 0x4b, 0x03, 0x04, 0xff, 0xd8];
        assert_eq!(zip_base64_decode(&b64(&zip)), Some(zip.to_vec()));
    }

    #[test]
    fn zip_export_structure_and_roundtrip() {
        let tmp = TempDb::new("zipexp");
        let mut store = tmp.store();
        let mut rng = Rng::new(31);
        let mut card = make_card("试作一号");
        card.cost = Some(5);
        card.attack = Some(2);
        card.defense = Some(4);
        card.hq_defense = 21;
        card.keywords = vec!["闪击".to_owned(), "老兵".to_owned()];
        card.layout.name_size = 88.0;
        card.layout.art_height = 1.7;
        let saved = store
            .diy_card_save(&card, None, &mut rng, "2026-12-17T09:00:00Z")
            .unwrap();
        let code = saved.code.clone();
        store.diy_image_put(&code, &data_url(PNG_MAGIC)).unwrap();
        store.diy_thumb_put(&code, &data_url(PNG_MAGIC)).unwrap();
        store
            .diy_side_image_put(&code, DiySideImage::Type, &data_url(PNG_MAGIC))
            .unwrap();
        // 角标图入库字段（预设应用链同款）
        let mut with_corner = store.diy_card_get(&code).unwrap().unwrap();
        with_corner.corner_image_rel = Some(format!("diy/{code}_corner.png"));
        store
            .diy_side_image_put(&code, DiySideImage::Corner, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_card_save(&with_corner, Some(&code), &mut rng, "2026-12-17T09:01:00Z")
            .unwrap();
        let tid = new_diy_template_id(&mut rng);
        store
            .diy_template_image_put(&tid, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.clone(),
                    kind: DiyPresetKind::Corner,
                    name: "角标一号".to_owned(),
                    image_rel: Some(format!("diy/templates/{tid}.png")),
                    color_rgb: None,
                    offset_x: 1.0,
                    offset_y: -1.0,
                    scale: 1.5,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "2026-12-17T09:02:00Z",
            )
            .unwrap();

        let (icon_dir, _ger) = icons_dir("exp");
        let bytes = store.diy_zip_export(&icon_dir).unwrap();
        let names = zip_names(&bytes);
        for must in [
            "manifest.json",
            "cards.json",
            "templates.json",
            "nations.json",
            "keywords.json",
            "README.md",
            &format!("images/{code}.png"),
            &format!("images/{code}_thumb.png"),
            &format!("images/{code}_type.png"),
            &format!("images/{code}_corner.png"),
            &format!("template-images/{tid}.png"),
            "icons/sov_k.png",
        ] {
            assert!(names.contains(must), "缺条目 {must}");
        }
        // manifest 字段
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&read_zip_string(&mut ar, "manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["schema_version"], 3);
        assert_eq!(manifest["kind"], "diy");
        assert_eq!(manifest["count"], 1);
        assert_eq!(manifest["templateCount"], 1);
        assert_eq!(manifest["app"], "卡兹大陆");
        // keywords / nations 表
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let kws: Vec<String> =
            serde_json::from_str(&read_zip_string(&mut ar, "keywords.json").unwrap()).unwrap();
        assert_eq!(kws.len(), 15, "15 词条表");
        let mut ar = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let nations: Vec<serde_json::Value> =
            serde_json::from_str(&read_zip_string(&mut ar, "nations.json").unwrap()).unwrap();
        assert_eq!(nations.len(), 11, "11 国表");
        assert_eq!(nations[3]["short"], "sov");

        // 清库 → 导入往返：全字段等值、图片落盘齐、mapping 无改号。
        let tmp2 = TempDb::new("zipimp");
        let mut store2 = tmp2.store();
        let mut rng2 = Rng::new(32);
        let report = store2
            .diy_zip_import(&bytes, "往返.zip", &mut rng2, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        assert_eq!(report.templates_imported, 1);
        assert!(report.skipped.is_empty());
        assert!(!report.partial);
        assert_eq!(report.mapping.get(&code).map(String::as_str), Some(&*code));
        assert!(report.reasons.is_empty(), "无改号无跳图 → reasons 空");
        let got = store2.diy_card_get(&code).unwrap().unwrap();
        // 全字段等值（路径字段除外——源库现行 do_save 落盘不回填路径，导出侧按
        // 码派生名补齐，导入侧按包内声明重挂；比对时两侧同剔）。
        let strip_paths = |card: &DiyCardFull| {
            let mut v = serde_json::to_value(card).unwrap();
            if let Some(obj) = v.as_object_mut() {
                for key in ["imagePath", "typeImagePath", "cornerImagePath"] {
                    obj.remove(key);
                }
            }
            v
        };
        assert_eq!(
            strip_paths(&got),
            strip_paths(&store.diy_card_get(&code).unwrap().unwrap()),
            "导出 → 导入全字段等值（serde Value 面）"
        );
        assert_eq!(got.layout.name_size, 88.0);
        assert_eq!(got.layout.art_height, 1.7);
        assert_eq!(
            got.image_rel.as_deref(),
            Some(format!("diy/{code}.png").as_str())
        );
        assert_eq!(
            got.type_image_rel.as_deref(),
            Some(format!("diy/{code}_type.png").as_str())
        );
        assert_eq!(
            got.corner_image_rel.as_deref(),
            Some(format!("diy/{code}_corner.png").as_str())
        );
        assert_eq!(
            got.thumb_rel.as_deref(),
            Some(format!("diy/{code}_thumb.png").as_str())
        );
        let diy2 = tmp2.diy_dir();
        for f in [
            format!("{code}.png"),
            format!("{code}_thumb.png"),
            format!("{code}_type.png"),
            format!("{code}_corner.png"),
            format!("templates/{tid}.png"),
        ] {
            assert!(diy2.join(&f).exists(), "缺落盘图 {f}");
        }
        // diy_packs 记录
        let packs = store2.diy_pack_list().unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].count, 1);
        assert_eq!(packs[0].template_count, 1);
        assert_eq!(packs[0].note.as_deref(), Some("往返.zip"));
    }

    #[test]
    fn zip_import_conflict_remaps_code() {
        // 源库：占用码 202612161200AAAA 的卡 + 插画
        let src = TempDb::new("zipcsrc");
        let mut store = src.store();
        let mut rng = Rng::new(41);
        let code = "202612161200AAAA";
        let mut card = make_card("原卡");
        card.layout.symbol_height = 12.0;
        let saved = store
            .diy_card_save(&card, Some(code), &mut rng, "2026-12-17T09:00:00Z")
            .unwrap();
        assert_eq!(saved.code, code);
        store.diy_image_put(code, &data_url(PNG_MAGIC)).unwrap();
        let bytes = store.diy_zip_export(&icons_dir("conf").0).unwrap();

        // 目标库：同码已被占（不同卡）
        let dst = TempDb::new("zipcdst");
        let mut store2 = dst.store();
        let mut rng2 = Rng::new(42);
        store2
            .diy_card_save(&make_card("占码卡"), Some(code), &mut rng2, "t")
            .unwrap();
        store2.diy_image_put(code, &data_url(PNG_MAGIC)).unwrap();
        let report = store2
            .diy_zip_import(&bytes, "冲突.zip", &mut rng2, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        let new_code = report.mapping.get(code).cloned().unwrap();
        assert_ne!(new_code, code, "冲突改号");
        assert_eq!(
            report.reasons.get(code).map(String::as_str),
            Some("码已被占用（本库或包内重复）")
        );
        // 原占码卡不动；新卡字段随包
        let owner = store2.diy_card_get(code).unwrap().unwrap();
        assert_eq!(owner.name, "占码卡");
        let imported = store2.diy_card_get(&new_code).unwrap().unwrap();
        assert_eq!(imported.name, "原卡");
        assert_eq!(imported.layout.symbol_height, 12.0);
        assert_eq!(
            imported.image_rel.as_deref(),
            Some(format!("diy/{new_code}.png").as_str()),
            "插画按新码重挂"
        );
        assert!(dst.diy_dir().join(format!("{new_code}.png")).exists());
        assert!(
            dst.diy_dir().join(format!("{code}.png")).exists(),
            "占码卡的图不受影响"
        );
    }

    /// fix-B6a 任务 1（A2 挂账）：同包两张卡共用同一个旧 id 时，mapping 原为
    /// `insert` 后写覆盖前写——报告只见最后一张的去向。修后：首条保住（含保留
    /// 码的「旧→旧」），后续改号并列记进 reasons；两卡本体都正确入库。
    #[test]
    fn zip_import_duplicate_old_id_reports_both_codes() {
        let card_json = |id: &str, name: &str| {
            serde_json::json!({
                "id": id,
                "name": name,
                "template": "unit",
                "type": "步兵单位",
                "nation": "04苏联",
            })
        };

        // 场景 A：旧码未被占用 → 第一张保留「旧→旧」，第二张因包内冲突改号。
        let code = "202612161200DUP1";
        let zip = craft_zip(&[(
            "cards.json",
            json_bytes(&serde_json::json!([
                card_json(code, "甲"),
                card_json(code, "乙"),
            ])),
        )]);
        let tmp = TempDb::new("zipdup");
        let mut store = tmp.store();
        let mut rng = Rng::new(51);
        let report = store
            .diy_zip_import(&zip, "重复.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 2, "两张都入库");
        assert_eq!(
            report.mapping.get(code).map(String::as_str),
            Some(code),
            "首条保住「旧→旧」：{:?}",
            report.mapping
        );
        assert_eq!(store.diy_card_list().unwrap().len(), 2);
        let second = store
            .diy_card_list()
            .unwrap()
            .into_iter()
            .find(|c| c.code != code)
            .expect("第二张改号入库");
        assert_eq!(second.name, "乙");
        let reason = report.reasons.get(code).cloned().unwrap_or_default();
        assert!(reason.contains("码已被占用"), "包内冲突原因在案：{reason}");
        assert!(
            reason.contains(&format!("另一张改号 → {}", second.code)),
            "第二张的新码并列可见：{reason}"
        );

        // 场景 B：旧码已被库占用 → 两张都改号，两条去向都在报告里。
        let taken = "202612161200DUP2";
        store
            .diy_card_save(&make_card("占码卡"), Some(taken), &mut rng, "t")
            .unwrap();
        let zip2 = craft_zip(&[(
            "cards.json",
            json_bytes(&serde_json::json!([
                card_json(taken, "丙"),
                card_json(taken, "丁"),
            ])),
        )]);
        let report2 = store
            .diy_zip_import(&zip2, "重复2.zip", &mut rng, "2026-12-17T11:00:00Z")
            .unwrap();
        assert_eq!(report2.imported, 2);
        let first_new = report2
            .mapping
            .get(taken)
            .cloned()
            .expect("首条改号对照在 mapping");
        assert_ne!(first_new, taken);
        assert_eq!(
            store.diy_card_get(&first_new).unwrap().unwrap().name,
            "丙",
            "mapping 指向第一张"
        );
        let reason2 = report2.reasons.get(taken).cloned().unwrap_or_default();
        assert!(reason2.contains("码已被占用"), "改号原因在案：{reason2}");
        let second_code = reason2
            .split("另一张改号 → ")
            .nth(1)
            .expect("第二张改号并列可见：{reason2}")
            .trim()
            .to_owned();
        assert_ne!(first_new, second_code, "两张新码互不相同");
        assert_eq!(
            store.diy_card_get(&second_code).unwrap().unwrap().name,
            "丁",
            "reasons 指向第二张"
        );
    }

    /// fix-B6a 任务 2（A2 挂账）：卡事务提交后的预设清单读失败降级——记一笔
    /// skipped、不算导入失败。端到端触发（同一连接刚写完即读失败）无法在测试中
    /// 构造（rusqlite 无故障注入面，SELECT 读的是同事务刚写过的表），这里单测
    /// 降级函数本体；接线处 = diy_zip_import 内的一处 match。
    #[test]
    fn post_tx_template_read_failure_degrades_to_note() {
        let mut skipped: Vec<DiySkipped> = Vec::new();
        let got = tpl_list_degraded(Error::BadData("模拟读失败".to_owned()), &mut skipped);
        assert!(got.is_empty(), "按空表继续");
        assert_eq!(skipped.len(), 1, "记一笔不致命");
        assert!(
            skipped[0].reason.contains("预设"),
            "原因可读：{}",
            skipped[0].reason
        );
    }

    /// fix-B6a 任务 5：diy_zip_probe 清点——正常包 / 缺 cards.json / 清单损坏。
    #[test]
    fn diy_zip_probe_counts_cards_and_templates() {
        let dir = TempDb::new("zipprobe");
        let good = craft_zip(&[
            (
                "cards.json",
                json_bytes(&serde_json::json!([
                    { "id": "202612161200E001", "name": "一", "template": "unit",
                      "type": "步兵单位", "nation": "04苏联" },
                    { "id": "202612161200E002", "name": "二", "template": "unit",
                      "type": "步兵单位", "nation": "04苏联" }
                ])),
            ),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    { "id": "tprobe111111111111", "kind": "corner", "name": "预设一" }
                ])),
            ),
        ]);
        let p = dir.0.join("good.zip");
        std::fs::write(&p, &good).unwrap();
        let probe = diy_zip_probe(&p).unwrap();
        assert_eq!(probe.card_count, Some(2), "正常包数出 2 张");
        assert_eq!(probe.card_note, None);
        assert_eq!(probe.template_count, Some(1), "正常包数出 1 个预设");
        assert_eq!(probe.template_note, None);
        assert!(probe.total_bytes > 0);

        // 缺 cards.json：张数 None + 原因；templates.json 缺失 = 合法无预设段 → Some(0)。
        let p2 = dir.0.join("missing.zip");
        std::fs::write(
            &p2,
            craft_zip(&[("templates.json", json_bytes(&serde_json::json!([])))]),
        )
        .unwrap();
        let probe2 = diy_zip_probe(&p2).unwrap();
        assert_eq!(probe2.card_count, None);
        assert!(
            probe2
                .card_note
                .as_deref()
                .unwrap_or_default()
                .contains("缺少"),
            "原因可读：{:?}",
            probe2.card_note
        );
        assert_eq!(probe2.template_count, Some(0), "缺失模板段计 0");
        assert_eq!(probe2.template_note, None);

        // cards.json 损坏 → 张数 None + 原因；templates.json 损坏 → 个数 None + 原因。
        let p3 = dir.0.join("corrupt.zip");
        std::fs::write(
            &p3,
            craft_zip(&[
                ("cards.json", b"{oops".to_vec()),
                ("templates.json", b"[broken".to_vec()),
            ]),
        )
        .unwrap();
        let probe3 = diy_zip_probe(&p3).unwrap();
        assert_eq!(probe3.card_count, None);
        assert!(
            probe3
                .card_note
                .as_deref()
                .unwrap_or_default()
                .contains("cards.json"),
            "原因可读：{:?}",
            probe3.card_note
        );
        assert_eq!(probe3.template_count, None);
        assert!(
            probe3
                .template_note
                .as_deref()
                .unwrap_or_default()
                .contains("templates.json"),
            "原因可读：{:?}",
            probe3.template_note
        );

        // 非 zip 文件：Err。
        let p4 = dir.0.join("garbage.bin");
        std::fs::write(&p4, b"not a zip").unwrap();
        assert!(diy_zip_probe(&p4).is_err(), "非 zip 报错");
    }

    #[test]
    fn zip_import_schema1_legacy_conversion() {
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(1))),
            (
                "cards.json",
                json_bytes(&serde_json::json!([serde_json::json!({
                    "id": "202612161200B001",
                    "name": "旧包卡",
                    "template": "unit",
                    "type": "步兵单位",
                    "nation": "04苏联",
                    "symbolHeight": 2.0,
                    "overallHeight": 150.0,
                })])),
            ),
        ]);
        let tmp = TempDb::new("zips1");
        let mut store = tmp.store();
        let mut rng = Rng::new(43);
        let report = store
            .diy_zip_import(&zip, "旧包.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 1);
        let card = store.diy_card_get("202612161200B001").unwrap().unwrap();
        assert_eq!(card.layout.symbol_height, 100.0, "倍数 2.0 → pct 100");
        assert_eq!(card.layout.art_height, 2.5, "插画 pct 150 → art_height 2.5");
        assert_eq!(card.layout.overall_height, 0.0);
        assert_eq!(card.layout.layout_version, 2, "缺省 layoutVersion = v2");
        assert_eq!(card.name, "旧包卡");
    }

    #[test]
    fn zip_import_limit_500() {
        let cards: Vec<serde_json::Value> = (0..501)
            .map(|i| card_json(&format!("202612161200{i:04X}"), &format!("批量卡{i}")))
            .collect();
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(3))),
            ("cards.json", json_bytes(&serde_json::Value::Array(cards))),
        ]);
        let tmp = TempDb::new("ziplim");
        let mut store = tmp.store();
        let mut rng = Rng::new(44);
        let report = store
            .diy_zip_import(&zip, "大批.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 500, "500 上限");
        assert_eq!(report.mapping.len(), 500);
        assert!(report.partial);
        let overflow: Vec<_> = report
            .skipped
            .iter()
            .filter(|s| s.reason.contains("已跳过 1 张"))
            .collect();
        assert_eq!(overflow.len(), 1, "超出 1 张记入 skipped");
        assert_eq!(store.diy_card_list().unwrap().len(), 500);
    }

    #[test]
    fn zip_import_file_failure_no_residue() {
        // 落盘通道被堵（diy 位置是个文件）→ 导入报错，库零残留、无包历史。
        let tmp = TempDb::new("zipfail");
        let blocker = tmp.diy_dir();
        std::fs::write(&blocker, b"not a dir").unwrap();
        let zip = craft_zip(&[
            ("manifest.json", json_bytes(&manifest_json(3))),
            (
                "cards.json",
                json_bytes(&serde_json::json!([card_json(
                    "202612161200C001",
                    "滞留卡"
                )])),
            ),
        ]);
        let mut store = tmp.store();
        let mut rng = Rng::new(45);
        let err = store
            .diy_zip_import(&zip, "坏.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap_err();
        assert!(matches!(err, Error::Io(_)), "落盘失败 = IO 错：{err}");
        assert!(store.diy_card_list().unwrap().is_empty(), "库零残留");
        assert!(store.diy_pack_list().unwrap().is_empty(), "失败不记包历史");
        // zip 非法 / 缺 cards.json
        let tmp2 = TempDb::new("zipfail2");
        let mut store2 = tmp2.store();
        let mut rng2 = Rng::new(46);
        assert!(store2
            .diy_zip_import(b"not a zip", "x.zip", &mut rng2, "t")
            .is_err());
        let no_cards = craft_zip(&[("manifest.json", json_bytes(&manifest_json(3)))]);
        let err2 = store2
            .diy_zip_import(&no_cards, "y.zip", &mut rng2, "t")
            .unwrap_err();
        assert!(err2.to_string().contains("cards.json"));
        let bad_list = craft_zip(&[("cards.json", json_bytes(&serde_json::json!({"a": 1})))]);
        let err3 = store2
            .diy_zip_import(&bad_list, "z.zip", &mut rng2, "t")
            .unwrap_err();
        assert!(err3.to_string().contains("结构非法"));
    }

    #[test]
    fn zip_import_template_dedupe() {
        let tmp = TempDb::new("ziptpl");
        let mut store = tmp.store();
        let mut rng = Rng::new(47);
        let tid = new_diy_template_id(&mut rng);
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.clone(),
                    kind: DiyPresetKind::Corner,
                    name: "角标一号".to_owned(),
                    image_rel: None,
                    color_rgb: Some([1, 2, 3]),
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale: 1.0,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "2026-12-17T09:00:00Z",
            )
            .unwrap();
        let tpl_json = |id: &str, name: &str| {
            json_bytes(&serde_json::json!([{
                "id": id,
                "kind": "corner",
                "name": name,
                "colorRgb": "9,8,7",
                "offsetX": 2.0,
                "scale": 1.2,
            }]))
        };
        let empty_cards = json_bytes(&serde_json::json!([]));
        // 同名同类型 → 跳过
        let zip1 = craft_zip(&[
            ("cards.json", empty_cards.clone()),
            ("templates.json", tpl_json("taaa1111111111111", "角标一号")),
        ]);
        let r1 = store
            .diy_zip_import(&zip1, "a.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(r1.templates_imported, 0);
        assert!(r1
            .skipped
            .iter()
            .any(|s| s.reason.contains("同名同类型预设已存在")));
        // 同 id 不同名 → 跳过
        let zip2 = craft_zip(&[
            ("cards.json", empty_cards.clone()),
            ("templates.json", tpl_json(&tid, "角标二号")),
        ]);
        let r2 = store
            .diy_zip_import(&zip2, "b.zip", &mut rng, "2026-12-17T10:01:00Z")
            .unwrap();
        assert_eq!(r2.templates_imported, 0);
        assert!(r2.skipped.iter().any(|s| s.reason.contains("预设已存在")));
        let first = store.diy_template_get(&tid).unwrap().unwrap();
        assert_eq!(first.name, "角标一号", "同 id 不覆盖既有预设");
        // 新 id 新名 → 导入成功，"r,g,b" 字符串色值兼容
        let zip3 = craft_zip(&[
            ("cards.json", empty_cards),
            ("templates.json", tpl_json("tbbb2222222222222", "角标三号")),
        ]);
        let r3 = store
            .diy_zip_import(&zip3, "c.zip", &mut rng, "2026-12-17T10:02:00Z")
            .unwrap();
        assert_eq!(r3.templates_imported, 1);
        let got = store
            .diy_template_get("tbbb2222222222222")
            .unwrap()
            .unwrap();
        assert_eq!(got.color_rgb, Some([9, 8, 7]));
        assert_eq!(got.offset_x, 2.0);
        assert_eq!(got.scale, 1.2);
    }

    /// fix-B2 F1（A2）：zip 导入的模板 id 原本只判「非空 ≤40 字」即采用，
    /// `..` / 反斜杠 id 拼进 `diy/templates/{id}.{ext}` 可写到 DIY 根之外。
    /// 闸后：字符集外 id 一律重新发号（预设本体保留、reasons 记改号对照），
    /// 越界文件一个都不存在。
    #[test]
    fn zip_import_template_traversal_id_reissued() {
        let tmp = TempDb::new("ziptrav");
        let mut store = tmp.store();
        let mut rng = Rng::new(48);
        let zip = craft_zip(&[
            ("cards.json", json_bytes(&serde_json::json!([]))),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    { "id": "../../evil", "kind": "corner", "name": "穿越预设", "image": "a.png" },
                    { "id": "..\\evil2", "kind": "corner", "name": "反斜杠预设", "image": "b.png" },
                    { "id": "tABC123", "kind": "corner", "name": "大写预设" }
                ])),
            ),
            ("template-images/a.png", PNG_MAGIC.to_vec()),
            ("template-images/b.png", PNG_MAGIC.to_vec()),
        ]);
        let report = store
            .diy_zip_import(&zip, "trav.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(report.imported, 0);
        assert_eq!(report.templates_imported, 3, "预设本体保留，id 全部重发号");
        let tpls = store.diy_template_list().unwrap();
        assert_eq!(tpls.len(), 3);
        for t in &tpls {
            assert!(
                t.id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "重发号后 id 必须与发号字符集一致（小写字母数字）：{}",
                t.id
            );
            if let Some(rel) = &t.image_rel {
                assert!(
                    rel.starts_with("diy/templates/"),
                    "预设图只落 templates/ 下：{rel}"
                );
            }
        }
        assert!(
            report.reasons.contains_key("../../evil"),
            "改号对照进 reasons（键 = 包内旧 id）：{:?}",
            report.reasons
        );
        // 越界文件一个都不存在（原样拼路径会写出临时目录根的 evil.png / evil2.png）。
        assert!(!tmp.0.join("evil.png").exists(), "穿越写文件");
        assert!(!tmp.0.join("evil2.png").exists(), "反斜杠穿越写文件");
        // 图全部按新 id 挂在 templates/ 内（两张带图预设）。
        let tpl_dir = tmp.diy_dir().join("templates");
        let planted: Vec<String> = std::fs::read_dir(&tpl_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(planted.len(), 2, "只有两张合法命名预设图：{planted:?}");
    }

    /// fix-B2 F3（A2 / A4 F1）：删除 / 导出读侧的越界闸——库里的脏 image_rel
    /// （修前数据）只在 DIY 根目录内生效：删除不碰根外文件（库行照删），导出
    /// 不把根外文件打进包（干净卡 / templates/ 合法 rel 照常打包）。
    #[test]
    fn template_delete_and_export_contain_dirty_rel() {
        let tmp = TempDb::new("tdirty");
        let mut store = tmp.store();
        let mut rng = Rng::new(50);
        // 正常卡 + 图（导出对照）。
        let saved = store
            .diy_card_save(&make_card("干净卡"), None, &mut rng, "t")
            .unwrap();
        store
            .diy_image_put(&saved.code, &data_url(PNG_MAGIC))
            .unwrap();
        // 脏行直写（模拟修前入库的数据；现在的保存闸已拒新脏行）。
        let victim = tmp.0.join("victim.png");
        std::fs::write(&victim, b"victim").unwrap();
        store
            .write_tx(|conn| {
                conn.execute(
                    "INSERT INTO diy_templates(id, kind, name, image_rel, offset_x, offset_y, \
                     scale, created_at, updated_at) \
                     VALUES('tdirty0001', 'corner', '脏行', '../victim.png', 0, 0, 1, 't', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        store.diy_template_delete("tdirty0001").unwrap();
        assert!(
            store.diy_template_get("tdirty0001").unwrap().is_none(),
            "库行照删"
        );
        assert!(victim.exists(), "DIY 根目录之外的文件一律不碰");

        // 导出：卡与预设的脏 rel 不打包根外文件。
        let secret = tmp.0.join("secret.png");
        std::fs::write(&secret, b"secret").unwrap();
        let secret2 = tmp.0.join("secret2.png");
        std::fs::write(&secret2, b"secret2").unwrap();
        store
            .write_tx(|conn| {
                conn.execute(
                    "UPDATE diy_cards SET image_rel = '..\\secret.png' WHERE id = ?1",
                    params![saved.code],
                )?;
                conn.execute(
                    "INSERT INTO diy_templates(id, kind, name, image_rel, offset_x, offset_y, \
                     scale, created_at, updated_at) \
                     VALUES('tdirty0002', 'corner', '脏行二', '../secret2.png', 0, 0, 1, 't', 't')",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        // 干净预设（templates/ 子目录合法形态）照常导出。
        let tid = "tokay0001";
        store
            .diy_template_image_put(tid, &data_url(PNG_MAGIC))
            .unwrap();
        store
            .diy_template_save(
                &DiyTemplatePreset {
                    id: tid.to_owned(),
                    kind: DiyPresetKind::Corner,
                    name: "干净预设".to_owned(),
                    image_rel: Some(format!("diy/templates/{tid}.png")),
                    color_rgb: None,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    scale: 1.0,
                    text: None,
                    created_at: String::new(),
                    updated_at: String::new(),
                },
                "t",
            )
            .unwrap();
        let (icon_dir, _ger) = icons_dir("dirty");
        let bytes = store.diy_zip_export(&icon_dir).unwrap();
        let names = zip_names(&bytes);
        assert!(
            !names.contains("images/secret.png"),
            "卡脏 rel 不得把根外文件打进包：{names:?}"
        );
        assert!(
            !names.contains("template-images/secret2.png"),
            "预设脏 rel 不得把根外文件打进包：{names:?}"
        );
        assert!(
            names
                .iter()
                .any(|n| n.starts_with(&format!("images/{}.", saved.code))),
            "干净卡图照常打包（脏 rel 回落到码派生兜底）"
        );
        assert!(
            names.contains(&format!("template-images/{tid}.png")),
            "templates/ 子目录合法 rel 照常打包"
        );
        // 根外文件本体原样。
        assert_eq!(std::fs::read(&secret).unwrap(), b"secret");
        // 导出后删脏行预设：库行删、文件不碰。
        store.diy_template_delete("tdirty0002").unwrap();
        assert!(secret2.exists(), "删除侧同样不碰根外文件");
    }

    /// fix-B2 F3（A2）：templates.json 解析失败 / 非对象条目不再静默——逐处记
    /// skipped 且 partial = true；无预设段（文件缺失）仍是合法形态。
    #[test]
    fn zip_import_bad_templates_json_marks_partial() {
        let tmp = TempDb::new("badtpl");
        let mut store = tmp.store();
        let mut rng = Rng::new(51);
        // 坏 JSON：卡正常入库，预设整段记 skipped + partial。
        let zip = craft_zip(&[
            (
                "cards.json",
                json_bytes(&serde_json::json!([card_json(
                    "202612161200E001",
                    "坏预设包卡"
                )])),
            ),
            ("templates.json", b"{oops not json".to_vec()),
        ]);
        let r1 = store
            .diy_zip_import(&zip, "坏预设.zip", &mut rng, "2026-12-17T10:00:00Z")
            .unwrap();
        assert_eq!(r1.imported, 1);
        assert_eq!(r1.templates_imported, 0);
        assert!(r1.partial, "解析失败必须 partial");
        assert!(
            r1.skipped
                .iter()
                .any(|s| s.reason.contains("templates.json 解析失败")),
            "{:?}",
            r1.skipped
        );
        // 非对象条目：逐条记 skipped；好条目照常导入。
        let zip2 = craft_zip(&[
            ("cards.json", json_bytes(&serde_json::json!([]))),
            (
                "templates.json",
                json_bytes(&serde_json::json!([
                    "notanobject",
                    { "id": "tgood1111111111", "kind": "corner", "name": "好预设" }
                ])),
            ),
        ]);
        let r2 = store
            .diy_zip_import(&zip2, "混包.zip", &mut rng, "2026-12-17T10:01:00Z")
            .unwrap();
        assert_eq!(r2.templates_imported, 1);
        assert_eq!(r2.template_failures, 1, "非对象条目计失败");
        assert!(r2.partial);
        assert!(r2.skipped.iter().any(|s| s.reason.contains("条目不是对象")));
        // 无 templates.json = 合法形态（现状保持）。
        let zip3 = craft_zip(&[("cards.json", json_bytes(&serde_json::json!([])))]);
        let r3 = store
            .diy_zip_import(&zip3, "无预设.zip", &mut rng, "2026-12-17T10:02:00Z")
            .unwrap();
        assert!(!r3.partial);
        assert!(r3.skipped.is_empty());
    }
}
