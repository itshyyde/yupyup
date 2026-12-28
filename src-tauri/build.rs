use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=native/macos/yupyup-capture.swift");

    #[cfg(target_os = "macos")]
    compile_macos_capture_helper();

    tauri_build::build()
}

#[cfg(target_os = "macos")]
fn compile_macos_capture_helper() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let swift_src = manifest_dir.join("native/macos/yupyup-capture.swift");
    if !swift_src.exists() {
        return;
    }

    let bin_dir = manifest_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).expect("failed to create src-tauri/bin");
    let out_bin = bin_dir.join("yupyup-capture");

    let status = Command::new("swiftc")
        .args([
            "-O",
            "-parse-as-library",
            "-framework",
            "AppKit",
            "-framework",
            "ScreenCaptureKit",
            "-framework",
            "Vision",
            "-framework",
            "CoreMedia",
            "-framework",
            "CoreVideo",
            "-framework",
            "CoreImage",
            "-framework",
            "Accelerate",
            "-framework",
            "AVFoundation",
            "-o",
        ])
        .arg(&out_bin)
        .arg(&swift_src)
        .status()
        .expect("failed to invoke swiftc");

    if !status.success() {
        panic!("swiftc failed to compile native/macos/yupyup-capture.swift");
    }
}
