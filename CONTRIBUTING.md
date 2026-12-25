# Contributing

[한국어](CONTRIBUTING.ko.md)

Send small fixes straight away. For anything big, please talk about it in an issue first. It would be a shame if something you worked hard on could not be used because it went in a different direction.

What helps most right now is **trying the app on Windows**. Even one item from [What to check on Windows](#what-to-check-on-windows) below is a great help.

Issues, pull requests and comments in the code can be in English or Korean.

## What you need

- **macOS**: Xcode 26 or later (Swift comes with it) and a macOS that runs it. Checked with macOS 27.3 and Xcode 27.3. The app you build is set to open on macOS 13 and later.
- **Windows**: 64-bit Windows 10 or 11, the *Desktop development with C++* workload of Visual Studio Build Tools, and WebView2 (included in Windows 11)
- **Both**: [rustup](https://rustup.rs). The Rust version to use is written in `rust-toolchain.toml`, so it is downloaded by itself.

Install these only when you need them:

- Node.js 20 or newer: for making motion graphics. The first time, the app asks and then downloads Remotion (about 1 GB). Remotion has a different [licence](https://www.remotion.dev/docs/license) from this repository. It is free for individuals, companies of up to three people (founders and contractors count) and non-profits; bigger companies have to pay.
- ffmpeg: for testing the Windows compositing code on a Mac. The app does not use it.
- NASM, CMake: if building the app on Windows stops with an error saying they cannot be found.
- Python 3: for running `tools/smoke.py`.

## Building and testing

```sh
./build-mac.sh                    # macOS: build/DuoCut.app
powershell -ExecutionPolicy Bypass -File build-windows.ps1    # Windows: build\DuoCut\DuoCut.exe

DUOCUT_KEYS=memory cargo test     # All tests. Does not open your saved keys and sends no request that costs money.
python3 tools/smoke.py            # Starts the built app, edits and exports. Its data stays in a temporary folder and is deleted.
./check-windows.sh --tests        # On a Mac: only checks that the Windows code compiles.
```

On Windows (PowerShell), type `$env:DUOCUT_KEYS = "memory"` first, then run `cargo test` and `python tools/smoke.py`. If you changed `tools`, please also run `cargo test -p duocut-notices` and `python3 tools/test_smoke.py`.

To start the app without touching your own edits and keys, give it separate folders (git ignores `out/`).

```sh
T="$PWD/out/try"; DUOCUT_KEYS=memory DUOCUT_PORT=47832 DUOCUT_DATA="$T/data" DUOCUT_ASSETS="$T/assets" DUOCUT_EXPORTS="$T/exports" "build/DuoCut.app/Contents/MacOS/duocut"
```

Some tests need something to be there first. The two in `engine` run only on macOS.

| Test | Needs | Without it |
|---|---|---|
| `cargo test -p duocut` | On macOS only: a Korean system voice (check with `say -v '?' \| grep ko_KR`) | The tests that make speech fail |
| `cargo test -p duocut-engine --test parity`: do Swift and Rust calculate the edit the same way | `DUOCUT_PROJECTS`=a folder with edit files (json), `DUOCUT_VIDEO`=a video with sound | Only checks with randomly made edits and sound |
| `cargo test -p duocut-engine`: does the Windows compositing code give the same picture and sound as the macOS engine (`tests/soft.rs`) | ffmpeg. The videos to compare are made on the spot | Prints `건너뜀` ("skipped") and moves on |

If you changed `app/src/motion.rs` or `app/motion`, please also run the test that really draws. It works once you have made a motion graphic in the app, so that Remotion is downloaded. It takes about 10 minutes; `ONLY=그림` ("pictures"), for example, runs only a part.

```sh
cargo test -p duocut 정말_그려_본다 -- --ignored --nocapture    # "really draws": draws the templates and samples, and checks that bad code cannot reach outside
```

To compare with another edit, or to look at the compared pictures yourself, set both `DUOCUT_SOFT_PROJECT` (the edit file) and `DUOCUT_SOFT_OUT` (the folder for the results). The video and the edit file can be made up. Write folders and files as full paths starting with `/`.

```sh
mkdir -p out
ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=30 -f lavfi -i sine=440 -t 30 -ac 2 -pix_fmt yuv420p \
  -color_primaries bt709 -color_trc bt709 -colorspace bt709 out/test.mp4
echo "{\"screenPath\":\"$PWD/out/test.mp4\",\"duration\":30,\"faceDuration\":0,\"settings\":{},\"proposals\":[]}" > out/edit.json

DUOCUT_PROJECTS="$PWD/out" DUOCUT_VIDEO="$PWD/out/test.mp4" cargo test -p duocut-engine --test parity
export DUOCUT_SOFT_PROJECT="$PWD/out/edit.json" DUOCUT_SOFT_OUT="$PWD/out"
cargo test --release -p duocut-engine --test soft -- --nocapture                        # Frames and sound
cargo test --release -p duocut-engine --test soft 내보내기 -- --ignored --nocapture     # "export": the exported video too
cargo test --release -p duocut-engine --test soft 속도를 -- --ignored --nocapture       # "speed": where the time goes
DUOCUT_SHOW="$PWD/out" cargo test -p duocut-engine 모양_보기 -- --ignored               # "see the look": caption styles in one picture (text.png)
```

`DUOCUT_SOFT_TIMES=1.5,8` sets the times (in seconds) to compare. Without it, the first 20 seconds are checked. `DUOCUT_SOFT_CURVE=1` also shows how the brightness differs.

There are developer switches for starting the app, too. On macOS, `DUOCUT_SOFT=1` turns on the Windows preview (needs ffmpeg). On Windows, `DUOCUT_CPU_DECODE=1` and `DUOCUT_CPU_ENCODE=1` decode and encode video without the graphics card. `DUOCUT_STAGE_LOG=1` logs how many frames per second the preview draws.

## Folders

| Folder | What it does |
|---|---|
| `core` | The edit calculations: cuts, transcript, captions, sound effects, undo. Does not depend on the operating system |
| `engine` | Reads, combines and exports video. The work to do is written in `Engine` in `src/lib.rs`; `mac/` (Swift) does it on macOS, `src/windows.rs` and `src/soft/` on Windows |
| `ai` | Choosing an AI, connecting to it, keeping keys |
| `messenger` | The Telegram and Discord bots, and exchanging messages and files with them |
| `app` | The window, the tools, and the MCP server that outside AIs connect to. The screen is in `ui/`: HTML, CSS and JavaScript with no bundling step |
| `tools` | Collecting the licence texts of the open-source code in the app (`notices`), and the test that starts the built app (`smoke.py`) |
| `packaging` | The macOS app's information file and icon, and how to sign it |

## Code style

- Choose the simplest way that works. Do not build things in advance because they might be useful later.
- The long, dense lines are on purpose. Please follow the style of the place you are changing, and do not run automatic formatting such as `cargo fmt`. It makes it impossible to see what you changed.
- Comments say **why** something is done rather than what it does. They may be in English or Korean. The existing ones are in Korean; new ones in English are welcome.
- Texts the user sees are written in plain, polite Korean. Error messages also say what to do about it.
- macOS and Windows have separate drawing code. If a change affects the picture or the sound, please change both sides. If you can only do one, say so.
- Do not put in numbers or tables measured from another program's output. Use published formulas and note the source.
- Add a new dependency (crate) only when it is really needed. If `tools/notices` meets a licence it does not know, building the app stops. Check that the licence may be used, then add it to `ALLOWED`.

## The words on screen

Texts are written in Korean in the code, and each language is one file, `app/ui/lang/<code>.js`. The left side is Korean, the right side is that language, and values to be filled in are written `{0}`, `{1}`. English (`en.js`) is the base and must be complete: a text missing from another pack is shown in English.

The packs are `en`, `ja`, `zh-Hans`, `zh-Hant`, `es`, `pt-BR`, `fr`, `de`, `it`, `ru`, `tr`, `id` and `vi`. They were made by AI, so **corrections from people who speak the language are very welcome**. If something reads oddly, change just that file and send it.

The app follows the computer's language, and uses English when there is no pack for it.

- In the screen code (`app/ui`), wrap texts like `tx('저장')` or ``tx`${n}개` ``. If one is missing from `en.js`, the test `화면의_글은_모두_영어로도_있다` ("every text on screen is in English too") tells you. The same test checks that every pack has the same `{0}` places and no text that `en.js` lacks.
- Texts made in Rust and Swift stay in Korean, and `told()` translates them when they are shown to the user (`app/src/lang.rs`, `app/ui/lang.js`). If you add a new one, please put it in `en.js` too. No test tells you when one of these is missing; the Korean simply shows up on the screen in the other languages.

To add a language:

1. Make `app/ui/lang/<code>.js` in the form `window.PACK = {…};`. The part in braces must be valid JSON.
2. Add one line to `LANGS` in `app/src/lang.rs`.
3. Add `packaging/<code>.lproj/InfoPlist.strings`, the words macOS shows when it asks for permission.

## Connecting a new AI

Much of this needs no code. For a chat model that works the same way as OpenAI, such as those in Ollama or LM Studio, just enter the address and model name under *A model on my computer* in the AI settings. Image and video models that run through ComfyUI or a command are connected under *Local models* in the settings.

To add a new company, put its name in `Provider` in `ai/src/config.rs`, and add it to `Job::providers()` for each job it can do. The settings screen is drawn from this list by itself. The compiler points out most of the remaining gaps, but not these, so take care of them yourself:

- `needs_key` (whether a key is needed) and `Choice::new` (the default model) in `config.rs`
- Chat AI: `models` and `ready` in `ai/src/lib.rs`. For the connection, add the address to `compat.rs` (for services that work the same way as OpenAI) or make a new file like `claude_api.rs`.
- Images, video, speech and sound: write the sending and receiving in `ai/src/gen.rs`, and add a branch for the company in `produce()` and `Request::cost()` in `app/src/make.rs`. Both end in `_`, so unless your branch comes above that, the work is treated as another company's. If `cost()` is `None`, it is made right away without asking about the cost.

Read keys only through `vault` and send them only to the fixed address. Please make sure no key or address ends up in an error message.

## Adding a tool

The buttons on the screen, the AI in the app and outside AIs connected over MCP all use the same tools in `app/src/tools.rs`.

1. In `list()`, write the name, the description and the values it takes. The description is what the AI reads to decide when to use it. All times are seconds on the timeline. Tools used only by the screen do not go here.
2. Make a branch with the same name in `run()`. Anything that changes the edit has to go through `c.edit` so that it can be undone.
3. Put tools that change nothing in `READS` as well. For the others, the changed state is attached after the answer.
4. If it costs money, sends content out or downloads something, ask first with `asks::permit`. If *Allow until I quit the app* is acceptable for it, write in `Keep` how far the permission goes. That text is shown as it is in the question.
5. If the AI needs to know more about when to use it, add a line to `app/prompt.txt`.
6. Run it for real in `app/src/tests.rs`.

## Adding an effect

1. Put the name in `Effect` in `core/src/model.rs`.
2. macOS: `Model.swift` (`Effect`) and `Compositor.swift` (colour effects) in `engine/mac/Sources/DuoEngine/`
3. Windows: `engine/src/soft/paint.rs`
4. AI and screen: the `effect` list in `app/src/tools.rs`, `EFFECT` in `app/ui/app.js`, and the description in `app/ui/left.js`
5. Compare the pictures of the two engines with the `soft` test above. Side-by-side pictures are left in `DUOCUT_SOFT_OUT`.

## What to check on Windows

The Windows code is written on a Mac and tested on GitHub's Windows machines. Those have no graphics card, so there is a lot that can only be seen on a PC someone uses. Please report what you tried with the *I tried it on Windows* issue form. News that something works is needed too. The code that handles video and speech is in `engine/src/windows.rs`.

| What to check | How to try it |
|---|---|
| Phone video shot upright | Does it stand upright in the preview and in the exported video? The direction of rotation was only checked against documents |
| iPhone video (HEVC), AV1 | With and without *HEVC Video Extensions* and *AV1 Video Extension* from the Microsoft Store. Without them, the app should say what to install |
| Windows N and KN editions | Does it start after installing the *Media Feature Pack*? It does not start before that |
| Long paths | Open and export a video whose full path is longer than 260 characters |
| Video whose pixels are not square | Are DV and some camcorder videos shown without being squashed? |
| A failed export | Fill up the disk and export: is a half-written file left behind? |
| With a graphics card | Preview and export on NVIDIA, AMD and Intel. GitHub's machines have no graphics card, so this was only tested on the CPU |
| Korean voice | Make speech before and after adding the Korean voice in the Windows settings |
| Work requested from a phone | When you ask for something long over Telegram or Discord and leave, does the computer stay awake until it is done (`app/src/awake.rs`)? |
| Claude Code or Codex installed with npm | Ask for something, then stop it. No `node` should be left in Task Manager (`ai/src/tree.rs`) |
| ElevenLabs transcription | One short video with your own key (this costs money). It was only tested against a fake server (`ai/src/gen.rs`) |
| HEIC and TIFF pictures | Do they go in, or does the app say why not (`engine/src/soft/image.rs`)? |
| Ctrl shortcuts | Do they also work with the Korean keyboard layout (`app/ui/keys.js`)? |

## Issues and private information

Anyone can see issues and pull requests, and even after you delete them they may remain on other people's computers.

- Do not post your own recordings, transcripts, captions or edit files (`.json`). If a video is needed, make a fake one [as shown above](#building-and-testing).
- Never post API keys, messenger tokens or the `mcp-key` file. If you did by mistake, deleting the post is not enough. Revoke the key at that service and make a new one.
- `duocut.log` and screenshots can show file names and user names. Please remove them before you post.
- Report security problems the way [SECURITY.md](SECURITY.md) describes, not in an issue.

## Licence

The code and text you send are shared under the same [MIT licence](LICENSE) as this repository. There is no separate agreement to sign (CLA). Please send only what you made yourself or have the right to share, and if something comes from elsewhere, note its source and licence.
