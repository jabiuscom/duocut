## 달라진 점

- 긴 영상을 내보내다 도중에 멈추던 문제를 고쳤습니다(맥). 맥 안에서 멈춰 서도 처음부터 다시 하지 않고 그 자리부터 이어 갑니다.
- 맥이 풀지 못하는 영상을 검은 영상으로 내보내지 않고, 무엇을 확인해야 하는지 알려 줍니다.
- 화면 속 작은 글자가 덜 뭉개지게 화질을 조금 올렸습니다(맥). 그만큼 파일이 조금 커집니다.
- 이번에 고친 것은 모두 맥 쪽입니다. **윈도우용 파일은 0.2.0과 똑같은 파일**이라, 0.2.0을 쓰고 있으면 다시 받지 않아도 됩니다.

단축키 바꾸기, 새 편집의 처음 설정, 연동 개선은 [0.2.0](https://github.com/jabiuscom/duocut/releases/tag/v0.2.0)에서 들어갔습니다.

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

**What changed:** long exports no longer stop halfway on macOS: when the system stalls, the export continues from that point; films macOS cannot decode are reported instead of exported as black; slightly higher picture quality on macOS, so files are a little larger. Every fix in this version is for macOS: the Windows file is the same file as in 0.2.0.

Free, no sign-up, no watermark. The app is in Korean only for now. It is not signed yet, so your computer shows a warning the first time.

- **macOS** (Apple silicon, 13 or later): open the DMG, drag DuoCut to the folder next to it and open it once. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows** 10 or 11 (64-bit), a trial version: it is tested on GitHub's machines, but nobody has tried it on their own PC yet. If the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

The licences of the open-source code inside the app are in the app itself: *설정 > 일반 > 쓰인 공개 소프트웨어* (Settings > General).

</details>
