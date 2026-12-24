#!/bin/zsh
# 만들어 둔 맥용 앱을 나눠 줄 디스크 이미지로 묶는다:  ./packaging/make-dmg.sh  → build/DuoCut-mac-arm64.dmg
# 먼저 ./build-mac.sh로 앱을 만들어 둔다. 창의 모양은 packaging/dmg의 두 파일이고, 바꾸려면 packaging/make-window.swift를 고친다.
set -e
cd "$(dirname "$0")/.."
if [[ ! -x build/DuoCut.app/Contents/MacOS/duocut ]]; then echo "앱이 없습니다. 먼저 ./build-mac.sh를 실행해 주세요." >&2; exit 1; fi
codesign --verify --strict build/DuoCut.app
D="build/DuoCut-mac-$(lipo -archs build/DuoCut.app/Contents/MacOS/duocut).dmg"
rm -rf build/dmg; mkdir -p build/dmg/.background
ditto build/DuoCut.app build/dmg/DuoCut.app
ln -s /Applications build/dmg/Applications
cp packaging/dmg/window.tiff build/dmg/.background/window.tiff
cp packaging/dmg/layout build/dmg/.DS_Store
# 자동 시험 컴퓨터에서는 다른 프로그램(찾아보기 색인 같은 것)이 잠깐 붙잡아 실패할 때가 있어 세 번까지 해 본다.
for i in 1 2 3; do
  if hdiutil create -quiet -ov -volname DuoCut -srcfolder build/dmg -fs HFS+ -format UDZO "$D"; then break; fi
  if (( i == 3 )); then echo "디스크 이미지를 만들지 못했습니다." >&2; exit 1; fi
  sleep 3
done
rm -rf build/dmg
hdiutil verify -quiet "$D"
echo "완성: $PWD/$D"
