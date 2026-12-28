![DuoCut, a free and open-source video editor written in Rust. No subscription, no sign-up, no watermark](docs/images/cover.jpg)

# DuoCut

English · [한국어](README.ko.md)

**A free, open-source video editor. Let the AI you already use do the editing.**

DuoCut edits a screen recording and a face recording together. No subscription, no sign-up, no watermark. It is written in [Rust](https://www.rust-lang.org), and all of the source is here under the [MIT licence](LICENSE).

**I don't take money. I do take stars.** Pressing ☆ Star at the top also makes this page easy to find again.

| For Mac | For Windows |
|---|---|
| **[⬇ DuoCut-mac-arm64.dmg](https://github.com/jabiuscom/duocut/releases/latest/download/DuoCut-mac-arm64.dmg)** | **[⬇ DuoCut-windows-x64.exe](https://github.com/jabiuscom/duocut/releases/latest/download/DuoCut-windows-x64.exe)** |
| Apple silicon (M1 or later), macOS 13 or later | Windows 10 or 11 (64-bit). One file, nothing to install |

**The app speaks 14 languages:** English, 한국어, 日本語, 简体中文, 繁體中文, Español, Português (Brasil), Français, Deutsch, Italiano, Русский, Türkçe, Bahasa Indonesia and Tiếng Việt. It follows your computer's language, and shows English if yours is not on the list. You can also pick one in *Settings > General > Language*. Your computer shows a warning the first time you open it; here is [how to get past it](#opening-it-the-first-time). You can also [build it yourself](#build).

**Watch it from install to first video (5:45, in Korean):**

[![Watch on YouTube: from installing DuoCut to the first finished video](docs/images/video.jpg)](https://www.youtube.com/watch?v=Ph6M_nGe_r8)

There is also a [34-second Short](https://www.youtube.com/shorts/e1ZDP28y8ug).

![The editor](docs/images/editor.png)

![Type "Take out my stumble" and that part is cut from the video. A short illustration; the wait for the AI is left out](docs/images/demo.gif)

- **Tell it what to do.** Type "take out the parts where I stumble" and AI makes the edit.
- **Delete the text, cut the video.** Remove a word from the transcript and that moment is gone from the video.
- **Post it.** Make vertical copies and ranking shorts, and upload to YouTube and Instagram from the app.

[See everything it does](#what-it-does).

I take code, too: a one-letter typo fix is fine, and English is welcome. See [CONTRIBUTING.md](CONTRIBUTING.md). Korean is welcome too.

| | Now |
|---|---|
| macOS | Works. Needs an Apple silicon Mac. Built and used on macOS 27.3; on macOS 15 it is started and tested automatically. It is set to open on macOS 13 and later, but 13 and 14 have not been tried yet |
| Windows | A trial version. The 0.10.0 file was built without errors, but **it has not been started on any Windows computer yet**. If it does not work, [0.2.0](https://github.com/jabiuscom/duocut/releases/tag/v0.2.0) (in Korean only) was started, used to edit and used to export on GitHub's Windows machines. Reports are very welcome |

## What it does

**Edit**

- **Screen and face together.** Lines up the two recordings by sound, and switches between screen only, screen with face, and full face. On macOS it also removes the background behind the face. With more cameras or monitors, any source can fill the frame or sit on top, range by range, and named scenes on the keys `1`–`9` switch between them.
- **Record inside the app (macOS; new, tested only with made-up sources, please report problems).** Records every monitor and camera you tick at once, with a microphone and the computer's sound, each source to its own file. Switch scenes with `1`–`9` while recording; the recording opens in the editor in sync with those switches as editable ranges, and the videos you listed (for example wide as switched, and face only) are exported afterwards while the originals stay.
- **Automatic clean-up.** Finds silences and cuts them. You reject the cuts you do not like.
- **Edit by text.** Makes a transcript. Delete words and the video is cut to match; bring them back and the video returns.
- **Captions** made from the transcript, in nine styles.
- **Speed up or slow down** any part from 0.25× to 8×. Voices keep their pitch, and captions follow along.
- **Join and layer.** Joins, splits and reorders clips, and adds titles, pictures, video, sounds, effects, music, an intro and an outro.

**Let AI do it**

- **Ask in your own words.** Use the Claude Code or Codex you installed and signed in to yourself, your own API key (Claude, OpenAI, Gemini), or a model on your own computer. Usage is billed under your own agreement with that provider, not by DuoCut, and you can edit without AI too. One click undoes everything the AI did.
- **From your phone.** Send requests through your own Telegram or Discord bot, and get back frames and the finished video.
- **From your AI tools.** Other AI programs on the same computer, such as Claude Code, can edit in DuoCut directly over MCP. This is off by default, needs a key, and can be limited to looking only.

**Sound and voice**

- **Fix and change the voice.** Noise reduction, clarity, loudness levelling and ten voice effects run on your own computer for free. Lower the music while you speak.
- **Make a narration in several ways.** Write the script, let an AI write it, load it from a text or subtitle file, have the captions read in place, or record yourself with the script on screen (macOS). Pick the voices built into your computer, Gemini, ElevenLabs (including your own voice) or a model on your own machine. Only the lines you change are made again.

**Make what you don't have**

- **Free:** sound effects, music, and motion graphics (Remotion) made on your own computer.
- **Charged by your AI provider:** images, video and speech. The app asks before anything that costs money.
- **Without a recording.** Start from an empty project, or type a topic and let AI make the whole video.

**Shorts and posting**

- **Ranking shorts.** Drop in many clips at once, drag them into order, and get a vertical TOP 5 style countdown with a title, a ranking list and sound effects. Every piece stays editable.
- **Get ready to post.** Checks the video against the published limits of YouTube, Shorts, Reels and TikTok, keeps your title and description, and makes chapters, an SRT file, a cover and a vertical copy.
- **Upload to YouTube.** Connect your own account (you create a free Google Cloud client once), choose privacy or a schedule, and an interrupted upload picks up where it stopped. Private by default.
- **Upload Instagram Reels**, for a business or creator account linked to a Facebook Page, with your own free Meta app. Instagram has no private mode, so a reel is public at once.
- **TikTok** does not accept apps for personal use, so there the app copies your text and opens the video folder and the upload page.
- The AI cannot upload; only you can press the button. See [privacy](docs/privacy.md).

**Your way**

- **Export in 1080p or 4K**, wide, square, tall or in the shape of your recording.
- Shortcuts can be changed, and new projects can start with your own caption style, face position, silence rules and intro.

The original recordings are never changed.

| | macOS | Windows |
|---|---|---|
| Recording inside the app | Yes | Not yet. Record with OBS ([how](docs/recording.md)) |
| Removing the background behind the face | Yes | Not yet. The face is shown in a box |
| Speech to text | The one in macOS (free) or ElevenLabs (paid) | ElevenLabs (paid key; the speech is sent to them) |
| Motion graphics you can see through | Yes | Not yet. They can only be placed as their own clip |
| Opens | mov, mp4, m4v | mov, mp4, m4v, mkv, webm |
| Exports | mp4 (H.264, 30 frames per second) at the original size (up to 4K), wide, square or tall. Pick 1080p or 4K for any of them | Same |

Step by step, with pictures: [How to use DuoCut](docs/guide.md).

What each version added: [CHANGELOG](CHANGELOG.md).

## Opening it the first time

The app has no paid developer signature yet, so macOS and Windows stop it once. Please download it only from [this repository](https://github.com/jabiuscom/duocut/releases).

- **macOS**: open the DMG, drag DuoCut to the *Applications* folder next to it, and open it from there. Press *Done* in the warning, not *Move to Trash*. Then open *System Settings > Privacy & Security*, scroll down to *Security* and press *Open Anyway*, and enter your login password ([Apple's guide](https://support.apple.com/guide/mac-help/mh40616/mac)). The button is there for about an hour after you tried to open the app.
- **Windows**: if your browser holds the download back as uncommon, open the `…` menu next to it and choose *Keep* (Chrome: *Download suspicious file*). Then run the file. If *Windows protected your PC* appears, press *More info*, then *Run anyway*. Smart App Control in Windows 11 blocks unsigned apps with no exception for a single app; please do not turn it off for this one. On the N editions of Windows, add the *Media Feature Pack* under *Optional features* first.

The app does not update itself. Download the new version from the same place and replace the old file; your edits and settings stay.

## Your own AI and keys

There is no AI and no key of ours inside the app. **You connect your own account or key**, and you pay that provider directly. Editing, cutting silences, captions, the built-in sounds and (on macOS) transcription work without any AI.

| In `Settings > Choose an AI` | You need | Cost |
|---|---|---|
| Claude Code, Codex | The program installed on this computer, and signed in once in the terminal | Counts against the account you signed in with |
| Claude, OpenAI, Gemini API | An API key | Pay per use |
| A model on your own computer | Ollama, LM Studio or anything with an OpenAI-style address, and a model that can use tools | None |

Step by step for each one: [docs/connect.md](docs/connect.md).

DuoCut runs the Claude Code or Codex already installed on your computer, unmodified. You sign in through that program; DuoCut does not offer a login, and does not store your sign-in or send it anywhere. Your plan is for you alone, so do not let other people send requests through it. If `ANTHROPIC_API_KEY` is set on your computer, Claude Code bills that key instead of your subscription.

You must be 18 or older to use the Gemini API. In the European Economic Area, Switzerland and the UK, use a key with billing enabled: Google requires the paid service for apps offered to users there.

## Build

macOS needs Xcode 26 or later (checked with 27.3) and [Rust](https://rustup.rs):

```sh
git clone https://github.com/jabiuscom/duocut
cd duocut
./build-mac.sh
open "build/DuoCut.app"
```

Windows needs [Rust](https://rustup.rs), the *Desktop development with C++* workload of Visual Studio Build Tools, and WebView2. `DuoCut.exe` is the whole app in one file, with the licence texts of the code inside it.

```powershell
powershell -ExecutionPolicy Bypass -File build-windows.ps1
& "build\DuoCut\DuoCut.exe"
```

Motion graphics also need Node.js 20 or newer. To record two files at once with OBS, see [docs/recording.md](docs/recording.md).

## Why Rust

The same edit should give the same result on macOS and Windows, while video is handled in the way that suits each system.

- **Shared parts are written once, in Rust:** the edit model, saving and undo, sound analysis, and the links to AI and messengers.
- **The video engine is split.** macOS uses Swift to reach the graphics features of the Mac directly. Windows uses Rust on top of Media Foundation.
- **The window** is HTML, CSS and JavaScript on [Tauri](https://tauri.app).

About 80% of the code in this repository is Rust. [docs/development.md](docs/development.md) has the details.

## Privacy

Editing happens on your computer. These features send something out, and only when you use them:

| Feature | What is sent | Where |
|---|---|---|
| Uploading to YouTube | The finished video, its title, description, cover and settings, when you press upload | Google (YouTube). [More](docs/privacy.md) |
| Uploading to Instagram | The finished video, its description and settings, when you press upload | Meta (Instagram). [More](docs/privacy.md) |
| Asking the AI | Your request, the edit (times, captions, transcript, file names and folder paths), the lists of your recordings, library and projects. Single frames when the AI looks at a scene | The AI you chose |
| Making images or video | Your description and the picture you chose to start from | OpenAI, Google |
| Speech | The text to read | The one you chose (ElevenLabs or Google) |
| ElevenLabs sound effects, music | Your description | ElevenLabs |
| ElevenLabs transcription | The speech in your recording | ElevenLabs |
| macOS transcription, face background removal | Nothing. They run on this computer | |
| Motion graphics | Nothing. The first use downloads the graphics tool (about 1 GB) | npm, Remotion |
| Messenger | Messages, frames, the finished video | Telegram, Discord |
| Checking for a new version (only when you press the button) | Nothing. It only reads the latest version number | GitHub |
| Tools and models you connect yourself | Your description and chosen picture, and what you allow the AI to send | The address of that tool or model |

Claude Code and Codex also keep their own record of the conversation on this computer (`~/.claude/projects`, normally for 30 days, and `~/.codex`). On Windows, the Microsoft WebView2 component that draws the window sends diagnostic data to Microsoft; you choose how much in the Windows diagnostic data settings.

What happens to the content after that follows the provider's terms. If you signed in to Claude Code or Codex with a personal plan, what the app sends may be used to train models, depending on a setting in that account. Turn it off there if you do not want that. On the free tier of the Gemini API, Google uses what you send to improve its products and people may read it, so use a paid key for faces or anything private.

The app asks before anything that costs money, sends speech, downloads something, uses a file outside your recordings and library, or runs code the AI wrote. API keys and bot tokens are kept in the macOS Keychain or the Windows Credential Manager. See [SECURITY.md](SECURITY.md).

## Before you publish a video

DuoCut adds no conditions of its own to the videos you make, and its built-in sound effects, music and graphic templates are free to use. Services the app calls have their own terms (checked in December 2026; please read them yourself before you publish):

- **The voices in macOS**: Apple allows them for personal use only. **Do not use them in a video you publish.**
- **The voices in Windows**: the Windows licence does not say whether audio made with them may be published. To be safe, record your own voice or use a paid ElevenLabs plan.
- **ElevenLabs**: audio made on the free plan may not be used in videos that earn money, and needs elevenlabs.io or 11.ai in the title when you publish it. Upgrading later does not change that. Music needs a paid plan, each plan allows a different size of company, and film, TV, radio and commercial games need a separate agreement ([music terms](https://elevenlabs.io/music-terms)). Do not put artist or songwriter names, song or album titles, or lyrics in the music description.
- **Images, video and speech made with OpenAI or Gemini**: say clearly that they were made with AI ([OpenAI](https://openai.com/policies/sharing-publication-policy/), [Google](https://policies.google.com/terms/generative-ai/use-policy)), and do not make a realistic likeness of a real person without their consent. Edits made by asking the AI, ElevenLabs voices and music, and anything from a model on your own computer are AI-made too.
- **Remotion** (motion graphics): free for individuals, companies of up to three people (founders and contractors count) and non-profits. Schools and public bodies need Remotion's permission first. Others need a [company licence](https://www.remotion.dev/docs/license).
- **Models on your own computer**: conditions differ per model.
- **Video compression (H.264)**: DuoCut uses what macOS and Windows provide. The licences of both systems describe that feature as being for personal, non-commercial use. The same is true of every other editor that uses it.

## What does not work yet

- Every language except Korean was translated by AI and has not been checked by a native speaker. Each one is a single file in [`app/ui/lang`](app/ui/lang), and corrections are welcome. The guides are in English and Korean only, and the comments in the code are mostly Korean.
- Exports are always 30 frames per second, and an export cannot be stopped once it has started.
- If a recording has two audio tracks, the first is taken as the microphone and the second as the computer's sound. You can swap them in the audio tab.
- The app is not signed, so your computer [shows a warning the first time](#opening-it-the-first-time).
- Intel Macs have not been tried. There is no Linux version.

## Contributing and licence

Issues and pull requests in English or Korean are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md). Made by [jabiuscom](https://github.com/jabiuscom) + you. The code is under the [MIT licence](LICENSE).

This is an independent project and is not affiliated with or endorsed by Anthropic, OpenAI, Google, ElevenLabs, Remotion, OBS, Telegram, Discord, Apple or Microsoft, nor with other services or apps that share its name. Product and company names belong to their owners.
