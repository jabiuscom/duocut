# Security

[한국어](SECURITY.ko.md)

## How to report

Please do not write about security problems in a public issue. Open this repository's *Security and quality* tab and press *Report a vulnerability*. Only the people who maintain the repository can see it.

- Include the app's version, your operating system, steps to reproduce it, and what harm it could do.
- Do not send recordings, transcripts or keys. If something is needed, show it with fake material made for the purpose.
- Please do not make the details public until it is fixed. An answer may take a few days.
- Fixes go into the latest version only.

## What the app protects

This app hands editing over to an AI. An AI can be fooled by instructions hidden in the speech of a video, a web page or a messenger message. So what the AI can do is limited, and anything risky is put to a person first.

- **Connections from outside AIs (MCP)**: off at first; accepted only after you turn on *Settings > General > Take orders from an outside AI (MCP)*. Even then, they are accepted only from inside this computer (`127.0.0.1`). Every request needs a key (`mcp-key` in the data folder), and requests sent secretly by a web page are refused by checking `Origin` and `Host`.
- **What is asked first**: a person has to allow it before the AI makes something that costs money, sends speech or content to another service, downloads from the internet, uses a file outside the recordings folder and the library, or runs motion graphics code it wrote itself. No answer within a set time (5 minutes at first) counts as a refusal. If you choose *Allow until I quit the app*, the app does not ask again until you quit it, as far as the question says. Code the AI wrote, video that costs money, making something with a picture sent along, transcription that sends speech, and downloading the graphics tool are asked about every time.
- **Keys and tokens**: API keys, messenger tokens and the keys for YouTube and Instagram are stored only in the macOS Keychain or the Windows Credential Manager.
- **Motion graphics code**: code written by the AI is not trusted. Code that tries to reach files, the internet or other programs is filtered out first, then all of the code is shown to you and you are asked for permission. It then runs only inside a page that has no files and no internet (`app/motion/draw.cjs`). On macOS the whole drawing job is shut in once more by the operating system's sandbox (`app/motion/cage.sb`), and if that fails, code written by the AI is not drawn.
- **Messenger**: on only after you connect a bot you made yourself. It listens only to the person paired with the app, and not to messages in rooms with several people.

If any one of these can be bypassed, that is a security problem. Please do report it.

## What the app cannot protect

- **Motion graphics code on Windows**: Windows does not have a sandbox like the one on macOS yet. If the Chrome that draws the graphics has an unknown hole, code written by the AI could escape through it. If you are working with text from someone you do not know, please look through the code before you allow it.
- **Other programs running as the same user**: if a malicious program is already running on this computer, it can read the edits and `mcp-key` in the data folder.
- **What has gone to the AI company**: the AI you chose receives your request, the transcript and captions, file names and folder locations (which may contain your user name), the lists of your recordings, library and projects, and frames. After that, the company's terms apply. If you do not want to send these, choose a model that runs on your own computer.
- **Records kept by command-line AIs**: Claude Code and Codex keep their own record of the conversation (which may contain the transcript) in their own folders on this computer. It stays there even if you start a new conversation or delete the project in DuoCut.
- **Codex**: by design, it is a program that can read the files on this computer. The app runs it with those features turned off, but cannot promise that everything stays blocked when the Codex version changes.
- **Model servers on your network**: for addresses inside your home or company, unencrypted `http` is accepted too. Someone on the same network could look at the content.
- **Messenger companies**: messages and videos exchanged over a messenger pass through the servers of Telegram or Discord.
- **Whether the app you downloaded is genuine**: there is no proper signature yet, so the operating system cannot check it for you. Download the app only from [this repository's Releases](https://github.com/jabiuscom/duocut/releases). You can check that your file is the same as the one uploaded with the `SHA256SUMS.txt` that comes with the release (`shasum -a 256 <downloaded file>`).
