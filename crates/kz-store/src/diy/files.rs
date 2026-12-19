//! DIY 数据层 · 文件落盘（T73）：`diy/` 根目录派生，插画 / 缩略 / 种类图 / 角标图 /
//! 预设图写盘、码派生文件清理、缩略存在性回填。解码与魔数校验在 kz-core 纯函数，
//! 本模块只落盘。行读写在 [`super::crud`]，zip 导入导出在 [`super::zip`]。

use std::path::PathBuf;

use kz_core::diy::{DiyCardFull, DiySideImage};

use crate::db::{Error, Result, Store};

impl Store {
    /// DIY 文件根 = db 父目录 / `diy`（与 tech-design「userdata/diy/」同源定位，
    /// images_root 同法；db.rs 白名单限迁移分支，故在此派生）。
    pub(super) fn diy_root(&self) -> PathBuf {
        self.db_path()
            .parent()
            .map(|p| p.join("diy"))
            .unwrap_or_else(|| PathBuf::from("diy"))
    }

    /// 清 DIY 卡的码派生文件（T81 回收站彻底删除：事务提交后调用，boards 图片目录
    /// 整删同款纪律）。五类 = 插画 `{code}.{ext}` / 缩略 `{code}_thumb.*` / 种类
    /// `{code}_type.*` / 角标 `{code}_corner.*`（扩展随落盘格式 png/jpg/webp）。
    /// 按**词干精确比对**——码是 16 位定长，前缀匹配会误删 `{code}…` 开头的他卡文件；
    /// 失败仅日志不阻断（同 [`remove_prefixed`] 纪律）。
    pub fn remove_diy_card_files(&self, code: &str) {
        let stems = [
            code.to_owned(),
            format!("{code}_thumb"),
            format!("{code}_type"),
            format!("{code}_corner"),
        ];
        let Ok(rd) = std::fs::read_dir(self.diy_root()) else {
            return;
        };
        for entry in rd.flatten() {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((stem, _)) = name.rsplit_once('.') else {
                continue;
            };
            if stems.iter().any(|s| *s == stem) {
                if let Err(e) = std::fs::remove_file(entry.path()) {
                    tracing::warn!(error = %e, file = %entry.path().display(), "DIY 文件清理失败");
                }
            }
        }
    }

    /// 成品缩略存在性 → thumb_rel（旧库 _fields 同口径：文件在才给路径；
    /// thumb 按码命名，无插画也能有缩略）。
    pub(super) fn fill_thumb(&self, card: &mut DiyCardFull) {
        let file = self.diy_root().join(format!("{}_thumb.png", card.code));
        if file.exists() {
            card.thumb_rel = Some(format!("diy/{}_thumb.png", card.code));
        }
    }

    // ========================================================================
    // 图片落盘（解码 + 魔数校验在 kz-core 纯函数；本层只落盘）
    // ========================================================================

