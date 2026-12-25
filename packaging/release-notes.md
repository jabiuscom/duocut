## What changed

**DuoCut now speaks 14 languages and follows your computer.** English, 한국어, 日本語, 简体中文, 繁體中文, Español, Português (Brasil), Français, Deutsch, Italiano, Русский, Türkçe, Bahasa Indonesia and Tiếng Việt.

- If your computer uses a language that is not on the list, the app is in English. You can also pick one yourself in *Settings > General > Language*.
- Buttons, menus, messages, permission questions and Telegram and Discord replies all change. The in-app AI answers in that language, and transcription and the voices built into macOS start from it too.
- Outside Korean, new files made by the app now have English names, such as `Voice_` and `Music_`. Files you already have keep their names.
- The README, the guides and the instructions the app gives to AI are now in English first. Korean versions are kept next to them.
- Every language except Korean was translated by AI and has not been checked by a native speaker. Each is [one file](https://github.com/jabiuscom/duocut/tree/main/app/ui/lang), and corrections are welcome.

Uploading to YouTube and Instagram was tested against mock servers, **not yet with real accounts**. Please [tell us](https://github.com/jabiuscom/duocut/issues) if something is off.

**The Windows file is now 0.8.0 too**, up from 0.2.0, so it gains the voice and posting tabs, ranking shorts and the 14 languages. It was built without errors but **has not been started on any Windows computer yet**. If it does not work, use [0.2.0](https://github.com/jabiuscom/duocut/releases/tag/v0.2.0) and please [tell us](https://github.com/jabiuscom/duocut/issues).

## Download

| | File | Runs on |
|---|---|---|
| Mac | `DuoCut-mac-arm64.dmg` | Apple silicon (M1 or later), macOS 13 or later |
| Windows | `DuoCut-windows-x64.exe` | Windows 10 or 11 (64-bit). One file, nothing to install. **A trial version** that nobody has tried on their own PC yet |

Free, no sign-up, no watermark. It is not signed yet, so your computer shows a warning **the first time only**.

- **Mac**: open the DMG, drag DuoCut to the folder next to it and open it once from Applications. Press *Done* in the warning (not *Move to Trash*), then *Open Anyway* near the bottom of *System Settings > Privacy & Security*.
- **Windows**: if the browser holds the download back, choose *Keep*. Run the file, then press *More info* and *Run anyway*.

Still stuck? See [this guide](https://github.com/jabiuscom/duocut#opening-it-the-first-time). To check your download, compare it with `SHA256SUMS.txt`. The licences of the open-source code inside the app are in *Settings > General*.

<details><summary>한국어</summary>

**앱이 14개 언어를 하고, 컴퓨터의 말을 따라갑니다.** 목록에 없는 언어면 영어로 나옵니다. `설정 > 일반 > 언어`에서 직접 고를 수도 있습니다.

- 단추와 안내, 메뉴, 허락을 묻는 글, 텔레그램·디스코드 답까지 함께 바뀌고, 앱 안의 AI도 그 말로 답합니다.
- 한국어가 아닌 화면에서는 앱이 새로 만드는 파일 이름이 영어로 시작합니다. 이미 있는 파일은 그대로입니다.
- 첫 문서와 안내, AI에게 주는 지시를 영어 중심으로 바꿨습니다. 한국어 글도 함께 둡니다.
- 한국어 말고는 AI가 옮겼고, 그 말을 쓰는 사람이 확인하지는 않았습니다.

유튜브와 인스타그램에 올리기는 가짜 서버로 시험했고, **실제 계정으로는 아직 확인하지 못했습니다.** **윈도우용 파일도 0.8.0이 됐습니다.** 오류 없이 만들어졌지만 윈도우 컴퓨터에서 아직 켜 보지 못했습니다. 켜지지 않으면 [0.2.0](https://github.com/jabiuscom/duocut/releases/tag/v0.2.0)을 쓰고 알려 주세요.

- **맥**: DMG를 열어 DuoCut을 옆의 폴더로 끌어 놓고, 응용 프로그램에서 한 번 엽니다. 경고 창에서 `휴지통으로 이동`이 아니라 `완료`를 누른 뒤 `시스템 설정 > 개인정보 보호 및 보안`의 아래쪽에서 `그래도 열기`를 누릅니다.
- **윈도우**: 브라우저가 내려받기를 멈추면 `유지`를 고릅니다. 파일을 켜고, "Windows의 PC 보호" 창에서 `추가 정보`, `실행`을 차례로 누릅니다.

</details>
