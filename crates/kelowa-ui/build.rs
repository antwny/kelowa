//! Link-time compatibility shim.
//!
//! GPUI's Linux platform links against `libxkbcommon-x11`, which some
//! distributions ship as a runtime-only package (`libxkbcommon-x11-0`)
//! without the `libxkbcommon-x11.so` development symlink. When only the
//! versioned library exists we point the linker at it from `OUT_DIR` instead
//! of requiring a system-wide package install.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
        || std::env::var("TARGET") != std::env::var("HOST")
    {
        return;
    }
    let candidates = [
        "/usr/lib/libxkbcommon-x11.so",
        "/usr/lib64/libxkbcommon-x11.so",
        "/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so",
        "/usr/lib/aarch64-linux-gnu/libxkbcommon-x11.so",
        "/lib/x86_64-linux-gnu/libxkbcommon-x11.so",
    ];
    if candidates.iter().any(|p| std::path::Path::new(p).exists()) {
        return;
    }
    let versioned = [
        "/usr/lib/libxkbcommon-x11.so.0",
        "/usr/lib64/libxkbcommon-x11.so.0",
        "/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0",
        "/usr/lib/aarch64-linux-gnu/libxkbcommon-x11.so.0",
        "/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0",
    ];
    let Some(source) = versioned.iter().find(|p| std::path::Path::new(p).exists()) else {
        println!(
            "cargo:warning=libxkbcommon-x11 was not found. Install the development package \
             (libxkbcommon-x11-dev) to build Kelowa Store."
        );
        return;
    };
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let link = out.join("libxkbcommon-x11.so");
    let _ = std::fs::remove_file(&link);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        if symlink(source, &link).is_ok() {
            println!("cargo:rustc-link-search=native={}", out.display());
        }
    }
}
