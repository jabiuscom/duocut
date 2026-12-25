#!/bin/zsh
# 맥용 앱을 만든다:  ./build-mac.sh  → build/DuoCut.app
# 필요한 것: Xcode(Swift), Rust(https://rustup.rs)
# SIGN_ID: 서명에 쓸 인증서 이름. 예) SIGN_ID="Developer ID Application: 이름 (팀ID)" ./build-mac.sh
#   비워 두면 임시 서명을 한다. 만든 맥에서는 바로 열리지만 다른 맥에서는 처음 열 때 경고가 뜬다(packaging/README.md).
set -e
cd "$(dirname "$0")"
if ! command -v cargo > /dev/null; then echo "Rust가 없습니다. https://rustup.rs 에서 설치하고 창을 새로 연 뒤 다시 실행해 주세요." >&2; exit 1; fi
T=$(rustc -vV | sed -n 's/^host: //p')   # 애플 칩이면 aarch64-apple-darwin, 인텔이면 x86_64-apple-darwin
OUT="${CARGO_TARGET_DIR:-target}/release"
# 오류 자리를 알리는 글로 소스 경로가 실행 파일에 들어간다. 만든 사람의 이름이 든 홈 폴더 경로를 ~로 바꾼다.
# RUSTFLAGS로 주면 .cargo/config.toml의 설정이 통째로 무시되므로 --config로 더한다.
cargo build --release --locked -p duocut --config "target.$T.rustflags=['''--remap-path-prefix=$HOME=~''']"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
A="build/DuoCut.app"
rm -rf "$A"; mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp "$OUT/duocut" "$A/Contents/MacOS/duocut"
if LC_ALL=C grep -aqF "$HOME/" "$A/Contents/MacOS/duocut"; then echo "실행 파일에 이 컴퓨터의 폴더 이름($HOME)이 남아 있어 멈춥니다." >&2; exit 1; fi
cp app/icons/AppIcon.icns "$A/Contents/Resources/icon.icns"
cp -R packaging/ko.lproj packaging/en.lproj "$A/Contents/Resources/"   # 맥이 띄우는 허락 창의 말
cargo run -q --locked -p duocut-notices -- "$T" "$A/Contents/Resources/THIRD-PARTY-NOTICES.txt"
sed -e "s/__VERSION__/$V/" -e "s/__BUILD__/$(date +%Y%m%d%H%M)/" packaging/Info.plist > "$A/Contents/Info.plist"
# 강화된 런타임(runtime)은 공증에 꼭 필요하다. 예외 권한은 마이크 하나다(목소리 녹음). 없으면 허락을 묻지도 못한다. 시간 도장은 진짜 인증서로 서명할 때만 받는다.
codesign --force --options runtime --entitlements packaging/entitlements.plist ${SIGN_ID:+--timestamp} -s "${SIGN_ID:--}" "$A"
codesign --verify --strict "$A"
echo "완성: $PWD/$A (v$V)"
