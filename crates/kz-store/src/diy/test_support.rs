//! DIY 数据层共享测试夹具（仅 `cfg(test)` 编译）。
// ============================================================================
// 测试（临时库 = std::env::temp_dir + pid/纳秒防撞 + Drop guard 改名即删；
// CARGO_TARGET_TMPDIR 仅集成测试目标可用，同文件 tests 模块取不到，故用
// user_db.rs 先例目录；guard 逻辑照 kz-app store_harness 同款先改名再删）
// ============================================================================

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use kz_core::diy::DiyCardFull;

use crate::db::Store;

/// 每测试独立临时目录；drop 时先改名再删（SQLite 句柄未释放时删除失败也只留
/// 在系统临时目录，不再拖垮后续打开）。
pub(super) struct TempDb(pub(super) PathBuf);

impl TempDb {
    pub(super) fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("kz-store-diy-{}-{tag}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub(super) fn db_path(&self) -> PathBuf {
        self.0.join("user.db")
    }

    pub(super) fn store(&self) -> Store {
        Store::open(&self.db_path()).unwrap()
    }

    pub(super) fn diy_dir(&self) -> PathBuf {
        self.0.join("diy")
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let dead = self.0.with_file_name(format!(
            "{}-dead",
            self.0.file_name().unwrap_or_default().to_string_lossy()
        ));
        if std::fs::rename(&self.0, &dead).is_ok() {
            let _ = std::fs::remove_dir_all(dead);
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// 测试编码器（实现方向 = kz-core 解码严格字母表口径；生产无需编码）。
pub(super) fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let pad = 3 - chunk.len();
        let chars: String = (0..4 - pad)
            .map(|i| T[((n >> (18 - i * 6)) & 63) as usize] as char)
            .collect();
        out.push_str(&chars);
        for _ in 0..pad {
            out.push('=');
        }
    }
    out
}

pub(super) fn data_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", b64(bytes))
}

pub(super) fn make_card(name: &str) -> DiyCardFull {
    DiyCardFull {
        name: name.to_owned(),
        ..DiyCardFull::default()
    }
}
