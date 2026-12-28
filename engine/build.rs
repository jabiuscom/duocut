//! 맥에서 빌드할 때만 Swift 엔진(mac/)을 함께 빌드해 붙인다. 윈도우에서는 아무 일도 하지 않는다.
use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") { return; }
    println!("cargo:rerun-if-changed=mac/Sources");
    println!("cargo:rerun-if-changed=mac/Package.swift");
    let out = format!("{}/swift", std::env::var("OUT_DIR").unwrap());
    // 디버그 빌드여도 영상 처리는 항상 최적화해서 빌드한다.
    let r = Command::new("swift").args(["build", "-c", "release", "--package-path", "mac", "--scratch-path", &out]).output().expect("swift가 필요합니다 (Xcode)");
    assert!(r.status.success(), "Swift 엔진 빌드 실패:\n{}\n{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    let get = |a: &[&str]| String::from_utf8(Command::new("xcrun").args(a).output().unwrap().stdout).unwrap().trim().to_string();
    let swiftc = get(&["--find", "swiftc"]);
    println!("cargo:rustc-link-search=native={out}/release");
    println!("cargo:rustc-link-search=native={}/usr/lib/swift", get(&["--show-sdk-path"]));
    println!("cargo:rustc-link-search=native={}/lib/swift/macosx", swiftc.trim_end_matches("/bin/swiftc"));
    println!("cargo:rustc-link-lib=static=DuoEngine");
    for f in ["AppKit", "AVFoundation", "AVKit", "Speech", "Vision", "CoreImage", "ScreenCaptureKit", "CoreMedia", "CoreVideo", "CoreText"] { println!("cargo:rustc-link-lib=framework={f}"); }
}
