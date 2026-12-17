//! A6 审计 F2：官方数据加载是可测函数（`load_official` 返回 `Result`），bin 侧不再
//! `expect` 崩线程（release 无控制台 = 静默死亡）。本文件锁两件事：数据目录缺失时
//! 返回错误而不是 panic；真实 `data/` 正常构建。进程退出 / 对话框分支无法自动化
//! （审计口径：人工验证项进验收清单）。

use std::path::Path;

#[test]
fn load_official_missing_dir_is_err_and_real_data_dir_is_ok() {
    // 缺失目录：KARZS_DATA_DIR 指到不存在的地方 → 打开 cards.jsonl 失败 → Err。
    let temp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let missing = temp.join(format!("kz-b4a-missing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&missing);
    // SAFETY: nextest 每条测试独立进程，本二进制仅此一条测试，无并发读者。
    unsafe { std::env::set_var("KARZS_DATA_DIR", &missing) };
    let err = kz_app::app::load_official().expect_err("数据目录缺失必须返回错误而不是 panic");
    assert!(
        format!("{err:#}").contains("cards.jsonl"),
        "错误应指明缺失的数据文件，实测：{err:#}"
    );

    // 对照：真实 data/（测试运行的前提目录，只读）→ 正常构建、卡表非空。
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    unsafe { std::env::set_var("KARZS_DATA_DIR", &real) };
    let data = kz_app::app::load_official().expect("真实数据目录应加载成功");
    assert!(!data.cards.is_empty(), "真实数据应有卡");
}
