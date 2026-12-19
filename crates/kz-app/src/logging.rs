//! tracing 日志装配（T26 步骤 5）：`userdata/logs/`（旧名 `用户数据_user` 存在则沿用），
//! 单文件 5MB 轮转，保留 5 份。
//! subscriber 在 bin（main.rs）装配；kz-store 只发事件（tracing 门面），分层解耦。
//!
//! 轮转自写（tracing-appender 只支持按时间轮转，不支持大小——决策 #22 指名 5MB）。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const KEEP_FILES: usize = 5;

/// 只在 bin 调一次（GUI 主路径；serve 分流在其之前 return，天然不装）。
pub fn init(logs_dir: &Path) {
    let _ = std::fs::create_dir_all(logs_dir);
    let writer = SyncWriter(Arc::new(Mutex::new(LogWriter {
        dir: logs_dir.to_path_buf(),
        cur: None,
    })));
    let subscriber = tracing_subscriber::fmt()
        .with_writer(writer)
        .with_max_level(tracing::Level::INFO)
        .finish();
    // 重复 init 是程序错误（bin 只有一处调用），静默容忍以防测试环境重复装配
    let _ = tracing::subscriber::set_global_default(subscriber);
}

/// 打开序号 +1 的新日志文件；删最老留 [`KEEP_FILES`] 份。
fn rotate(dir: &Path, seq: u64) -> std::io::Result<(PathBuf, File)> {
    let name = format!("karzsland-{seq:04}.log");
    let path = dir.join(&name);
    // 清旧的：同前缀按名排序（= 序号序）
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("karzsland-") && n.ends_with(".log"))
        .collect();
    names.sort();
    while names.len() >= KEEP_FILES {
        let oldest = names.remove(0);
        let _ = std::fs::remove_file(dir.join(oldest));
    }
    Ok((path.clone(), File::create(path)?))
}

struct LogWriter {
    dir: PathBuf,
    /// (seq, 已写字节数, 文件)
    cur: Option<(u64, u64, File)>,
}

impl Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let need = buf.len() as u64;
        let full = matches!(&self.cur, Some((_, len, _)) if len + need > MAX_BYTES);
        if full {
            let seq = self.cur.as_ref().map(|(s, _, _)| *s).unwrap_or(0);
            if let Some((_, _, f)) = &mut self.cur {
                let _ = f.flush();
            }
            self.cur = Some((seq + 1, 0, rotate(&self.dir, seq + 1)?.1));
        } else if self.cur.is_none() {
            self.cur = Some((1, 0, rotate(&self.dir, 1)?.1));
        }
        let (_, len, file) = self.cur.as_mut().expect("上方必已初始化");
        let n = file.write(buf)?;
        *len += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some((_, _, f)) = &mut self.cur {
            f.flush()?;
        }
        Ok(())
    }
}

/// `MakeWriter` 薄包装（官方 `MutexGuardWriter` 字段私有不可外部构造；
/// `Arc<Mutex<W>>` 需 `&W: Write` 不满足——自写 15 行直达）。
struct SyncWriter(Arc<Mutex<LogWriter>>);

/// 持锁期间的 `io::Write` 视图。
struct GuardWriter<'a>(std::sync::MutexGuard<'a, LogWriter>);

impl Write for GuardWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for SyncWriter {
    type Writer = GuardWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        GuardWriter(self.0.lock().expect("日志写锁毒化"))
    }
}
