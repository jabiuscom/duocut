## 달라진 점

나레이션을 여러 방법으로 만들고, 유튜브에 앱에서 바로 올립니다.

- **나레이션 만들기**(`목소리` 탭): 대본을 직접 적거나, AI에게 써 달라고 하거나, 글·자막 파일에서 가져오거나, 자막을 그대로 읽게 합니다. 직접 녹음할 때는 대본이 함께 보입니다(맥).
- 목소리는 기본 목소리, Gemini(말투 고르기), ElevenLabs(내 목소리 포함), 내 컴퓨터의 모델에서 고릅니다. 첫 줄을 먼저 들어 보고, 고친 줄만 다시 만들어서 돈이 덜 듭니다.
- 줄마다 시간을 적을 수 있고, 다음 말과 겹치면 조금 빨리 읽습니다.
- **유튜브 계정 연결**(`설정 > 유튜브`)과 **바로 올리기**(`올리기` 탭): 공개 범위, 예약, 표지를 고릅니다. 끊기면 이어서 올립니다. 처음에는 비공개로 올라갑니다. AI는 올리지 못합니다.

유튜브를 연결하려면 처음 한 번 자기 구글 프로젝트를 만들어야 합니다. [하는 방법](https://github.com/jabiuscom/duocut/blob/main/docs/connect.md#유튜브-계정)

유튜브 연결과 올리기는 구글의 규칙대로 만들어 가짜 서버로 시험했고, **실제 구글 계정으로는 아직 확인하지 못했습니다.** 이상하면 [알려 주세요](https://github.com/jabiuscom/duocut/issues).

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

**What changed:** several ways to make a narration (write it, let an AI write it, load a text or subtitle file, read the captions, or record with the script on screen), with a preview of the first line and only changed lines made again; and uploading to YouTube from the app with your own Google Cloud client (private by default, resumes after a dropped connection). The YouTube part follows Google's documentation and was tested against a mock server, **not yet with a real Google account**. **The Windows file is still 0.2.0 and has none of this.**

Free, no sign-up, no watermark. The app is in Korean only for now. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *설정 > 일반 > 쓰인 공개 소프트웨어* (Settings > General).

</details>
