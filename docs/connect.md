# Connect your own AI and keys

[한국어](ko/connect.md)

There is no AI inside DuoCut, and no key belonging to its makers. **You connect your own account, your own key or a model on your own computer.** You pay that provider directly; DuoCut takes nothing.

Without connecting anything you can still edit, cut silences, add captions, and use the built-in sound effects and background music. On a Mac, transcription and removing the background behind the face work too.

| What you want to do | What you can connect |
|---|---|
| Edit by asking | [Claude Code](#claude-code), [Codex](#codex), an [API key](#api-keys) (Claude, OpenAI, Gemini), [a model on your computer](#a-model-on-your-computer) |
| Make images | An [API key](#api-keys) (OpenAI, Gemini), [a generation model on your computer](#generation-models-on-your-computer) |
| Make video | An [API key](#api-keys) (Gemini), [a generation model on your computer](#generation-models-on-your-computer) |
| Voices | Built in, an [API key](#api-keys) (Gemini, ElevenLabs), [a generation model on your computer](#generation-models-on-your-computer) |
| Sound effects, background music | Built in, an [API key](#api-keys) (ElevenLabs), [a generation model on your computer](#generation-models-on-your-computer) |
| Speech to text | Built into macOS, an [API key](#api-keys) (ElevenLabs) |
| Moving graphics | [Node.js](https://nodejs.org) 20 or later. The first time, the app asks whether it may download the graphics tool |
| Control DuoCut from another AI program | [MCP](#control-duocut-from-another-ai-program) |
| Ask from your phone | [Telegram, Discord](#ask-from-your-phone) |
| Upload straight to YouTube | [A YouTube account](#youtube-account) |
| Post Instagram reels directly | [An Instagram account](#instagram-account) |

You choose all of these in `Settings` at the top right.

## With a subscription you already have

DuoCut runs the program installed on this computer as it is, unmodified. You sign in through that program yourself; DuoCut does not sign in for you, store your sign-in or send it anywhere. What you use counts against the account you signed in with. A subscription is for you alone, so do not let other people send requests through it.

These programs are not the same as the Claude app or the ChatGPT app, so you need to install them once even if you use those apps. Choose `Claude Code` or `Codex` in `Settings > Choose an AI > Editing by words`, and a button appears that copies the line below. Open a terminal, paste it and press Enter. When the browser opens, sign in with the account you use.

- **Mac**: press `⌘` and Space together, type `Terminal` and press Enter to open the terminal.
- **Windows**: right-click the Start button and choose `Terminal` or `Windows PowerShell`.

### Claude Code

You need a paid Claude plan (Pro or higher). It does not work with a free account.

Mac:

```sh
curl -fsSL https://claude.ai/install.sh | bash && ~/.local/bin/claude auth login
```

Windows:

```powershell
irm https://claude.ai/install.ps1 | iex; & "$env:USERPROFILE\.local\bin\claude.exe" auth login
```

Then press `Check again` in DuoCut and it tells you whether you are signed in. If it still says the program is not there, quit DuoCut and open it again. Official guides: [setup](https://code.claude.com/docs/en/setup), [if the terminal is new to you](https://code.claude.com/docs/en/terminal-guide)

If `ANTHROPIC_API_KEY` is set on your computer, Claude Code bills that key instead of your subscription.

### Codex

ChatGPT Plus or higher is enough. If the installer ends by asking `Start Codex now?`, press `n`.

Mac:

```sh
curl -fsSL https://chatgpt.com/codex/install.sh | sh && ~/.local/bin/codex login
```

Windows:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://chatgpt.com/codex/install.ps1 | iex"; & "$env:LOCALAPPDATA\Programs\OpenAI\Codex\bin\codex.exe" login
```

Then press `Check again` in DuoCut. [Official guide](https://learn.chatgpt.com/docs/codex/cli)

If you signed in with a personal plan, the text and scene pictures you send may be used to train the AI, depending on your account settings. If you do not want that, turn it off in that provider's account settings. The same goes for Claude Code.

## API keys

Choose a provider in `Settings > Choose an AI` and press `Open the page to get a key` to open that provider's page. Make a key there and paste it in. Keys are stored only in the macOS Keychain or the Windows Credential Manager, and taken out only to send a request to that provider.

| Provider | Where to get a key | What it does | Good to know |
|---|---|---|---|
| Claude | [platform.claude.com](https://platform.claude.com/keys/api-keys) | Edit by asking | You choose a workspace when you make it. The key is shown only once |
| OpenAI | [platform.openai.com](https://platform.openai.com/api-keys) | Edit by asking, images | Billed separately from a ChatGPT subscription |
| Gemini | [aistudio.google.com](https://aistudio.google.com/apikey) | Edit by asking, images, video, voices | You must be 18 or older. If you use it for free, Google uses what you send to improve its products and people may read it. In the European Economic Area, Switzerland and the UK, use a key with billing enabled |
| ElevenLabs | [elevenlabs.io](https://elevenlabs.io/app/developers/api-keys) | Voices, sound effects, background music, transcription | If you restricted the key, allow the features you will use |

To use a key for editing by asking, choose a model with `Show list` under `Model`. For Claude you can leave it empty.

- Before making something that costs money, the app shows an estimate. When the AI wants to make something on its own, it asks first.
- Set a monthly spending limit on the provider's page and you can use it without worrying.
- To remove a key, press `Delete` in the same place. If you also delete it on the provider's page, that key no longer works anywhere.
- Please take care that your key does not show up in an issue or a screen recording.

## A model on your computer

This needs no internet and costs nothing. Any program that answers in the same way as OpenAI will do, but the model must be **able to use tools** to edit.

| Program | Address | To prepare |
|---|---|---|
| [Ollama](https://ollama.com/download) | `http://localhost:11434/v1` | Download [a model that can use tools](https://ollama.com/search?c=tools) |
| [LM Studio](https://lmstudio.ai/download) | `http://localhost:1234/v1` | Download a model and start the server in the Developer tab |

1. Download a model in the program, and raise the context length to 64,000 or more in that program's settings. If it is too short, the instructions get cut off and the answers make no sense.
2. In `Settings > Choose an AI > Editing by words`, choose `A model on my computer` and enter the address. The `Ollama` and `LM Studio` buttons fill it in for you.
3. Press `Show list` under `Model` and choose one.

A model running on another computer at home or at work is fine too. If the Mac asks on the first connection whether the app may find devices on your local network, allow it. For outside addresses, only `https://` is accepted. Small models often miss what you ask. If it does not go well, try a bigger one.

## Generation models on your computer

If you already run a model that makes images, video or sound, connect it in `Settings > Local models > Add…`. DuoCut does not download models.

| Type | What to enter |
|---|---|
| [ComfyUI](https://docs.comfy.org) | The address (usually `http://127.0.0.1:8188`) and a workflow saved in ComfyUI with `File > Export Workflow (API)` |
| Stable Diffusion WebUI | The address (usually `http://127.0.0.1:7860`). It must be started with `--api` |
| Run a command | A command that takes text and makes a file. For example: `my-model --text {prompt} --out {output}` |

What you connect appears under `Made by` in the `Create` tab. Commands run on this computer exactly as written, so only enter ones you trust.

## Add tools from other companies

When you edit by asking, the AI can also use other companies' creation tools (MCP). In `Settings > Outside tools`, enter an address or a command, or find the tools you connected on claude.ai and turn them on. This works only when Claude Code is chosen, and the app asks for your permission every time one is used.

## Control DuoCut from another AI program

Instead of the chat inside the app, you can drive DuoCut directly from a program that can use [MCP](https://modelcontextprotocol.io), such as Claude Code in the terminal.

1. Turn on `Settings > Outside AI`. To keep it from changing anything, choose `View only`.
2. For Claude Code, press `Copy command` and paste it into the terminal. For Codex, press `Copy settings` and paste it at the end of `~/.codex/config.toml` (`%USERPROFILE%\.codex\config.toml` on Windows). For other programs, copy in the address and the key.
3. With DuoCut open, tell that program something like "Open the latest recording in DuoCut and cut the silences".

Only programs on this computer that know the key can connect. Turn it off or make a new key and they are disconnected at once.

## Ask from your phone

The steps are in `Settings > Messenger`. Make a bot that only you use (BotFather for Telegram, the developer page for Discord), paste in its token, and send the number the app shows to the bot from your phone. That pairs them. The bot listens only to the one person it is paired with.

Besides plain requests, there are commands that work right away without AI. On Discord, use `!` instead of `/`.

| Command | What it does |
|---|---|
| `/state`, `/shot` | The current state, the current frame |
| `/list`, `/open 2` | Show recent projects, open number 2 on the list |
| `/undo`, `/redo` | Undo, redo |
| `/export` | Export and receive the finished video |
| `/stop`, `/new` | Stop what it is doing, start a new conversation |

On the same screen you choose whether to get a picture of the scene after every edit and whether to be told when DuoCut opens. You can lengthen the time it waits for your permission in `Settings > General`.

## YouTube account

Connect it in `Settings > YouTube`. You do this once; it takes about 10 minutes and is free. YouTube requires a Google project for every app, and DuoCut does not hand out a key inside the app, so you make your own.

1. In [Google Cloud](https://console.cloud.google.com/projectcreate), make a project with the account that has your channel.
2. Turn on the [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
3. Set up the [consent screen](https://console.cloud.google.com/auth/overview). If you see `Personal` as a user type, choose it. Only you can use it, so there is no review. If you do not see it, choose `External` and press `Publish app`. Without publishing, you have to sign in again every 7 days.
4. Make a [client](https://console.cloud.google.com/auth/clients) of type `Desktop app`, and download the JSON there and then.
5. Choose that file in the app and press `Sign in with Google`. Tick both permissions. If it says Google hasn't verified the app, check that the name is the project you made and continue through `Advanced`.

Do not give the JSON file to anyone or put it in a public repository. Once it is in the app you can delete it. The permissions the app asks for and what it keeps are in [Privacy](privacy.md).

## Instagram account

Connect it in `Settings > Instagram`. You do this once, and it is free. Meta allows videos to be posted directly from this computer [only through Facebook Login](https://developers.facebook.com/docs/instagram-platform/content-publishing/resumable-uploads), so you need a Facebook Page.

1. In the Instagram app, change your account to a business or creator account and link it to your Facebook Page.
2. On [Meta's developer site](https://developers.facebook.com/apps/), create an app and choose the use case for managing Instagram content.
3. Copy the app ID and the app secret from `App settings > Basic`.
4. In the [Graph API Explorer](https://developers.facebook.com/tools/explorer/), choose that app, add the permissions `instagram_basic`, `instagram_content_publish`, `pages_show_list` and `pages_read_engagement`, and generate a token. If it asks you to choose a Page, choose the one from step 1. If you manage the Page through Business Manager, you also need `ads_management`.
5. Enter all three in the app and press `Connect`. The Explorer's token runs out in an hour or two, so enter it right away. The app exchanges it for a long-lasting one.
6. Switch the Meta app to `Live`. [What you post in development mode may be visible only to people registered in the app](https://developers.facebook.com/docs/development/build-and-test/app-modes).

Meta changes its pages often, so names may differ. Do not give the app secret or the token to anyone.

Videos can be mp4 or mov, from 3 seconds to 15 minutes, up to 300 MB. There is no way to post privately or on a schedule.

### Why not post straight to TikTok?

TikTok [keeps posts from apps it has not reviewed visible only to you](https://developers.tiktok.com/doc/content-sharing-guidelines), and [does not accept apps for personal use for review](https://developers.tiktok.com/doc/app-review-guidelines). So the app goes only as far as copying the text and opening the video folder and the upload page.

## What goes where

It is in [the table in the README](../README.md#privacy). What the app protects, and what it cannot, is in [Security](../SECURITY.md).
