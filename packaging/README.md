# 앱을 묶고 나누는 일

나눠 주는 파일은 둘이고, [Releases](https://github.com/jabiuscom/duocut/releases)에 올립니다.

| 파일 | 만드는 명령 | 안에 든 것 |
|---|---|---|
| `DuoCut-mac-arm64.dmg` | `./build-mac.sh`, 이어서 `./packaging/make-dmg.sh` | 앱, 끌어 놓을 응용 프로그램 폴더 |
| `DuoCut-windows-x64.exe` | `build-windows.ps1`(만든 `DuoCut.exe`의 이름만 바꾼 것) | 앱 전체. 따로 설치할 것이 없습니다 |

둘 다 아직 정식 서명이 없습니다(맥은 임시 서명만 합니다). 만든 컴퓨터에서는 바로 열리지만, 인터넷에서 받은 사람에게는 처음 열 때 경고가 뜹니다.

## 받은 사람이 여는 방법

이 저장소에서 받은 것이 확실할 때만 여세요.

- **맥**: DMG를 열고 앱을 옆의 `응용 프로그램` 폴더로 끌어 놓은 뒤, 그 폴더에서 앱을 엽니다. "악성 소프트웨어가 있는지 확인할 수 없습니다"라는 창에서 `완료`를 누릅니다. 그다음 `시스템 설정 > 개인정보 보호 및 보안`을 열고 아래쪽 보안에서 `그래도 열기`를 누른 뒤 맥의 로그인 암호를 입력합니다. 이 버튼은 앱을 열려고 한 뒤 한 시간쯤만 보입니다. ([애플 안내](https://support.apple.com/ko-kr/guide/mac-help/mh40616/mac))
- **윈도우**: "Windows의 PC 보호" 창에서 `추가 정보`를 누른 뒤 `실행`을 누릅니다. 스마트 앱 컨트롤이 켜진 윈도우 11에서는 이 단추가 나오지 않고, 서명 없는 앱은 열 수 없습니다.

임시 서명한 맥 앱은 새로 만들 때마다 맥이 다른 앱으로 봅니다. 그래서 새 판으로 바꾸면 저장해 둔 키를 꺼낼 때 허락을 다시 물을 수 있습니다.

## 함께 나눠야 하는 파일

앱에는 다른 사람이 만든 공개 코드가 들어 있어서, 그 라이선스 글인 `THIRD-PARTY-NOTICES.txt`를 꼭 같이 주어야 합니다. 빌드 스크립트가 `tools/notices`로 만들어 맥에서는 앱 묶음 안에, 윈도우에서는 `DuoCut.exe` 안에 넣습니다. 받은 사람은 `설정 > 일반 > 쓰인 공개 소프트웨어`에서 볼 수 있습니다. 스크립트를 쓰지 않고 `cargo build`로만 만든 앱에는 이 글이 없으니 나눠 주지 마세요.

## 릴리스 올리기

1. `Cargo.toml`의 `version`을 올리고 `main`에 넣습니다.
2. 맥에서 시험을 돌리고 `./build-mac.sh`, `./packaging/make-dmg.sh`로 파일을 만든 뒤 `python3 tools/smoke.py`로 켜서 확인합니다. 윈도우용은 윈도우 PC에서 `build-windows.ps1`로 만듭니다.
3. 두 파일과 `SHA256SUMS.txt`를 붙여 릴리스를 만듭니다. 안내 글은 `packaging/release-notes.md`입니다.

윈도우 PC가 없으면 깃허브의 `Actions > 릴리스 초안`을 손으로 돌릴 수 있습니다. 두 운영체제에서 시험하고, 두 파일이 붙은 초안을 만듭니다.

## 서명하고 공증한 맥 앱 만들기

애플 개발자 프로그램(유료)에 가입하고 `Developer ID Application` 인증서를 만들어야 합니다. 아래 순서는 애플 문서를 따라 적었고, 아직 이 앱으로 실제로 해 보지는 않았습니다.

```sh
SIGN_ID="Developer ID Application: 이름 (팀ID)" ./build-mac.sh

# 처음 한 번만: 공증에 쓸 계정을 키체인에 저장한다. 앱 암호는 물어볼 때 입력한다.
xcrun notarytool store-credentials duocut --apple-id 애플계정 --team-id 팀ID

ditto -c -k --keepParent build/DuoCut.app build/DuoCut.zip
xcrun notarytool submit build/DuoCut.zip --keychain-profile duocut --wait
xcrun stapler staple build/DuoCut.app      # 공증 표를 앱에 붙인다. 인터넷이 없어도 열린다.
spctl -a -vv build/DuoCut.app      # source=Notarized Developer ID가 나오면 된다.
./packaging/make-dmg.sh      # 표를 붙인 앱으로 디스크 이미지를 만든다.
```

공증에서 떨어지면 `xcrun notarytool log 제출번호 --keychain-profile duocut`으로 까닭을 볼 수 있습니다.

앱 식별자(`io.github.jabiuscom.duocut`)는 `Info.plist`와 `app/tauri.conf.json` 두 곳에 있습니다. 바꾸면 맥이 다른 앱으로 보아 권한을 다시 묻습니다.

윈도우 서명은 아직 준비하지 않았습니다. 코드 서명 인증서가 있어야 합니다.

## 아이콘과 창

`swift packaging/make-icon.swift`가 그림을 그려 `app/icons`의 세 파일을 다시 만듭니다. `swift packaging/make-window.swift`는 디스크 이미지를 열었을 때 보이는 창(`packaging/dmg`)을 다시 만듭니다.
