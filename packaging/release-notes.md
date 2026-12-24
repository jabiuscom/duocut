## 달라진 점

인스타그램 릴스를 앱에서 바로 올립니다.

- **인스타그램 계정 연결**(`설정 > 인스타그램`)과 **바로 올리기**(`올리기 > 릴스`): 표지로 쓸 장면을 고르고, 끊기면 이어서 올리고, 인스타그램의 처리가 끝나면 게시합니다. 비공개로 올리는 기능이 인스타그램에 없어서 **바로 공개됩니다.** AI는 올리지 못합니다.
- 페이스북 페이지에 이어진 비즈니스나 크리에이터 계정과, 직접 만든 무료 메타 앱이 필요합니다. [하는 방법](https://github.com/jabiuscom/duocut/blob/main/docs/connect.md#인스타그램-계정)
- **틱톡**: 단추 하나로 글을 복사하고 영상 폴더와 올리기 화면을 엽니다. 틱톡이 개인용 앱을 허락하지 않아서 앱이 대신 올리지는 않습니다.
- 맥에서 내보낸 영상은 다 받기 전에도 재생되도록 영상 정보를 파일 앞에 둡니다.

지난 0.4.0에서는 나레이션을 만드는 여러 방법과 유튜브 바로 올리기가 들어갔습니다.

유튜브와 인스타그램에 올리기는 공식 문서대로 만들어 가짜 서버로 시험했고, **실제 계정으로는 아직 확인하지 못했습니다.** 이상하면 [알려 주세요](https://github.com/jabiuscom/duocut/issues).

**윈도우용 파일은 0.2.0 그대로라서 `목소리`와 `올리기` 탭이 들어 있지 않습니다.**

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

**What changed:** upload Reels to Instagram from the app with your own Meta app (business or creator account linked to a Facebook Page; public at once, because Instagram has no private mode). For TikTok, one button copies your text and opens the video folder and the upload page, because TikTok does not accept apps for personal use. YouTube and Instagram uploads follow the official documentation and were tested against mock servers, **not yet with real accounts**. **The Windows file is still 0.2.0 and has none of this.**

Free, no sign-up, no watermark. The app is in Korean only for now. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *설정 > 일반 > 쓰인 공개 소프트웨어* (Settings > General).

</details>
