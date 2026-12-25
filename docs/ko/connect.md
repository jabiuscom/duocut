# 내 AI와 키 연결하기

[English](../connect.md)

DuoCut 안에는 AI도, 만든 사람의 키도 들어 있지 않습니다. **각자 자기 계정과 키, 내 컴퓨터의 모델을 연결해 씁니다.** 요금은 그 회사에 직접 내고, DuoCut은 받지 않습니다.

아무것도 연결하지 않아도 편집, 무음 자르기, 자막, 기본 효과음과 배경 음악은 됩니다. 맥에서는 받아쓰기와 얼굴 배경 지우기도 됩니다.

| 하고 싶은 일 | 연결할 수 있는 것 |
|---|---|
| 말로 편집 시키기 | [Claude Code](#claude-code), [Codex](#codex), [API 키](#api-키)(Claude, OpenAI, Gemini), [내 컴퓨터의 모델](#내-컴퓨터의-모델) |
| 이미지 만들기 | [API 키](#api-키)(OpenAI, Gemini), [내 컴퓨터의 생성 모델](#내-컴퓨터의-생성-모델) |
| 영상 만들기 | [API 키](#api-키)(Gemini), [내 컴퓨터의 생성 모델](#내-컴퓨터의-생성-모델) |
| 목소리 | 앱의 기본 기능, [API 키](#api-키)(Gemini, ElevenLabs), [내 컴퓨터의 생성 모델](#내-컴퓨터의-생성-모델) |
| 효과음, 배경 음악 | 앱의 기본 기능, [API 키](#api-키)(ElevenLabs), [내 컴퓨터의 생성 모델](#내-컴퓨터의-생성-모델) |
| 말소리를 글자로 | 맥의 기본 기능, [API 키](#api-키)(ElevenLabs) |
| 움직이는 그래픽 | [Node.js](https://nodejs.org) 20 이상. 처음 쓸 때 앱이 그래픽 도구를 받아도 되는지 묻습니다 |
| 다른 AI 프로그램에서 DuoCut 조종하기 | [MCP](#다른-ai-프로그램에서-duocut-조종하기) |
| 휴대폰에서 시키기 | [텔레그램, 디스코드](#휴대폰에서-시키기) |
| 유튜브에 바로 올리기 | [유튜브 계정](#유튜브-계정) |
| 인스타그램 릴스 바로 올리기 | [인스타그램 계정](#인스타그램-계정) |

고르는 곳은 모두 오른쪽 위의 `설정`에 있습니다.

## 쓰던 구독으로

이 컴퓨터에 설치해 둔 프로그램을 DuoCut이 고치지 않고 그대로 불러 씁니다. 로그인은 그 프로그램에서 직접 하고, DuoCut은 로그인을 대신해 주거나 로그인 정보를 저장하거나 어디로 보내지 않습니다. 쓴 만큼 로그인한 계정의 사용량에서 빠집니다. 구독은 본인만 쓰게 되어 있으니 다른 사람이 시키게 하지 마세요.

Claude 앱이나 ChatGPT 앱과는 다른 프로그램이라, 그 앱을 쓰고 있어도 한 번 설치해야 합니다. `설정 > AI 고르기 > 말로 편집 시키기`에서 `Claude Code`나 `Codex`를 고르면 아래의 한 줄을 복사하는 버튼이 나옵니다. 터미널을 열고 붙여 넣은 뒤 Enter를 누르세요. 브라우저가 열리면 쓰던 계정으로 로그인합니다.

- **맥**: `⌘`와 스페이스를 함께 누르고 `터미널`이라고 적은 뒤 Enter를 누르면 터미널이 열립니다.
- **윈도우**: 시작 단추를 오른쪽 단추로 누르고 `터미널`이나 `Windows PowerShell`을 고릅니다.

### Claude Code

Claude의 유료 요금제(Pro 이상)가 있어야 합니다. 무료 계정으로는 쓸 수 없습니다.

맥:

```sh
curl -fsSL https://claude.ai/install.sh | bash && ~/.local/bin/claude auth login
```

윈도우:

```powershell
irm https://claude.ai/install.ps1 | iex; & "$env:USERPROFILE\.local\bin\claude.exe" auth login
```

그다음 DuoCut에서 `다시 확인`을 누르면 로그인되어 있는지 알려 줍니다. 그래도 없다고 나오면 DuoCut을 껐다 켜세요. 공식 안내: [설치](https://code.claude.com/docs/ko/setup), [터미널이 처음이라면](https://code.claude.com/docs/ko/terminal-guide)

컴퓨터에 `ANTHROPIC_API_KEY`를 적어 두었다면 Claude Code는 구독 대신 그 키로 돈을 냅니다.

### Codex

ChatGPT Plus 이상이면 됩니다. 설치 끝에 `Start Codex now?`라고 물으면 `n`을 누르세요.

맥:

```sh
curl -fsSL https://chatgpt.com/codex/install.sh | sh && ~/.local/bin/codex login
```

윈도우:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://chatgpt.com/codex/install.ps1 | iex"; & "$env:LOCALAPPDATA\Programs\OpenAI\Codex\bin\codex.exe" login
```

그다음 DuoCut에서 `다시 확인`을 누릅니다. [공식 안내](https://learn.chatgpt.com/ko-KR/docs/codex/cli)

개인 요금제로 로그인했다면, 계정의 설정에 따라 보낸 글과 장면 그림이 AI를 가르치는 데 쓰일 수 있습니다. 원하지 않으면 그 회사의 계정 설정에서 끄세요. Claude Code도 같습니다.

## API 키

`설정 > AI 고르기`에서 회사를 고르고 `키 받는 곳 열기`를 누르면 그 회사의 페이지가 열립니다. 거기서 키를 만들어 붙여 넣습니다. 키는 맥의 키체인이나 윈도우의 자격 증명 관리자에만 저장하고, 그 회사로 요청을 보낼 때만 꺼냅니다.

| 회사 | 키 받는 곳 | 되는 일 | 알아 둘 것 |
|---|---|---|---|
| Claude | [platform.claude.com](https://platform.claude.com/keys/api-keys) | 말로 편집 시키기 | 만들 때 작업 공간(workspace)을 하나 고릅니다. 키는 한 번만 보입니다 |
| OpenAI | [platform.openai.com](https://platform.openai.com/api-keys) | 말로 편집 시키기, 이미지 | ChatGPT 구독과는 따로 돈을 냅니다 |
| Gemini | [aistudio.google.com](https://aistudio.google.com/apikey) | 말로 편집 시키기, 이미지, 영상, 목소리 | 만 18세부터 쓸 수 있습니다. 무료로 쓰면 보낸 내용을 구글이 제품을 개선하는 데 쓰고 사람이 읽어 볼 수도 있습니다. 유럽경제지역, 스위스, 영국에서는 결제가 연결된 키로 쓰세요 |
| ElevenLabs | [elevenlabs.io](https://elevenlabs.io/app/developers/api-keys) | 목소리, 효과음, 배경 음악, 받아쓰기 | 키에 제한을 걸었다면 쓸 기능을 켜 둡니다 |

말로 편집 시키는 데 쓰려면 `모델`의 `목록 보기`에서 모델을 고르세요. Claude는 비워 두어도 됩니다.

- 돈이 드는 만들기는 앱이 어림한 값을 보여 줍니다. AI가 스스로 만들려고 할 때는 먼저 묻습니다.
- 회사 페이지에서 한 달에 쓸 돈의 한도를 정해 두면 안심하고 쓸 수 있습니다.
- 키를 지우려면 같은 자리에서 `지우기`를 누릅니다. 회사 페이지에서도 지우면 그 키는 어디서도 쓸 수 없습니다.
- 키를 이슈나 화면 녹화에 보이지 않게 조심해 주세요.

## 내 컴퓨터의 모델

인터넷도 돈도 들지 않습니다. OpenAI와 같은 방식으로 답하는 프로그램이면 되고, **도구(tools)를 쓸 줄 아는 모델**이어야 편집할 수 있습니다.

| 프로그램 | 주소 | 준비 |
|---|---|---|
| [Ollama](https://ollama.com/download) | `http://localhost:11434/v1` | [도구를 쓸 줄 아는 모델](https://ollama.com/search?c=tools)을 받습니다 |
| [LM Studio](https://lmstudio.ai/download) | `http://localhost:1234/v1` | 모델을 받고, Developer 탭에서 서버를 켭니다 |

1. 프로그램에서 모델을 내려받고, 그 프로그램의 설정에서 문맥 길이(Context length)를 64,000 이상으로 올립니다. 짧으면 지시가 잘려 엉뚱하게 답합니다.
2. `설정 > AI 고르기 > 말로 편집 시키기`에서 `내 컴퓨터의 모델`을 고르고 주소를 적습니다. `Ollama`와 `LM Studio` 버튼을 누르면 주소가 채워집니다.
3. `모델`의 `목록 보기`를 눌러 고릅니다.

집이나 회사 안의 다른 컴퓨터에서 도는 모델도 됩니다. 처음 연결할 때 맥이 로컬 네트워크의 기기를 찾아도 되는지 물으면 허용하세요. 바깥 주소는 `https://`만 받습니다. 작은 모델은 부탁을 자주 놓칩니다. 잘 안 되면 더 큰 모델로 바꿔 보세요.

## 내 컴퓨터의 생성 모델

이미지, 영상, 소리를 만드는 모델을 이미 돌리고 있다면 `설정 > 로컬 모델 > 추가`에서 연결합니다. DuoCut이 모델을 내려받지는 않습니다.

| 방식 | 적을 것 |
|---|---|
| [ComfyUI](https://docs.comfy.org) | 주소(보통 `http://127.0.0.1:8188`)와, ComfyUI에서 `File > Export Workflow (API)`로 저장한 작업 흐름 |
| Stable Diffusion WebUI | 주소(보통 `http://127.0.0.1:7860`). `--api`를 붙여 켜 두어야 합니다 |
| 명령 실행 | 글을 받아 파일을 만드는 명령. 예: `my-model --text {prompt} --out {output}` |

연결한 것은 `만들기` 탭의 `만드는 곳`에 나옵니다. 명령은 이 컴퓨터에서 그대로 실행되니 믿을 수 있는 것만 넣으세요.

## 다른 회사의 도구 붙이기

말로 시킬 때 AI가 다른 회사의 만들기 도구(MCP)도 쓰게 할 수 있습니다. `설정 > 외부 도구`에서 주소나 명령을 넣거나, claude.ai에 연결해 둔 도구를 찾아 켭니다. Claude Code를 골랐을 때만 되고, 쓸 때마다 앱이 허락을 묻습니다.

## 다른 AI 프로그램에서 DuoCut 조종하기

앱 안의 대화창 대신, 터미널의 Claude Code처럼 [MCP](https://modelcontextprotocol.io)를 쓸 줄 아는 프로그램에서 DuoCut을 바로 부릴 수도 있습니다.

1. `설정 > 바깥 AI`를 켭니다. 고치지 못하게 하려면 `보기만`을 고릅니다.
2. Claude Code라면 `명령 복사`를 눌러 터미널에 붙여 넣습니다. Codex라면 `설정 복사`를 눌러 `~/.codex/config.toml`(윈도우는 `%USERPROFILE%\.codex\config.toml`) 파일의 끝에 붙여 넣습니다. 다른 프로그램이라면 주소와 키를 복사해 넣습니다.
3. DuoCut을 켜 둔 채로, 그 프로그램에 "DuoCut에서 가장 최근 녹화를 열고 무음을 잘라 줘"처럼 말합니다.

이 컴퓨터 안에서만, 키를 아는 프로그램만 접속할 수 있습니다. 끄거나 키를 새로 만들면 바로 끊깁니다.

## 휴대폰에서 시키기

`설정 > 메신저`에 순서가 적혀 있습니다. 나만 쓰는 봇을 하나 만들고(텔레그램은 BotFather, 디스코드는 개발자 페이지), 토큰을 붙여 넣고, 앱이 보여 주는 번호를 내 휴대폰에서 봇에게 보내면 짝이 맺어집니다. 짝을 맺은 한 사람의 말만 듣습니다.

말로 시키는 것 말고, AI 없이 바로 듣는 명령도 있습니다. 디스코드에서는 `/` 대신 `!`를 붙입니다.

| 명령 | 하는 일 |
|---|---|
| `/state`, `/shot` | 지금 상태, 지금 장면 |
| `/list`, `/open 2` | 최근 프로젝트 보기, 목록의 2번 열기 |
| `/undo`, `/redo` | 되돌리기, 다시 하기 |
| `/export` | 완성해서 받기 |
| `/stop`, `/new` | 하던 일 멈추기, 새 대화 |

편집할 때마다 장면 그림을 받을지, DuoCut이 켜지면 알림을 받을지도 그 화면에서 정합니다. 허락을 묻고 기다리는 시간은 `설정 > 일반`에서 늘릴 수 있습니다.

## 유튜브 계정

`설정 > 유튜브`에서 연결합니다. 처음 한 번 10분쯤 걸리고 무료입니다. 유튜브는 앱마다 구글 프로젝트를 요구하는데, DuoCut은 키를 넣어 나눠 주지 않으므로 자기 것을 만들어 씁니다.

1. [구글 클라우드](https://console.cloud.google.com/projectcreate)에서 채널이 있는 계정으로 프로젝트를 만듭니다.
2. [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com)를 켭니다.
3. [인증 화면](https://console.cloud.google.com/auth/overview)을 만듭니다. 사용자 유형에 `Personal`이 있으면 고릅니다. 본인만 쓰는 방식이라 심사가 없습니다. 없으면 `외부`로 만들고 `앱 게시`를 누릅니다. 게시하지 않으면 7일마다 다시 로그인해야 합니다.
4. [클라이언트](https://console.cloud.google.com/auth/clients)를 `데스크톱 앱`으로 만들고, 그 자리에서 JSON을 내려받습니다.
5. 앱에서 그 파일을 고르고 `구글로 로그인`을 누릅니다. 권한 두 가지에 모두 표시합니다. "확인하지 않은 앱"이라고 나오면, 자기가 만든 프로젝트의 이름이 맞는지 보고 `고급`으로 이어 갑니다.

받은 JSON 파일은 남에게 주거나 공개 저장소에 올리지 마세요. 앱에 넣은 뒤에는 지워도 됩니다. 앱이 받는 권한과 보관하는 것은 [개인정보 안내](privacy.md)에 있습니다.

## 인스타그램 계정

`설정 > 인스타그램`에서 연결합니다. 처음 한 번이고 무료입니다. 이 컴퓨터의 영상을 바로 올리는 길을 메타가 [페이스북 로그인 방식에만 열어 두어서](https://developers.facebook.com/docs/instagram-platform/content-publishing/resumable-uploads), 페이스북 페이지가 있어야 합니다.

1. 인스타그램 앱에서 계정을 비즈니스나 크리에이터로 바꾸고, 내 페이스북 페이지에 연결합니다.
2. [메타 개발자 화면](https://developers.facebook.com/apps/)에서 앱을 만들고, 인스타그램 콘텐츠를 관리하는 사용 사례를 고릅니다.
3. `앱 설정 > 기본 설정`에서 앱 ID와 앱 시크릿 코드를 복사합니다.
4. [그래프 API 탐색기](https://developers.facebook.com/tools/explorer/)에서 그 앱을 고르고 권한 `instagram_basic`, `instagram_content_publish`, `pages_show_list`, `pages_read_engagement`를 더해 토큰을 만듭니다. 페이지를 고르라고 하면 1번의 페이지를 고릅니다. 페이지를 비즈니스 관리자로 관리한다면 `ads_management`도 필요합니다.
5. 셋을 앱에 넣고 `연결`을 누릅니다. 탐색기의 토큰은 한두 시간이면 끝나므로 바로 넣습니다. 앱이 오래 쓰는 것으로 바꿉니다.
6. 메타 앱을 `라이브`로 바꿉니다. [개발 모드에서 올린 것은 앱에 등록된 사람에게만 보일 수 있습니다](https://developers.facebook.com/docs/development/build-and-test/app-modes).

메타의 화면은 자주 바뀌어서 이름이 다를 수 있습니다. 앱 시크릿 코드와 토큰은 남에게 주지 마세요.

영상은 mp4나 mov, 3초부터 15분까지, 300MB까지입니다. 비공개로 올리거나 예약하는 기능은 없습니다.

### 틱톡은 왜 바로 올리지 않나요

틱톡은 심사받지 않은 앱으로 올린 것을 [나만 볼 수 있게 묶어 두고](https://developers.tiktok.com/doc/content-sharing-guidelines), [개인용 앱은 심사에서 받지 않습니다](https://developers.tiktok.com/doc/app-review-guidelines). 그래서 앱은 글을 복사하고 영상 폴더와 올리기 화면을 여는 데까지만 합니다.

## 무엇이 어디로 가는지

[README의 표](../../README.ko.md#무엇이-어디로-가는지)에 적혀 있습니다. 앱이 지키는 것과 지키지 못하는 것은 [보안](../../SECURITY.ko.md)에 있습니다.
