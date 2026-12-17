//! T26 设置存取：改了重启（重开库）还在；校验拒绝非法值。

mod common;

use common::temp_dir;
use kz_core::setting_keys as keys;
use kz_store::Store;

#[test]
fn settings_survive_reopen_and_reject_bad_values() {
    let dir = temp_dir("settings");
    let path = dir.join("user.db");

    // 写入 + 整键覆盖（T82：EXPORT_DEFAULT 改三档字符串档位，bool 往返换 CONFIRM_DELETE_DECK）
    {
        let mut store = Store::open(&path).unwrap();
        assert!(matches!(
            store.setting_set(keys::CONFIRM_DELETE_DECK, "false"),
            Ok(())
        ));
        assert!(matches!(
            store.setting_set(keys::CONFIRM_DELETE_DECK, "true"),
            Ok(())
        ));
        // T82 新形状：EXPORT_DEFAULT = "code" | "image" | "both"（JSON 字符串）
        assert!(matches!(
            store.setting_set(keys::EXPORT_DEFAULT, "\"both\""),
            Ok(())
        ));
        store.setting_set(keys::DIY_CAP, "3").unwrap();
        // 非法值 / 未知键一律拒绝
        assert!(matches!(
            store.setting_set(keys::CONFIRM_DELETE_DECK, "1"),
            Err(kz_store::Error::InvalidSetting(_))
        ));
        // 旧 bool 形状对 EXPORT_DEFAULT 必拒（T82 改档位后的形状锁）
        assert!(matches!(
            store.setting_set(keys::EXPORT_DEFAULT, "true"),
            Err(kz_store::Error::InvalidSetting(_))
        ));
        assert!(matches!(
            store.setting_set("no_such_key", "1"),
            Err(kz_store::Error::InvalidSetting(_))
        ));
        // 键位表写入（合法）
        store
            .setting_set(keys::SHORTCUTS, r#"{"new_deck":["N"]}"#)
            .unwrap();
    }

    // 重开（「重启」口径）+ 类型化读取（含缺省兜底）
    {
        let store = Store::open(&path).unwrap();
        assert!(store
            .setting_get_typed::<bool>(keys::CONFIRM_DELETE_DECK)
            .unwrap());
        assert_eq!(
            store
                .setting_get_typed::<String>(keys::EXPORT_DEFAULT)
                .unwrap(),
            "both"
        );
        assert_eq!(store.setting_get_typed::<u8>(keys::DIY_CAP).unwrap(), 3);
        let sc = store
            .setting_get_typed::<std::collections::BTreeMap<String, Vec<String>>>(keys::SHORTCUTS)
            .unwrap();
        assert_eq!(sc["new_deck"], vec!["N"]);
        // 从未写过的键 → kz-core 缺省值兜底
        assert!(store
            .setting_get_typed::<bool>(keys::CONFIRM_DELETE_CARD)
            .unwrap());
        assert_eq!(
            store
                .setting_get_typed::<Option<String>>(keys::FONT_PATH)
                .unwrap(),
            None
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}
