//! Windows 交付与开发构建共用的路径和单实例入口。
//!
//! 用户目录解析顺序：`KARZS_USER_DIR` 环境变量最优先；否则开发构建 = 仓库
//! `local/userdata`，便携版 = exe 旁 `userdata`，安装版 = `%LOCALAPPDATA%\Karzsland\userdata`。
//! 后三者按 [`pick_user_dir`] 二选一：新目录存在 → 用新；旧目录（旧名
//! `用户数据_user`）存在 → 沿用旧目录（**不迁移数据**）；都没有 → 新建新目录。
use anyhow::{bail, Context, Result};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[derive(Debug)]
pub(crate) struct Paths {
    pub data: PathBuf,
    pub assets: PathBuf,
    pub user: PathBuf,
    packaged: bool,
}

fn resolve(
    dir: &Path,
    dev: bool,
    portable: bool,
    local: Option<PathBuf>,
    user: Option<PathBuf>,
) -> Result<Paths> {
    let data = if dev {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    } else {
        dir.join("data")
    };
    let assets = if dev {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets")
    } else {
        dir.join("assets")
    };
    let user = if let Some(path) = user {
        path
    } else if dev {
        // 开发构建：仓库 local/userdata（旧仓根 用户数据_user/ 已迁空，不再使用）。
        crate_data(&data).join("../local/userdata")
    } else if portable {
        pick_user_dir(&dir.join("userdata"), &dir.join("用户数据_user"))
    } else {
        let base = local
            .filter(|p| p.is_absolute())
            .context("无法定位 LOCALAPPDATA，请检查当前 Windows 用户配置或设置 KARZS_USER_DIR")?;
        pick_user_dir(
            &base.join("Karzsland/userdata"),
            &base.join("Karzsland/用户数据_user"),
        )
    };
    Ok(Paths {
        data,
        assets,
        user,
        packaged: !dev,
    })
}

fn crate_data(default: &Path) -> PathBuf {
    env::var_os("KARZS_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| default.to_owned())
}

/// 用户目录二选一：新目录存在 → 新；否则旧目录存在 → 旧（旧版数据原地续用，
/// 不做迁移）；都没有 → 新。纯函数，供便携版与安装版共用。
fn pick_user_dir(new: &Path, old: &Path) -> PathBuf {
    let exists = |p: &Path| p.try_exists().unwrap_or(false);
    if exists(new) {
        return new.to_path_buf();
    }
    if exists(old) {
        return old.to_path_buf();
    }
    new.to_path_buf()
}

static ROOTS: OnceLock<Paths> = OnceLock::new();

pub(crate) fn paths() -> &'static Paths {
    // 测试和工具直接使用库入口，不经桌面启动流程。
    ROOTS.get_or_init(|| {
        resolve(
            Path::new("."),
            true,
            false,
            None,
            env::var_os("KARZS_USER_DIR").map(Into::into),
        )
        .expect("开发路径无需 LOCALAPPDATA")
    })
}

pub fn initialize() -> Result<()> {
    let exe = env::current_exe()?;
    let dir = exe.parent().context("无法定位程序目录")?;
    let portable = dir
        .join("portable.flag")
        .try_exists()
        .context("无法读取便携版标记，请检查目录权限")?;
    // 只允许本仓 Cargo 的原位产物走开发路径，发行目录即使缺少 data 也不能回读源码。
    let dev = !portable
        && !dir.join("data").exists()
        && dir.parent().is_some_and(|p| {
            p == Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap_or(Path::new("."))
                .join("target")
        });
    let roots = resolve(
        dir,
        dev,
        portable,
        env::var_os("LOCALAPPDATA").map(Into::into),
        env::var_os("KARZS_USER_DIR").map(Into::into),
    )?;
    ROOTS
        .set(roots)
        .map_err(|_| anyhow::anyhow!("运行目录已经初始化"))
}

