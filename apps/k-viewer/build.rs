//! Compiles `assets/k-viewer.rc` with Windows SDK `rc.exe` and links the icon
//! resource (ID 1) into `k-viewer.exe` so Explorer, taskbar, Alt+Tab, and GPUI
//! (`gpui_platform_windows::load_icon`) all display the custom icon.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Some(p) = env::var_os("GPUI_RC_PATH") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    if let Some(fxc) = env::var_os("GPUI_FXC_PATH") {
        let fxc_path = PathBuf::from(fxc);
        if let Some(parent) = fxc_path.parent() {
            let cand = parent.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits_root) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest);
        }
    }

    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/k-viewer.ico");
    println!("cargo:rerun-if-changed=assets/k-viewer.rc");
    println!("cargo:rerun-if-env-changed=GPUI_RC_PATH");
    println!("cargo:rerun-if-env-changed=GPUI_FXC_PATH");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let rc_exe = find_rc_exe()
        .expect("Windows SDK rc.exe not found (set GPUI_RC_PATH or install Windows 10/11 SDK)");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc_file = manifest_dir.join("assets").join("k-viewer.rc");
    let res_file = out_dir.join("k-viewer.res");

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", rc_exe.display()));
    assert!(
        status.success(),
        "rc.exe failed with status {status} for {}",
        rc_file.display()
    );

    println!("cargo:rustc-link-arg-bin=k-viewer={}", res_file.display());
}
