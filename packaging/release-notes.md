## 달라진 점

**화면을 한국어와 영어 가운데 골라 쓸 수 있습니다.** `설정 > 일반 > 언어`에서 바꿉니다.

- 단추와 설명, 맥의 위쪽 메뉴, 오류 안내, 허락을 묻는 글, 텔레그램·디스코드 답까지 함께 바뀝니다.
- 처음에는 `자동`이라서 컴퓨터의 말을 따릅니다. 한국어 컴퓨터에서는 지금까지와 같습니다.
- 영어로 쓰면 앱 안의 AI도 영어로 답하고, 맥에 들어 있는 영어 목소리도 고를 수 있습니다. 순위 쇼츠의 `1위`는 `#1`로 적힙니다.
- 바꿔도 만들어 둔 편집과 파일 이름은 그대로입니다. 앱이 새로 만드는 파일의 이름은 영어 화면에서도 한국어로 시작합니다.
- 영어가 어색한 곳은 [파일 하나](https://github.com/jabiuscom/duocut/blob/main/app/ui/en.js)만 고쳐서 보내 주시면 됩니다.

지난 0.6.0에서는 영상 여러 개로 순위 쇼츠(TOP 5 같은 세로 영상)를 만드는 기능이 들어갔습니다.

유튜브와 인스타그램에 올리기는 공식 문서대로 만들어 가짜 서버로 시험했고, **실제 계정으로는 아직 확인하지 못했습니다.** 이상하면 [알려 주세요](https://github.com/jabiuscom/duocut/issues).

**윈도우용 파일은 0.2.0 그대로라서 `목소리`와 `올리기` 탭, 순위 쇼츠, 영어 화면이 들어 있지 않습니다.**

## 내려받기

| | 파일 | 되는 컴퓨터 |
|---|---|---|
| 맥 | `DuoCut-mac-arm64.dmg` | 애플 칩(M1부터) 맥, macOS 13 이상 |
| 윈도우 | `DuoCut-windows-x64.exe` | 윈도우 10·11(64비트). 설치 없이 바로 켜집니다. **시험판**이고, 사람이 쓰는 PC에서는 아직 확인하지 못했습니다 |

무료이고, 회원가입도 워터마크도 없습니다. 정식 서명이 아직 없어서 **처음 한 번만** 경고가 뜹니다.

- **맥**: DMG를 열어 DuoCut을 옆의 폴더로 끌어 놓고, 응용 프로그램에서 한 번 엽니다. 경고 창에서 `휴지통으로 이동`이 아니라 `완료`를 누른 뒤 `시스템 설정 > 개인정보 보호 및 보안`의 아래쪽에서 `그래도 열기`를 누릅니다.
- **윈도우**: 브라우저가 내려받기를 멈추면 `유지`를 고릅니다. 파일을 켜고, "Windows의 PC 보호" 창에서 `추가 정보`, `실행`을 차례로 누릅니다.

그래도 열리지 않으면 [이 안내](https://github.com/jabiuscom/duocut#처음-열기)를, 쓰는 방법은 [README](https://github.com/jabiuscom/duocut#readme)를 보세요. 받은 파일이 맞는지는 함께 올린 `SHA256SUMS.txt`와 견주어 볼 수 있습니다.

앱에 든 다른 사람의 공개 코드와 그 라이선스 글은 앱의 `설정 > 일반 > 쓰인 공개 소프트웨어`에서 볼 수 있습니다.

<details><summary>English</summary>

**What changed:** the app now speaks English. It follows your computer's language, and you can switch between English and Korean in *Settings > General > Language*. Buttons, menus, messages, permission questions, Telegram and Discord replies and the in-app AI all follow it, and the English voices built into macOS are available. The English has not been checked by a native speaker yet; corrections to [one file](https://github.com/jabiuscom/duocut/blob/main/app/ui/en.js) are welcome. YouTube and Instagram uploads were tested against mock servers, **not yet with real accounts**. **The Windows file is still 0.2.0, in Korean only, and has none of this.**

Free, no sign-up, no watermark. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *Settings > General*.

</details>