pub fn check_resources() -> Result<()> {
    if !paths().packaged {
        return Ok(());
    }
    let data = crate::app::data_root();
    for path in [
        data.join("cards.zip"),
        data.join("ai-index/counts.json"),
        data.join("diy-assets/placeholder.jpg"),
        data.join("diy-assets/fonts/Roboto-Black.ttf"),
        crate::app::icon_dir().join("eng.png"),
        crate::app::font_dir().join("SourceHanSansSC-Regular.subset.ttf"),
        crate::app::font_dir().join("SourceHanSansSC-Medium.subset.ttf"),
        crate::app::home_shots_dir().join("cards.png"),
    ] {
        if !path.is_file() {
            bail!(
                "缺少运行资源 {}，请完整解压便携包或重新安装。",
                path.display()
            );
        }
    }
    if !data.join("diy-assets/CardMake").is_dir() {
        bail!("缺少 DIY 卡面素材，请完整解压或重新安装。");
    }
    Ok(())
}

/// 独占写入直至进程退出，崩溃时系统自动释放，不依赖删除锁文件。
pub fn acquire(root: &Path) -> Result<Option<File>> {
    fs::create_dir_all(root)?;
    let path = root.join("instance.lock");
    let mut options = File::options();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ，允许后启动者读取 PID。
    }
    let mut lock = match options.open(&path) {
        Ok(f) => f,
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(32) => {
            wake(&path);
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
    };
    #[cfg(not(windows))]
    match lock.try_lock() {
        Ok(()) => (),
        Err(fs::TryLockError::WouldBlock) => return Ok(None),
        Err(fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    lock.set_len(0)?;
    write!(lock, "{}", std::process::id())?;
    Ok(Some(lock))
}

#[cfg(windows)]
pub fn window_class(pid: u32) -> String {
    format!("Karzsland.Main.{pid}")
}

#[cfg(windows)]
fn wake(path: &Path) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some(pid) = fs::read_to_string(path).ok().and_then(|s| s.parse().ok()) else {
        return;
    };
    let class: Vec<_> = window_class(pid).encode_utf16().chain([0]).collect();
    // SAFETY: UTF-16 以零结尾，句柄只借用，失效时系统返回失败。
    unsafe {
        let hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
        if !hwnd.is_null() {
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packages_isolate_and_move() -> Result<()> {
        let base = env::temp_dir();
        let dir = base.join("中文 路径");
        let a = resolve(&dir, false, false, Some(base.clone()), None)?;
        let b = resolve(&dir, false, true, None, None)?;
        assert_eq!(a.user, base.join("Karzsland/userdata"));
        assert_eq!(a.data, b.data);
        assert_eq!(b.assets, dir.join("assets"));
        assert_eq!(b.user, dir.join("userdata"));
        let moved = resolve(&base, false, true, None, None)?;
        assert_ne!(b.user, moved.user);
        assert!(resolve(&dir, false, false, None, None).is_err());
        assert_eq!(
            resolve(&dir, false, false, None, Some(base.clone()))?.user,
            base
        );
        Ok(())
    }
    #[test]
    fn user_dir_picks_new_then_old() -> std::io::Result<()> {
        let base = env::temp_dir().join(format!("kz-userdir-{}", std::process::id()));
        let new = base.join("userdata");
        let old = base.join("用户数据_user");
        let _ = fs::remove_dir_all(&base);
        // 都不存在 → 新目录。
        assert_eq!(pick_user_dir(&new, &old), new);
        // 只有旧目录 → 沿用旧目录，不迁移。
        fs::create_dir_all(&old)?;
        assert_eq!(pick_user_dir(&new, &old), old);
        // 新目录也在 → 新目录优先。
        fs::create_dir_all(&new)?;
        assert_eq!(pick_user_dir(&new, &old), new);
        fs::remove_dir_all(&base)?;
        Ok(())
    }
    #[test]
    fn same_user_exclusive_until_drop() -> Result<()> {
        let root = env::temp_dir().join(format!("kz-lock-{}", std::process::id()));
        let first = acquire(&root)?.context("首次锁")?;
        assert!(acquire(&root)?.is_none());
        drop(first);
        assert!(acquire(&root)?.is_some());
        fs::remove_file(root.join("instance.lock"))?;
        fs::remove_dir(root)?;
        Ok(())
    }
}
