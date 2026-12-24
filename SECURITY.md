# 보안

> **In English.** Please report security problems privately: open this repository's *Security and quality* tab and choose *Report a vulnerability*. Please do not open a public issue, and do not attach recordings or keys. Fixes are made for the latest version only. The rest of this page lists what the app protects (a local-only MCP server with a key, approval dialogs, keys in the system key store, restricted motion code, messenger pairing) and what it cannot protect (other programs run by the same user, the AI services themselves, Codex, unencrypted model servers on your network).

## 알려 주는 방법

보안 문제는 공개 이슈에 쓰지 말고, 이 저장소의 `Security and quality` 탭에서 `Report a vulnerability`를 눌러 알려 주세요. 저장소를 관리하는 사람만 볼 수 있습니다.

- 앱의 판 번호와 운영체제, 따라 할 수 있는 순서, 어떤 피해가 생길 수 있는지 적어 주세요.
- 녹화 영상, 대본, 키는 보내지 마세요. 필요하면 새로 만든 가짜 자료로 보여 주세요.
- 고치기 전까지는 내용을 공개하지 말아 주세요. 답까지 며칠이 걸릴 수 있습니다.
- 고친 것은 가장 새 판에만 넣습니다.

## 앱이 지키는 것

이 앱은 AI에게 편집을 맡깁니다. AI는 영상 속의 말, 웹 페이지, 메신저 글에 숨은 지시에 속을 수 있습니다. 그래서 AI가 할 수 있는 일을 정해 두고, 위험한 일은 사람에게 먼저 묻습니다.

- **바깥 AI 연결(MCP)**: 처음에는 꺼져 있고, `설정 > 일반 > 바깥 AI에서 지시받기`를 켜야 받습니다. 켜도 이 컴퓨터 안(`127.0.0.1`)에서만 받습니다. 요청마다 키가 있어야 하고(저장 폴더의 `mcp-key`), 웹 페이지가 몰래 보낸 요청은 `Origin`과 `Host`를 보고 거절합니다.
- **먼저 묻는 일**: AI가 돈이 드는 것을 만들거나, 말소리나 내용을 다른 서비스로 보내거나, 인터넷에서 내려받거나, 녹화 폴더와 보관함 밖의 파일을 쓰거나, 스스로 쓴 모션 그래픽 코드를 돌리려면 사람이 허락해야 합니다. 정해 둔 시간(처음에는 5분) 동안 답이 없으면 거절로 봅니다. `앱을 끌 때까지 허용`을 고르면, 묻는 글에 적힌 만큼은 앱을 끌 때까지 다시 묻지 않습니다. AI가 쓴 코드, 돈이 드는 영상, 그림을 함께 보내는 만들기, 말소리를 보내는 받아쓰기, 그래픽 도구 내려받기는 할 때마다 묻습니다.
- **키와 토큰**: API 키와 메신저 토큰은 맥 키체인이나 윈도우 자격 증명 관리자에만 저장합니다.
- **모션 그래픽 코드**: AI가 쓴 코드는 믿지 않습니다. 파일, 인터넷, 다른 프로그램에 닿으려는 코드를 먼저 걸러 내고, 코드를 모두 보여 준 뒤 허락을 받습니다. 그리고 파일도 인터넷도 없는 화면 안에서만 돌립니다(`app/motion/draw.cjs`). 맥에서는 그리는 일을 통째로 운영체제의 울타리에 한 번 더 가두고(`app/motion/cage.sb`), 가두지 못하면 AI가 쓴 코드는 그리지 않습니다.
- **메신저**: 사용자가 만든 봇을 연결해야 켜집니다. 앱과 짝을 맞춘 사람의 말만 듣고, 여럿이 있는 방의 말은 듣지 않습니다.

이 가운데 하나라도 피해 갈 수 있으면 보안 문제입니다. 꼭 알려 주세요.

## 앱이 지키지 못하는 것

- **윈도우에서 도는 모션 그래픽 코드**: 윈도우에는 맥과 같은 울타리가 아직 없습니다. 그림을 그리는 크롬에 알려지지 않은 구멍이 있으면, AI가 쓴 코드가 그 구멍으로 빠져나올 수 있습니다. 낯선 글을 다루는 중이면 허락하기 전에 코드를 살펴봐 주세요.
- **같은 사용자로 도는 다른 프로그램**: 이 컴퓨터에 이미 나쁜 프로그램이 돌고 있으면 저장 폴더의 편집과 `mcp-key`를 읽을 수 있습니다.
- **AI 회사로 간 내용**: 고른 AI에는 부탁한 글, 대본과 자막, 파일 이름과 폴더 위치(사용자 이름이 들어 있을 수 있습니다), 녹화·보관함·프로젝트의 목록, 장면 그림이 갑니다. 그 뒤는 그 회사의 약관을 따릅니다. 보내고 싶지 않으면 내 컴퓨터에서 도는 모델을 고르세요.
- **명령줄 AI가 남기는 기록**: Claude Code와 Codex는 주고받은 말(대본이 들어 있을 수 있습니다)을 이 컴퓨터의 자기 폴더에 따로 남깁니다. DuoCut에서 새 대화를 시작하거나 프로젝트를 지워도 그것은 남습니다.
- **Codex**: 원래 이 컴퓨터의 파일을 읽을 수 있는 프로그램입니다. 앱이 그런 기능을 끄고 돌리지만, Codex의 판이 바뀌면 모두 막는다고 장담할 수 없습니다.
- **내 네트워크의 모델 서버**: 집이나 회사 안의 주소는 암호화하지 않은 `http`도 받습니다. 같은 네트워크에 있는 사람이 내용을 엿볼 수 있습니다.
- **메신저 회사**: 메신저로 주고받은 글과 영상은 텔레그램이나 디스코드의 서버를 거칩니다.
- **받은 앱이 진짜인지**: 아직 정식 서명이 없어서 운영체제가 대신 확인해 주지 못합니다. 앱은 [이 저장소의 Releases](https://github.com/jabiuscom/duocut/releases)에서만 받으세요. 이 저장소의 코드로 깃허브에서 만든 파일인지는 `gh attestation verify <받은 파일> --repo jabiuscom/duocut`으로 확인할 수 있습니다([깃허브 안내](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)).
