## 달라진 점

- 조각이 많은 긴 영상에서 뒤로 갈수록 화면이 한 장씩 어긋나던 것을 고쳤습니다(맥).
- 대본에서 지운 단어가 자막 목록과 타임라인에 남아 보이던 것을 고쳤습니다.
- 그림·글 레이어가 나타나고 사라지는 시간을 정할 수 있습니다.
- 앱이 만드는 음악과 효과음이 스테레오가 됐습니다.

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

**What changed:** long videos with many cuts no longer drift by a frame (macOS); words deleted in the transcript no longer show in the caption list; you can set how long layers fade; built-in music and effects are now stereo.

Free, no sign-up, no watermark. The app is in Korean only for now. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *설정 > 일반 > 쓰인 공개 소프트웨어* (Settings > General).

</details>
