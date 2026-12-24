## 달라진 점

**정할 수 있는 것이 늘었습니다**
- 단축키를 모두 바꿀 수 있습니다(`설정 > 단축키`). 이전·다음 나뉜 곳, 맨 앞·맨 끝, 타임라인 늘이기, AI에게 말하기 같은 단축키도 생겼습니다.
- 새 편집의 처음 설정을 정해 둘 수 있습니다. 자막 모양, 얼굴 자리, 무음 기준, 인트로가 처음부터 들어갑니다(`설정 > 편집`).
- 건너뛰는 시간, 새로 넣는 길이, 내보낸 파일의 이름, 허락을 기다리는 시간을 바꿀 수 있습니다.

**연동이 좋아졌습니다**
- AI에게 늘 알려 줄 것을 한 번 적어 두면 부탁할 때마다 함께 전합니다.
- `연결 확인`을 누르면 키와 로그인이 정말 되는지 바로 알 수 있습니다.
- 글을 읽어 주는 목소리에 Gemini를 더했습니다.
- 메신저에서 `/list`, `/open`, `/undo`, `/redo`를 씁니다. 인터넷이 잠깐 끊겨도 답을 더 오래 다시 보냅니다.
- 바깥 AI 프로그램에는 보기만 허락할 수 있습니다.

**고친 것**
- 메신저로 보낼 작은 사본을 만들다가 멈추는 일이 있던 것을 고쳤습니다(맥).
- 돌려 찍은 영상을 어디에 넣어도 바로 서서 나옵니다(맥).
- 영상이 소리보다 짧거나 이어 붙인 자리에서 검은 화면이 비치지 않습니다(맥).
- 끊긴 파일이 있어도 내보내기가 끝없이 멈춰 있지 않습니다. 소리를 읽지 못하면 무음으로 넘기지 않고 알려 줍니다.
- 점이 정사각형이 아닌 캠코더 영상도 제 모양으로 나옵니다(윈도우).

## 내려받기

| | 파일 | 되는 컴퓨터 |
|---|---|---|
| 맥 | `DuoCut-mac-arm64.dmg` | 애플 칩(M1부터) 맥, macOS 13 이상 |
| 윈도우 | `DuoCut-windows-x64.exe` | 윈도우 10·11(64비트). 설치 없이 바로 켜집니다. **시험판**이고, 사람이 쓰는 PC에서는 아직 확인하지 못했습니다 |

무료이고, 회원가입도 워터마크도 없습니다. 정식 서명이 아직 없어서 **처음 한 번만** 경고가 뜹니다.

- **맥**: DMG를 열어 DuoCut을 옆의 폴더로 끌어 놓고, 응용 프로그램에서 한 번 엽니다. 경고 창에서 `휴지통으로 이동`이 아니라 `완료`를 누른 뒤 `시스템 설정 > 개인정보 보호 및 보안`의 아래쪽에서 `그래도 열기`를 누릅니다.
- **윈도우**: 브라우저가 내려받기를 멈추면 `유지`를 고릅니다. 파일을 켜고, "Windows의 PC 보호" 창에서 `추가 정보`, `실행`을 차례로 누릅니다.

그래도 열리지 않으면 [이 안내](https://github.com/jabiuscom/duocut#처음-열기)를, 쓰는 방법은 [README](https://github.com/jabiuscom/duocut#readme)를 보세요. 두 파일은 이 저장소의 코드로 깃허브의 컴퓨터가 만들었고, `gh attestation verify <파일> --repo jabiuscom/duocut`으로 확인할 수 있습니다.

앱에 든 다른 사람의 공개 코드와 그 라이선스 글은 앱의 `설정 > 일반 > 쓰인 공개 소프트웨어`에서 볼 수 있습니다.

<details><summary>English</summary>

**What changed:** every shortcut can be changed; new projects can start with your own caption style, face position, silence rules and intro; a standing note for the AI; a button that checks whether a key or sign-in works; Gemini voices; new messenger commands (/list, /open, /undo, /redo); outside AI programs can be limited to looking only; and several fixes for rotated videos, black flashes at joins, broken files and a hang when making the small copy for the messenger.

Free, no sign-up, no watermark. The app is in Korean only for now. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *설정 > 일반 > 쓰인 공개 소프트웨어* (Settings > General).

</details>
