## 달라진 점

영상 여러 개를 한꺼번에 넣어 **순위 쇼츠**(TOP 5 같은 세로 영상)를 만듭니다.

- **한꺼번에 넣기**: 시작 화면의 `순위 쇼츠`에서 여러 파일을 고르거나, 폴더째 넣거나, 끌어다 놓습니다. 50개까지 들어가고, 쓸 수 없는 파일만 빼고 까닭을 알려 줍니다.
- **순위 정하기**: 끌어서 차례를 바꾸고 이름을 적으면 제목, 하나씩 채워지는 순위표, 순위 글자, 효과음까지 놓입니다. 꼴찌부터 1위까지나 1위부터를 고를 수 있습니다.
- **저절로 맞추기**: 영상마다 소리가 가장 큰 곳을 골라 쓰고, 서로 다른 소리 크기를 비슷하게 맞추고, 길이를 1분 안에 들게 나눕니다. 모두 직접 바꿀 수 있습니다.
- **고쳐 만들기**: 만든 뒤에도 `미디어 > 이 순위 고치기…`에서 순위와 길이를 바꿔 다시 만듭니다. 직접 넣은 글자와 소리는 남습니다.
- AI에게 "이 영상들로 순위 쇼츠를 만들어 줘"라고 시킬 수도 있습니다.
- 가로 영상을 세로 화면에 넣을 때 `다 보이게`, `조금 키우기`, `꽉 채우기` 가운데 고릅니다(오른쪽 `프로젝트 > 다른 모양 영상`).
- 맥의 음성 서비스가 답을 멈추면 끝없이 기다리지 않고, 한 번 더 해 본 뒤 알려 줍니다.
- 왼쪽이나 오른쪽 자리에 놓은 여러 줄 글자는 그쪽에 맞춰 씁니다. 전에는 늘 가운데로 맞췄습니다.

지난 0.5.0에서는 인스타그램 릴스 바로 올리기와 틱톡으로 넘기기가 들어갔습니다.

유튜브와 인스타그램에 올리기는 공식 문서대로 만들어 가짜 서버로 시험했고, **실제 계정으로는 아직 확인하지 못했습니다.** 이상하면 [알려 주세요](https://github.com/jabiuscom/duocut/issues).

**윈도우용 파일은 0.2.0 그대로라서 `목소리`와 `올리기` 탭, 순위 쇼츠가 들어 있지 않습니다.**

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