    /// 插画落盘：`diy/{code}.{ext}`；同码旧扩展文件先清（旧库 save_image 同口径）。
    /// 返回相对路径 `diy/{code}.{ext}`。解码 / 魔数 / 尺寸校验错误 → [`Error::Rule`]。
    pub fn diy_image_put(&mut self, code: &str, data_url: &str) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{code}."));
        let name = format!("{code}.{ext}");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 成品缩略落盘：`diy/{code}_thumb.png`（旧库 _save_thumb 同口径：固定 png 名，
    /// 内容原样写，重传覆盖）。返回 `diy/{code}_thumb.png`。
    pub fn diy_thumb_put(&mut self, code: &str, data_url: &str) -> Result<String> {
        let (bytes, _ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        let name = format!("{code}_thumb.png");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 预设应用后的种类 / 角标图：`diy/{code}_{type|corner}.{ext}`（旧库
    /// _save_side_image 同口径：先清旧扩展再写，复制到卡名下——删预设不影响卡）。
    pub fn diy_side_image_put(
        &mut self,
        code: &str,
        side: DiySideImage,
        data_url: &str,
    ) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root();
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{code}_{}.", side.suffix()));
        let name = format!("{code}_{}.{}", side.suffix(), ext);
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/{name}"))
    }

    /// 预设图落盘：`diy/templates/{id}.{ext}`（旧库 save_template 同口径：先清旧
    /// 扩展再写）。返回 `diy/templates/{id}.{ext}`。
    pub fn diy_template_image_put(&mut self, id: &str, data_url: &str) -> Result<String> {
        let (bytes, ext) =
            kz_core::diy::decode_image(data_url).map_err(|e| Error::Rule(e.to_string()))?;
        let dir = self.diy_root().join("templates");
        std::fs::create_dir_all(&dir)?;
        remove_prefixed(&dir, &format!("{id}."));
        let name = format!("{id}.{ext}");
        std::fs::write(dir.join(&name), bytes)?;
        Ok(format!("diy/templates/{name}"))
    }
}

/// 删除 `dir` 里以 `prefix` 开头的旧图（旧库 glob 清旧口径）；失败仅日志不阻断
/// （图落盘非事务路径，同 boards 备份纪律）。
pub(super) fn remove_prefixed(dir: &std::path::Path, prefix: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if entry.file_name().to_string_lossy().starts_with(prefix) {
            if let Err(e) = std::fs::remove_file(entry.path()) {
                tracing::warn!(error = %e, file = %entry.path().display(), "DIY 旧图清理失败");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diy::test_support::{data_url, make_card, TempDb};
    use kz_core::Rng;

    /// T81 purge 文件清理：五类码派生文件按词干精确清（含换扩展变体），他卡文件
    /// 与预设图不动；软删 / 恢复不动文件（boards 同口径）。
    #[test]
    fn trash_purge_removes_code_files_only() {
        let tmp = TempDb::new("purge-files");
        let mut store = tmp.store();
        let mut rng = Rng::new(32);
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let a = store
            .diy_card_save(&make_card("清文件卡"), None, &mut rng, "t")
            .unwrap();
        let b = store
            .diy_card_save(&make_card("他卡"), None, &mut rng, "t")
            .unwrap();
        // A 卡四类 + 换扩展变体；B 卡一枚缩略（不应被误删——词干精确比对）；
        // 预设图在 templates/ 子目录（purge 只清 diy 根，模板删除另有出口）。
        store.diy_image_put(&a.code, &data_url(&png)).unwrap();
        store.diy_thumb_put(&a.code, &data_url(&png)).unwrap();
        store
            .diy_side_image_put(&a.code, DiySideImage::Type, &data_url(&png))
            .unwrap();
        store
            .diy_side_image_put(
                &a.code,
                DiySideImage::Corner,
                &data_url(&[0xFFu8, 0xD8, 0xFF, 0xE0]),
            )
            .unwrap();
        store.diy_thumb_put(&b.code, &data_url(&png)).unwrap();
        store
            .diy_template_image_put("tpurge", &data_url(&png))
            .unwrap();
        let dir = tmp.diy_dir();
        assert!(dir.join(format!("{}.png", a.code)).exists());
        // 软删 / 恢复：文件不动
        store.diy_card_soft_delete(&a.code, "t1").unwrap();
        assert!(dir.join(format!("{}.png", a.code)).exists());
        store.trash_restore(&a.code).unwrap();
        store.diy_card_soft_delete(&a.code, "t2").expect("再软删");
        store.trash_purge(&a.code).unwrap();
        // A 卡五类文件全清（png/jpg 变体都在词干口径内）
        for f in [
            format!("{}.png", a.code),
            format!("{}_thumb.png", a.code),
            format!("{}_type.png", a.code),
            format!("{}_corner.jpg", a.code),
            format!("{}.webp", a.code), // 不存在也安全
        ] {
            assert!(!dir.join(&f).exists(), "{f} 应被清");
        }
        // 他卡文件与预设图完好
        assert!(dir.join(format!("{}_thumb.png", b.code)).exists());
        assert!(dir.join("templates/tpurge.png").exists());
    }

    #[test]
    fn image_put_lifecycle() {
        let tmp = TempDb::new("img");
        let mut store = tmp.store();
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let jpg = [0xFFu8, 0xD8, 0xFF, 0xE0];
        // 插画：落盘 + 相对路径
        let rel = store
            .diy_image_put("202612161200AAAA", &data_url(&png))
            .unwrap();
        assert_eq!(rel, "diy/202612161200AAAA.png");
        assert!(tmp.diy_dir().join("202612161200AAAA.png").exists());
        // 换格式重传 → 旧扩展清掉（旧库 save_image 同口径）
        let rel2 = store
            .diy_image_put("202612161200AAAA", &data_url(&jpg))
            .unwrap();
        assert_eq!(rel2, "diy/202612161200AAAA.jpg");
        assert!(!tmp.diy_dir().join("202612161200AAAA.png").exists());
        // 缩略 / 种类 / 角标 / 预设图
        assert_eq!(
            store
                .diy_thumb_put("202612161200AAAA", &data_url(&png))
                .unwrap(),
            "diy/202612161200AAAA_thumb.png"
        );
        assert_eq!(
            store
                .diy_side_image_put("202612161200AAAA", DiySideImage::Type, &data_url(&jpg))
                .unwrap(),
            "diy/202612161200AAAA_type.jpg"
        );
        assert_eq!(
            store
                .diy_side_image_put("202612161200AAAA", DiySideImage::Corner, &data_url(&jpg))
                .unwrap(),
            "diy/202612161200AAAA_corner.jpg"
        );
        assert_eq!(
            store
                .diy_template_image_put("t20261216120000abcd", &data_url(&png))
                .unwrap(),
            "diy/templates/t20261216120000abcd.png"
        );
        assert!(tmp
            .diy_dir()
            .join("templates/t20261216120000abcd.png")
            .exists());
        // 伪造魔数 / 超 8MB → 拒
        assert!(store.diy_image_put("x", &data_url(b"MZ")).is_err());
        let mut big = vec![0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        big.resize(8 * 1024 * 1024 + 1, 0);
        assert!(store.diy_image_put("y", &data_url(&big)).is_err());
        // 缩略按文件存在性填充到 get / 索引行
        let saved = store
            .diy_card_save(&make_card("有图卡"), None, &mut Rng::new(9), "t")
            .unwrap();
        store.diy_thumb_put(&saved.code, &data_url(&png)).unwrap();
        let got = store.diy_card_get(&saved.code).unwrap().unwrap();
        assert_eq!(
            got.thumb_rel.as_deref(),
            Some(format!("diy/{}_thumb.png", saved.code).as_str())
        );
        let idx = store.list_cards_for_index().unwrap();
        assert_eq!(idx.len(), 1);
        assert_eq!(idx[0].thumb_rel, format!("diy/{}_thumb.png", saved.code));
    }
}
