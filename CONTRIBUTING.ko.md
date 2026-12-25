# 함께 만들기

[English](CONTRIBUTING.md)

작은 고침은 바로 보내 주세요. 큰 것은 먼저 이슈에서 이야기해 주세요. 애써 만든 것이 방향이 달라 쓰이지 못하면 아깝습니다.

지금 가장 필요한 것은 **윈도우에서 써 보는 일**입니다. 아래 [윈도우에서 확인할 것](#윈도우에서-확인할-것) 가운데 하나만 해 봐도 큰 도움이 됩니다.

이슈, 풀 리퀘스트, 코드의 주석은 영어로 적어도 되고 한국어로 적어도 됩니다.

## 준비물

- **맥**: Xcode 26 이상(Swift가 들어 있습니다)과 그것이 도는 macOS. 확인한 것은 macOS 27.3과 Xcode 27.3입니다. 만든 앱은 macOS 13부터 열리게 되어 있습니다.
- **윈도우**: 64비트 윈도우 10이나 11, Visual Studio Build Tools의 `C++를 사용한 데스크톱 개발`, WebView2(윈도우 11에는 들어 있습니다)
- **둘 다**: [rustup](https://rustup.rs). 쓸 Rust의 판은 `rust-toolchain.toml`에 적혀 있어서 저절로 받습니다.

필요할 때만 까는 것:

- Node.js 20 이상: 모션 그래픽을 만들 때. 처음 쓸 때 앱이 물어보고 Remotion(약 1GB)을 받습니다. Remotion은 이 저장소와 [라이선스](https://www.remotion.dev/docs/license)가 다릅니다. 개인, 3명 이하 회사(대표와 외주 인력도 셉니다), 비영리 단체는 무료이고, 그보다 큰 회사는 돈을 내야 합니다.
- ffmpeg: 윈도우용 합성 코드를 맥에서 시험할 때. 앱은 쓰지 않습니다.
- NASM, CMake: 윈도우에서 앱을 만들다가 찾을 수 없다는 오류가 날 때.
- Python 3: `tools/smoke.py`를 돌릴 때.

## 만들고 시험하기

```sh
./build-mac.sh                    # 맥: build/DuoCut.app
powershell -ExecutionPolicy Bypass -File build-windows.ps1    # 윈도우: build\DuoCut\DuoCut.exe

DUOCUT_KEYS=memory cargo test     # 시험 모두. 저장해 둔 키를 열지 않고, 돈이 드는 요청도 보내지 않습니다.
python3 tools/smoke.py            # 만든 앱을 켜서 편집하고 내보내 봅니다. 자료는 임시 폴더에만 두고 지웁니다.
./check-windows.sh --tests        # 맥에서: 윈도우용 코드에 컴파일 오류가 없는지만 봅니다.
```

윈도우(PowerShell)에서는 `$env:DUOCUT_KEYS = "memory"`를 먼저 적고 `cargo test`와 `python tools/smoke.py`를 돌립니다. `tools`를 고쳤으면 `cargo test -p duocut-notices`와 `python3 tools/test_smoke.py`도 돌려 주세요.

내 편집과 키를 건드리지 않고 앱을 켜 보려면 폴더를 따로 정해 줍니다(`out/`은 git이 무시합니다).

```sh
T="$PWD/out/try"; DUOCUT_KEYS=memory DUOCUT_PORT=47832 DUOCUT_DATA="$T/data" DUOCUT_ASSETS="$T/assets" DUOCUT_EXPORTS="$T/exports" "build/DuoCut.app/Contents/MacOS/duocut"
```

준비물이 있어야 하는 시험은 이렇습니다. `engine`의 둘은 맥에서만 돕니다.

| 시험 | 있어야 하는 것 | 없으면 |
|---|---|---|
| `cargo test -p duocut` | 맥에서만: 한국어 시스템 목소리(`say -v '?' \| grep ko_KR`로 확인) | 목소리를 만드는 시험이 실패합니다 |
| `cargo test -p duocut-engine --test parity`: Swift와 Rust의 편집 계산이 같은지 | `DUOCUT_PROJECTS`=편집 파일(json)이 든 폴더, `DUOCUT_VIDEO`=소리가 있는 영상 | 무작위로 만든 편집과 소리로만 봅니다 |
| `cargo test -p duocut-engine`: 윈도우용 합성 코드가 맥 엔진과 같은 그림과 소리를 내는지(`tests/soft.rs`) | ffmpeg. 견줄 영상은 그때 만듭니다 | `건너뜀`이라고 적고 넘어갑니다 |

`app/src/motion.rs`나 `app/motion`을 고쳤으면, 정말 그려 보는 시험도 돌려 주세요. 앱에서 움직이는 그래픽을 한 번 만들어 Remotion을 받아 둔 뒤에 됩니다. 10분쯤 걸리고, `ONLY=그림`처럼 적으면 일부만 합니다.

```sh
cargo test -p duocut 정말_그려_본다 -- --ignored --nocapture    # 틀과 견본을 그리고, 나쁜 코드가 밖에 닿지 못하는지 봅니다
```

다른 편집으로 견주거나 견준 그림을 눈으로 보려면 `DUOCUT_SOFT_PROJECT`(편집 파일)와 `DUOCUT_SOFT_OUT`(결과를 둘 폴더)을 함께 정합니다. 영상과 편집 파일은 가짜로 만들면 됩니다. 폴더와 파일은 `/`로 시작하는 전체 경로로 적어 주세요.

```sh
mkdir -p out
ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=30 -f lavfi -i sine=440 -t 30 -ac 2 -pix_fmt yuv420p \
  -color_primaries bt709 -color_trc bt709 -colorspace bt709 out/시험.mp4
echo "{\"screenPath\":\"$PWD/out/시험.mp4\",\"duration\":30,\"faceDuration\":0,\"settings\":{},\"proposals\":[]}" > out/편집.json

DUOCUT_PROJECTS="$PWD/out" DUOCUT_VIDEO="$PWD/out/시험.mp4" cargo test -p duocut-engine --test parity
export DUOCUT_SOFT_PROJECT="$PWD/out/편집.json" DUOCUT_SOFT_OUT="$PWD/out"
cargo test --release -p duocut-engine --test soft -- --nocapture                        # 장면과 소리
cargo test --release -p duocut-engine --test soft 내보내기 -- --ignored --nocapture     # 내보낸 영상까지
cargo test --release -p duocut-engine --test soft 속도를 -- --ignored --nocapture       # 어디에 시간이 드는지
DUOCUT_SHOW="$PWD/out" cargo test -p duocut-engine 모양_보기 -- --ignored               # 자막 모양을 그림 한 장(text.png)으로
```

`DUOCUT_SOFT_TIMES=1.5,8`은 견줄 시각(초)을 정합니다. 정하지 않으면 20초까지 봅니다. `DUOCUT_SOFT_CURVE=1`은 밝기가 어떻게 다른지도 보여 줍니다.

앱을 켤 때 쓰는 개발용 스위치도 있습니다. 맥에서 `DUOCUT_SOFT=1`은 윈도우용 미리보기를 켜고(ffmpeg 필요), 윈도우에서 `DUOCUT_CPU_DECODE=1`과 `DUOCUT_CPU_ENCODE=1`은 그래픽 카드 없이 영상을 풀고 압축합니다. `DUOCUT_STAGE_LOG=1`은 미리보기가 초당 몇 장을 그리는지 적습니다.

## 폴더

| 폴더 | 하는 일 |
|---|---|
| `core` | 편집 계산: 자르기, 대본, 자막, 효과음, 되돌리기. 운영체제와 상관없습니다 |
| `engine` | 영상을 읽고 합쳐서 내보냅니다. 할 일은 `src/lib.rs`의 `Engine`에 적혀 있고, 맥은 `mac/`(Swift), 윈도우는 `src/windows.rs`와 `src/soft/`가 합니다 |
| `ai` | AI 고르기, 연결, 키 보관 |
| `messenger` | 텔레그램·디스코드 봇과 글과 파일 주고받기 |
| `app` | 창과 도구, 바깥 AI가 붙는 MCP 서버. 화면은 `ui/`에 있고, 따로 묶지 않는 HTML·CSS·JavaScript입니다 |
| `tools` | 앱에 든 공개 코드의 라이선스 글 모으기(`notices`), 만든 앱을 켜서 하는 시험(`smoke.py`) |
| `packaging` | 맥 앱의 정보 파일과 아이콘, 서명하는 방법 |

## 코드 모양

- 가장 단순하게 되는 방법을 고릅니다. 나중에 쓸지 모르는 것은 미리 만들지 않습니다.
- 줄이 길고 빽빽한 것은 일부러 그런 것입니다. 고치는 곳의 모양을 따라 주시고, `cargo fmt` 같은 자동 정리는 돌리지 마세요. 무엇을 바꿨는지 알아볼 수 없게 됩니다.
- 주석에는 무엇을 하는지보다 **왜** 그렇게 했는지를 적습니다. 영어와 한국어 모두 됩니다. 지금 있는 주석은 한국어이고, 새 주석은 영어로 적어도 반갑습니다.
- 사용자가 보는 글은 쉬운 존댓말로 씁니다. 오류 글에는 무엇을 하면 되는지도 적습니다.
- 맥과 윈도우는 그리는 코드가 따로 있습니다. 그림이나 소리가 달라지는 고침은 두 쪽을 함께 바꿔 주세요. 한쪽만 할 수 있으면 그렇다고 적어 주세요.
- 숫자나 표를 다른 프로그램의 결과에서 재어 넣지 않습니다. 공개된 식을 쓰고 출처를 적습니다.
- 새 부품(crate)은 꼭 필요할 때만 더합니다. `tools/notices`가 모르는 라이선스를 만나면 앱 만들기가 멈춥니다. 써도 되는 라이선스인지 확인한 뒤 `ALLOWED`에 더해 주세요.

## 화면의 말

글은 코드에 한국어로 적고, 언어마다 파일 하나(`app/ui/lang/<부호>.js`)에 옮긴 글을 모읍니다. 왼쪽이 한국어, 오른쪽이 그 언어이고 끼워 넣는 값은 `{0}`, `{1}`로 적습니다. 영어(`en.js`)가 바탕이라 빠진 글이 없어야 합니다. 다른 언어팩에 없는 글은 영어로 보입니다.

언어팩은 `en`, `ja`, `zh-Hans`, `zh-Hant`, `es`, `pt-BR`, `fr`, `de`, `it`, `ru`, `tr`, `id`, `vi`가 있습니다. AI가 옮긴 것이라 **그 언어를 쓰는 분이 고쳐 주시면 정말 반갑습니다.** 어색한 글이 있으면 그 파일만 고쳐 보내 주세요.

앱은 컴퓨터의 언어를 따라가고, 언어팩이 없는 언어면 영어로 나옵니다.

- 화면(`app/ui`)에서는 `tx('저장')`이나 ``tx`${n}개` ``처럼 감쌉니다. `en.js`에 없으면 `화면의_글은_모두_영어로도_있다` 시험이 알려 줍니다. 이 시험은 언어팩마다 `{0}` 자리가 같은지, `en.js`에 없는 글이 들어 있지 않은지도 봅니다.
- Rust와 Swift에서 만든 글은 한국어 그대로 두고, 사용자에게 보일 때 `told()`가 옮깁니다(`app/src/lang.rs`, `app/ui/lang.js`). 새 글을 만들었으면 `en.js`에도 적어 주세요. 이쪽은 빠져도 시험이 알려 주지 않고, 다른 언어의 화면에 한국어가 그대로 보입니다.

언어를 더하는 순서는 이렇습니다.

1. `app/ui/lang/<부호>.js`를 `window.PACK = {…};` 꼴로 만듭니다. 중괄호 부분은 올바른 JSON이어야 합니다.
2. `app/src/lang.rs`의 `LANGS`에 한 줄 더합니다.
3. `packaging/<부호>.lproj/InfoPlist.strings`를 더합니다. 맥이 허락을 물을 때 보여 주는 글입니다.

## 새 AI 붙이기

코드 없이 되는 것이 많습니다. Ollama나 LM Studio처럼 OpenAI와 같은 방식을 쓰는 대화 모델은 AI 설정의 '내 컴퓨터의 모델'에 주소와 모델 이름만 적으면 되고, ComfyUI나 명령으로 도는 이미지·영상 모델은 설정의 '로컬 모델'에서 붙입니다.

새 회사를 더할 때는 `ai/src/config.rs`의 `Provider`에 이름을 넣고, 맡길 일마다 `Job::providers()`에 더합니다. 설정 화면은 이 목록으로 저절로 그려집니다. 나머지 빈 곳은 컴파일러가 알려 주지만, 다음은 알려 주지 않으니 직접 챙겨야 합니다.

- `config.rs`의 `needs_key`(키가 필요한지)와 `Choice::new`(기본 모델)
- 대화 AI: `ai/src/lib.rs`의 `models`와 `ready`. 연결은 `compat.rs`(OpenAI와 같은 방식)에 주소를 더하거나, `claude_api.rs`처럼 새 파일로 만듭니다.
- 이미지·영상·목소리·소리: 보내고 받는 일은 `ai/src/gen.rs`에 쓰고, `app/src/make.rs`의 `produce()`와 `Request::cost()`에 그 회사의 갈래를 넣습니다. 둘 다 `_`로 끝나서, 그보다 위에 넣지 않으면 다른 회사의 일로 다룹니다. `cost()`가 `None`이면 돈이 드는지 묻지 않고 바로 만듭니다.

키는 `vault`로만 읽고 정해진 주소로만 보냅니다. 오류 글에 키나 주소가 섞이지 않게 해 주세요.

## 도구 더하기

화면의 단추, 앱 안의 AI, MCP로 붙은 바깥 AI가 모두 `app/src/tools.rs`의 같은 도구를 씁니다.

1. `list()`에 이름, 설명, 받을 값을 적습니다. 설명은 AI가 읽고 언제 쓸지 정하는 글입니다. 시간은 모두 타임라인의 초입니다. 화면에서만 쓸 도구는 여기에 넣지 않습니다.
2. `run()`에 같은 이름의 갈래를 만듭니다. 편집을 바꾸는 일은 `c.edit`으로 해야 되돌리기에 남습니다.
3. 아무것도 바꾸지 않는 도구는 `READS`에도 넣습니다. 나머지는 답 뒤에 바뀐 상태가 붙습니다.
4. 돈이 들거나, 내용을 바깥으로 보내거나, 내려받는 일이면 먼저 `asks::permit`으로 물어봅니다. `앱을 끌 때까지 허용`을 받아도 되는 일이면 `Keep`에 어디까지 허락하는지 적습니다. 그 글이 물음에 그대로 보입니다.
5. AI에게 언제 쓸지 더 알려 줘야 하면 `app/prompt.txt`에 한 줄 적습니다.
6. `app/src/tests.rs`에서 실제로 돌려 봅니다.

## 효과 더하기

1. `core/src/model.rs`의 `Effect`에 이름을 넣습니다.
2. 맥: `engine/mac/Sources/DuoEngine/`의 `Model.swift`(`Effect`)와 `Compositor.swift`(색 효과)
3. 윈도우: `engine/src/soft/paint.rs`
4. AI와 화면: `app/src/tools.rs`의 `effect` 목록, `app/ui/app.js`의 `EFFECT`, `app/ui/left.js`의 설명
5. 위의 `soft` 시험으로 두 엔진의 그림을 견줍니다. `DUOCUT_SOFT_OUT`에 나란히 놓은 그림이 남습니다.

## 윈도우에서 확인할 것

윈도우용 코드는 맥에서 쓰고, 깃허브의 윈도우 컴퓨터에서 시험합니다. 그 컴퓨터에는 그래픽 카드가 없어서, 사람이 쓰는 PC에서만 볼 수 있는 것이 많습니다. 해 본 결과는 이슈의 `I tried it on Windows` 양식으로 알려 주세요. 잘 된다는 소식도 필요합니다. 영상과 목소리를 다루는 코드는 `engine/src/windows.rs`에 있습니다.

| 확인할 것 | 해 보는 방법 |
|---|---|
| 세워 찍은 휴대폰 영상 | 미리보기와 내보낸 영상에서 똑바로 서는지. 돌리는 방향은 문서로만 확인했습니다 |
| 아이폰 영상(HEVC), AV1 | Microsoft Store의 'HEVC 비디오 확장', 'AV1 비디오 확장'이 있을 때와 없을 때. 없으면 무엇을 깔지 알려 줘야 합니다 |
| 윈도우 N·KN 판 | '미디어 기능 팩'을 깔고 나면 켜지는지. 깔기 전에는 켜지지 않습니다 |
| 긴 경로 | 전체 경로가 260자를 넘는 영상을 열고 내보내기 |
| 점이 정사각형이 아닌 영상 | DV나 일부 캠코더 영상이 찌그러지지 않는지 |
| 실패한 내보내기 | 디스크를 꽉 채우고 내보낸 뒤, 반쯤 쓴 파일이 남는지 |
| 그래픽 카드가 있을 때 | 엔비디아, AMD, 인텔에서 미리보기와 내보내기. 깃허브의 컴퓨터에는 그래픽 카드가 없어서 CPU로만 시험했습니다 |
| 한국어 목소리 | 윈도우 설정에서 한국어 음성을 더하기 전과 뒤에 목소리 만들기 |
| 휴대폰으로 시킨 일 | 텔레그램이나 디스코드로 긴 일을 시키고 자리를 비웠을 때, 끝날 때까지 컴퓨터가 잠들지 않는지(`app/src/awake.rs`) |
| npm으로 깐 Claude Code·Codex | 말로 시키다가 멈추기. 작업 관리자에 `node`가 남지 않아야 합니다(`ai/src/tree.rs`) |
| ElevenLabs 받아쓰기 | 내 키로 짧은 영상 하나(돈이 듭니다). 가짜 서버로만 시험했습니다(`ai/src/gen.rs`) |
| HEIC·TIFF 그림 | 들어가거나, 안 되면 까닭을 알려 주는지(`engine/src/soft/image.rs`) |
| Ctrl 단축키 | 한글 자판에서도 되는지(`app/ui/keys.js`) |

## 이슈와 개인 정보

이슈와 풀 리퀘스트는 누구나 볼 수 있고, 지워도 남의 컴퓨터에 남을 수 있습니다.

- 내 녹화 영상, 대본, 자막, 편집 파일(`.json`)을 올리지 마세요. 영상이 필요하면 [위의 방법](#만들고-시험하기)으로 가짜를 만들어 보여 주세요.
- API 키, 메신저 토큰, `mcp-key` 파일은 절대 올리지 마세요. 실수로 올렸다면 글을 지우는 것으로는 모자랍니다. 그 서비스에서 키를 없애고 새로 만드세요.
- `duocut.log`와 화면 사진에는 파일 이름과 사용자 이름이 보일 수 있습니다. 올리기 전에 지워 주세요.
- 보안 문제는 이슈 말고 [SECURITY.ko.md](SECURITY.ko.md)에 적힌 방법으로 알려 주세요.

## 라이선스

보내 주신 코드와 글은 이 저장소와 같은 [MIT 라이선스](LICENSE)로 나눕니다. 따로 서명하는 계약서(CLA)는 없습니다. 직접 만들었거나 나눌 권리가 있는 것만 보내 주시고, 다른 곳에서 가져온 것이 있으면 출처와 라이선스를 적어 주세요.
