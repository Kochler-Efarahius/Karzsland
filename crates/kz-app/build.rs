use std::{env, fs, path::PathBuf, process::Command};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/Karzsland.ico");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("TARGET").is_ok_and(|t| !t.ends_with("windows-msvc")) {
        return Ok(());
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let version = env!("CARGO_PKG_VERSION");
    let nums = version
        .split('-')
        .next()
        .unwrap_or(version)
        .replace('.', ",");
    fs::write(
        out.join("app.rc"),
        format!(
            r#"
1 ICON "assets/Karzsland.ico"
1 VERSIONINFO
FILEVERSION {nums},0
PRODUCTVERSION {nums},0
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "080404B0"
        BEGIN
            VALUE "FileDescription", "Karzsland\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "OriginalFilename", "Karzsland.exe\0"
            VALUE "ProductName", "Karzsland\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0804, 1200
    END
END
"#
        ),
    )?;
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let bin = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            fs::read_dir(bin)
                .ok()?
                .flatten()
                .map(|v| v.path().join("x64/rc.exe"))
                .filter(|f| f.is_file())
                .max()
        })
        .unwrap_or_else(|| "rc.exe".into());
    let res = out.join("app.res");
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(out.join("app.rc"))
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other(
            "Windows SDK rc.exe 编译图标和版本信息失败",
        ));
    }
    println!("cargo:rustc-link-arg-bin=karzsland={}", res.display());
    Ok(())
}
