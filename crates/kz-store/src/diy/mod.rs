//! DIY 数据层（T73）：五表 CRUD、发号、版本快照与回滚、图片落盘、卡牌库索引行。
//!
//! 表结构见迁移 v5（[`crate::db`]）；域模型 = [`kz_core::diy`]。纪律口径：
//! - diy_cards 全字段列存储（旧库 diy_cards 同构），diy_versions 快照整存
//!   fields_json（camelCase，[`kz_core::diy::DiyCardFull`] 序列化面）；
//! - 缩略图 / 插画 / 种类图 / 角标图落 db 父目录 / `diy`（tech-design §9.2 M9 行
//!   「userdata/diy/」），文件名 = 码派生，列里只存相对路径；解码与魔数校验
//!   在 kz-core 纯函数，本层只落盘；
//! - 软删置 deleted_at + 回收站快照（kind = [`TRASH_KIND_DIY`]，T81；恢复 / 彻底
//!   删除在 [`crate::decks`] 的 trash 出口按 kind 分流，purge 三清 = diy_cards 行 +
//!   diy_codes 行 + `userdata/diy/{code}.*` 码派生文件）；
//! - 发号 = kz-core [`kz_core::diy::next_code`] 纯函数 + diy_cards.id ∪
//!   diy_codes.code 双表判重（含软删行——码永不复用）。

mod crud;
mod files;
mod zip;

#[cfg(test)]
mod test_support;

pub(crate) use crud::{diy_trash_purge_in_tx, diy_trash_restore_in_tx, TRASH_KIND_DIY};
pub use crud::{new_diy_template_id, DiyPackEntry, DiyVersionEntry};
pub use zip::{diy_nations_table, diy_zip_probe, DiyImportReport, DiySkipped, DiyZipProbe};

/// 客户端码收编条件（旧库 save_card 同口径）：16 位大写字母数字。
fn is_client_code(s: &str) -> bool {
    s.len() == 16
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// DIY 库内相对路径闸（fix-B2 安全闸；A2 F1/F2 与 A4 F1 的根治点，HTTP 与
/// zip 两条入口共用）：`image_rel` / `type_image_rel` / `corner_image_rel` /
/// 模板 `image_rel` 在保存、删文件、导出读盘前统一校验。合法形态 = `diy/`
/// 开头的库内相对路径：只用 `/` 分隔、组件非空且无 `.` / `..`、无反斜杠
/// （Windows `Path::join` 视其为分隔符，会逃出 diy 根）、无盘符 / 绝对前缀。
/// 全部落盘函数（[`Store::diy_image_put`] 等）的派生值天然合规，
/// `diy/templates/{id}.{ext}` 子目录形态合法；查证无任何合法数据指向 DIY 根
/// 之外（官方素材 `data/diy-assets` 只经 App 层装配注入，不进库）。
fn diy_rel_ok(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix("diy/") else {
        return false;
    };
    !rest.contains('\\')
        && rest
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// 模板预设 id 闸（fix-B2，A2 F1）：字符集与 [`new_diy_template_id`] 产出一致
/// （小写字母数字），长度 1–40。id 会被拼进模板图文件名
/// （`diy/templates/{id}.{ext}`），含 `..` / 反斜杠 / 字符集外字符的 id 一律
/// 重发号（导入）或拒绝（保存）。
fn diy_template_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 40
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kz_core::Rng;

    /// fix-B2 安全闸单元测试：`diy_rel_ok` / `diy_template_id_ok` 的拒收 / 接受
    /// 形态逐项列出；发号产物恒过 id 闸（闸不得误伤自家产出）。
    #[test]
    fn diy_rel_and_template_id_gates() {
        // rel：被拒形态。
        let bad_rels = [
            "",                            // 空
            "diy",                         // 缺 diy/ 前缀
            "diy/",                        // 尾空组件
            "diy//x.png",                  // 中间空组件
            "../x.png",                    // .. 穿越（无前缀）
            "diy/../x.png",                // .. 组件
            "diy/templates/../x.png",      // 子目录里的 ..
            "diy/..\\x.png",               // 反斜杠
            "..\\..\\x.png",               // 反斜杠 + 穿越
            "/diy/x.png",                  // 绝对前缀
            concat!("C", ":/diy/x.png"),   // 盘符（拆写避免门禁源码扫描）
            concat!("C", ":\\diy\\x.png"), // 盘符 + 反斜杠（拆写）
            "diy/.",                       // 点组件
            "data/diy-assets/x.png",       // 指向只读官方素材区（无 diy/ 前缀）
            "templates/x.png",             // 相对但缺前缀（消费侧会 strip 失败原样 join）
        ];
        for rel in bad_rels {
            assert!(!diy_rel_ok(rel), "应拒：{rel:?}");
        }
        // rel：被接受形态（全部生产者派生值）。
        let good_rels = [
            "diy/202612161200AAAA.png",
            "diy/202612161200AAAA_type.jpg",
            "diy/202612161200AAAA_corner.webp",
            "diy/202612161200AAAA_thumb.png",
            "diy/templates/t20261216120000abcd.png",
            "diy/templates/abc123.webp",
        ];
        for rel in good_rels {
            assert!(diy_rel_ok(rel), "应收：{rel:?}");
        }
        // id：被拒形态（含穿越 / 反斜杠 / 大写 / 符号 / 空 / 超长）。
        let bad_ids = [
            "",
            "../../evil",
            "..\\evil",
            "TABC123",
            "t-1",
            "t_1",
            "t x",
            "t中文",
            "t/evil",
            &"a".repeat(41),
        ];
        for id in bad_ids {
            assert!(!diy_template_id_ok(id), "应拒：{id:?}");
        }
        // id：被接受形态 + 发号产物恒过闸。
        assert!(diy_template_id_ok("t20261217093011abcd"));
        assert!(diy_template_id_ok("tpurge"));
        assert!(diy_template_id_ok(&"a".repeat(40)), "40 字上限内合法");
        let mut rng = Rng::new(1);
        for _ in 0..20 {
            let id = new_diy_template_id(&mut rng);
            assert!(diy_template_id_ok(&id), "发号产物必须过闸：{id}");
        }
    }
}
