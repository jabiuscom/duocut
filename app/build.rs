fn main() {
    // 함께 들어가는 남의 코드의 라이선스 글. 나눠 줄 앱을 만들 때 빌드 스크립트가 tools/notices로 만든 파일의 자리를 알려 준다. 그냥 지을 때는 비워 둔다.
    println!("cargo:rerun-if-env-changed=DUOCUT_NOTICES");
    let to = std::path::Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("notices.txt");
    match std::env::var_os("DUOCUT_NOTICES").map(std::path::PathBuf::from) {
        Some(f) => { println!("cargo:rerun-if-changed={}", f.display()); std::fs::copy(&f, to).unwrap_or_else(|e| panic!("라이선스 글({})을 읽지 못했습니다: {e}", f.display())); }
        None => std::fs::write(to, "").unwrap(),
    }
    tauri_build::build()
}
