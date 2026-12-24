#!/bin/zsh
# 맥에서 윈도우용 코드가 컴파일되는지 "검사만" 한다. 실행 파일은 만들지 못한다(그건 윈도우 PC에서 build-windows.ps1로 한다).
#   ./check-windows.sh
# 윈도우 도구가 있어야 하는 두 가지는 건너뛴다: 암호화 라이브러리(aws-lc)의 C 코드 빌드, 실행 파일에 아이콘 넣기.
# 그래서 여기서 통과해도 "Rust 코드에 컴파일 오류가 없다"까지만 확인된 것이다.
set -e
cd "$(dirname "$0")"
T=x86_64-pc-windows-msvc
rustup target list --installed | grep -q "^$T$" || { echo "먼저 'rustup target add $T'로 윈도우용 부품을 받아 주세요."; exit 1; }

# aws-lc-sys가 있는 곳과, 그 빌드 스크립트를 건너뛸 때 쓰는 이름
ver=$(cargo pkgid -p aws-lc-sys | sed 's/.*[@#]//')
sys=$(print -l ${CARGO_HOME:-$HOME/.cargo}/registry/src/*/aws-lc-sys-$ver(N) | head -1)
[[ -d $sys ]] || { echo "aws-lc-sys $ver 의 소스를 찾지 못했습니다. 'cargo fetch'를 먼저 해 주세요."; exit 1; }
links=$(sed -n 's/^links = "\(.*\)"/\1/p' $sys/Cargo.toml)

tmp=$(mktemp -d)
trap 'rm -f "$tmp/config.toml" "$tmp/llvm-rc"; rmdir "$tmp"' EXIT
print -r -- "[target.$T.$links]
rustc-cfg = [\"${T//-/_}\"]
include = \"$sys/include\"" > $tmp/config.toml

# 아이콘을 넣는 도구(llvm-rc)가 없으면, 빈 결과만 내는 가짜를 잠깐 쓴다.
if ! command -v llvm-rc >/dev/null; then
  print -r -- '#!/bin/sh
out=""; prev=""
for a in "$@"; do case "$prev" in -fo|/fo) out="$a";; esac; prev="$a"; done
[ -n "$out" ] && : > "$out"
exit 0' > $tmp/llvm-rc
  chmod +x $tmp/llvm-rc
  PATH="$tmp:$PATH"
fi
CC_x86_64_pc_windows_msvc=clang cargo check --workspace --target $T --config $tmp/config.toml "$@"
echo "윈도우용 코드 검사를 통과했습니다 (컴파일 오류 없음. 실행은 윈도우 PC에서 확인해야 합니다)."
