//! 在 Windows 上把 assets/app.ico 编译进 exe 的 PE 资源，
//! 让资源管理器、任务栏和快捷方式显示自定义图标。
//! 找不到 rc.exe 时只告警、不阻断构建（可用 RC_EXE 指定路径）。

use std::path::{Path, PathBuf};

fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RC_EXE") {
        if Path::new(&p).is_file() {
            return Some(PathBuf::from(p));
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join("rc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let base = std::env::var("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Program Files (x86)"));
    let kits = base.join("Windows Kits").join("10").join("bin");
    if let Ok(entries) = std::fs::read_dir(&kits) {
        let mut versions: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            let p = v.join("x64").join("rc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let Some(rc) = find_rc() else {
        println!("cargo:warning=未找到 rc.exe，跳过 exe 图标资源嵌入（可用 RC_EXE 指定路径）");
        return;
    };

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = out.join("app.rc");
    let res_file = out.join("app.res");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico = manifest
        .join("assets")
        .join("app.ico")
        .to_string_lossy()
        .replace('\\', "/");

    if let Err(e) = std::fs::write(&rc_file, format!("1 ICON \"{ico}\"\n")) {
        println!("cargo:warning=写入 rc 文件失败：{e}，跳过 exe 图标资源嵌入");
        return;
    }

    match std::process::Command::new(&rc)
        .arg(format!("/fo{}", res_file.display()))
        .arg(&rc_file)
        .status()
    {
        Ok(status) if status.success() && res_file.is_file() => {
            println!("cargo:rustc-link-arg-bins={}", res_file.display());
        }
        Ok(status) => println!("cargo:warning=rc.exe 执行失败：{status}，跳过 exe 图标资源嵌入"),
        Err(e) => println!("cargo:warning=无法运行 rc.exe：{e}，跳过 exe 图标资源嵌入"),
    }
}
