# How it is built

[한국어](ko/development.md)

This is for people who want to change the code. How to build and test, the folders, and the steps for adding an AI, a tool or an effect are in [CONTRIBUTING.md](../CONTRIBUTING.md).

## The big picture

The screen is the HTML, CSS and JavaScript in `app/ui`, shown in a window by [Tauri](https://tauri.app). Everything else is Rust. The state of the edit lives in one place only, `Core` in `app/src/state.rs`, and the buttons on the screen, the AI in the app, the messengers and outside AIs all change it with the same tools in `app/src/tools.rs`. So what a person did and what an AI did are saved the same way and undone the same way.

The edit calculations (`core`) and the screen are shared by both operating systems. Only reading, combining and writing video (`engine`) is split, and `Engine` (long-running work) and `Stage` (the preview) in `engine/src/lib.rs` are the contract for it.

## An edit is a list of proposals

A project (`Project` in `core/src/model.rs`) is the location of the original videos and a list of proposals (`Proposal`). Sync, cuts, layouts, captions, titles, effects, pictures and sounds are one proposal each.

- The state is `pending`, `accepted` or `rejected`, and **only rejected ones are left out of the result.** What auto-improve finds goes in even if you leave it alone.
- All times are **seconds on the timeline**, that is, the time before anything is cut out. Cutting one thing does not mean correcting the times of the rest. `engine` works out the times in the result at the very end.
- Undo keeps whole copies of the project in a stack (`core/src/history.rs`, 100 steps).
- The original videos are only ever read.

Code that changes the edit must go through `Core::edit`. Saving, undo and refreshing the screen are inside it.

## Two ways of handling video

| | macOS | Windows |
|---|---|---|
| Code | `engine/mac` (Swift). `engine/src/mac.rs` calls it, passing JSON back and forth | `engine/src/windows.rs`, `engine/src/soft/` |
| Reading and writing | AVFoundation | Media Foundation. Decodes and encodes on the graphics card, and if that fails, starts again on the CPU |
| Combining | Core Image (graphics card) | `soft` (CPU) |
| Preview | The operating system draws straight into the window | The screen receives frames (JPEG) and sound (PCM) from the engine and shows them with a canvas and Web Audio (`app/ui/stage.js`) |
| Face background | Vision | None. We have not settled on a model and licence we can use yet |
| Transcription | Speech (only on this computer) | None. Only the speech is extracted and given to ElevenLabs |
| Font | The system font | Malgun Gothic, so the letters look slightly different |

`soft` does not depend on the operating system, so it runs on macOS too. Colours are kept as in the original, and transparency, blur and colour effects are calculated on the amount of light (linear), matched to give the same result as macOS. `engine/tests/soft.rs` makes the same edit with both engines and compares frames, sound and length. Choosing which frame to show (`soft/pick.rs`) is tested with fake videos for screen recordings with uneven intervals, the end of a file, and videos that start late.

The Windows code is tested on GitHub's Windows machines when that check is started by hand, and the built app is started, used to edit and used to export there (`.github/workflows/ci.yml`). The video features of Windows differ a little from version to version, so the video engine is also tested on Server 2022, which is close to Windows 10. Those machines have no graphics card. On a Mac, `./check-windows.sh` can only tell you whether the code compiles. What needs to be looked at on a PC someone uses is collected in [What to check on Windows](../CONTRIBUTING.md#what-to-check-on-windows).

## Who asked for it

Every call to a tool carries who asked for it (`Who` in `app/src/asks.rs`).

| | Who | What is different |
|---|---|---|
| `User` | The person who pressed something on the screen | Tools do it without asking. Only transcription that sends speech out is asked about every time. For making things that cost money or need a download, the screen (`app/ui/ai.js`) asks before it calls the tool |
| `Ai` | The AI in the app. Requests from a messenger count as this too | Asks first before it spends money, sends something out, downloads, uses a file outside the recordings folder and the library, or runs code it wrote itself. Requests from a messenger can also be answered with the buttons in the messenger |
| `Outside` | An outside program connected over MCP | Asks about the same things, but only on the app's screen. An *Allow until I quit the app* given to the AI in the app does not carry over |

Claude Code and Codex are separate programs that the app starts, so they use the tools through the MCP server (`app/src/mcp.rs`, `127.0.0.1:47831`). There are two keys. The inner key is made anew for each request and given only to the AI the app started; the outer key (`mcp-key`) works only while *Settings > General > Take orders from an outside AI (MCP)* is on. An AI called through an API uses the tools directly inside the app.

When a request finishes, the whole edit from before it is kept, so it can be undone in one go (`app/src/talk.rs`).

## Where things are saved

Edits and settings are in `~/Library/Application Support/DuoCutRust` on macOS and `%APPDATA%\DuoCutRust` on Windows.

| Name | Contents |
|---|---|
| `projects/` | One json per edit, named after the recording. If overwriting a file would lose something, the file is first kept next to it as `.1.bak` and so on (the same goes for damaged settings files) |
| `settings.json` | Folders, the outside AI switch, the language to transcribe |
| `ai.json`, `engines.json`, `links.json` | The AI you chose, the local models you connected, the outside tools you connected |
| `remote.json` | Whether a messenger is on, and who is paired |
| `mcp-key` | The key for outside AIs. Exists only once you turn that on |
| `ai/` | The empty folder command-line AIs run in |
| `blank/` | Single-colour videos used for blank projects |
| `kept/` | Where something that was made is kept so it is not lost, if the library became unwritable while it was being made. Exists only then |
| `hidden.json` | Edits from the old macOS app (DuoCut 1) that you hid from the list on the start screen |
| `lock` | The file that keeps two copies from running at once |
| `duocut.log` | The log |

The motion graphics tool (Remotion) is also downloaded into `remotion/` in the data folder (about 1 GB). If an older DuoCut has already fully downloaded the same version into `DuoCut/remotion` next to it, that one is used. The folders in `remotion/jobs/` used while drawing are deleted when it is done.

API keys and messenger tokens are not written here. They are kept in the macOS Keychain and the Windows Credential Manager (`ai/src/vault.rs`).

## Environment variables

| Name | Meaning |
|---|---|
| `DUOCUT_DATA` | The folder for edits and settings |
| `DUOCUT_RECORDINGS` | The folder to look for recordings in (default: the videos folder and the folders directly below it) |
| `DUOCUT_ASSETS` | The library (default: `DuoCut/Assets` in the videos folder) |
| `DUOCUT_EXPORTS` | The folder for exported videos (default: `DuoCut` in the videos folder) |
| `DUOCUT_OLD` | The edits folder of the macOS-only app that existed before this was made public. Its edits are shown on the start screen too, and are only read |
| `DUOCUT_PORT` | The port of the MCP server. `0` picks a free one |
| `DUOCUT_MCP=1` | Opens the door to outside AIs only for this run. The setting does not change |
| `DUOCUT_KEYS=memory` | Keeps keys and tokens in memory only and does not save them. Saved ones are not opened either |
| `DUOCUT_SOFT=1` | Turns on the Windows preview on macOS (needs ffmpeg) |
| `DUOCUT_STAGE_LOG=1` | Logs how many frames per second that preview draws |
| `DUOCUT_CPU_DECODE=1`, `DUOCUT_CPU_ENCODE=1` | Does not decode or encode on the graphics card on Windows |

The three folders can also be changed in *Settings > General*; an environment variable, if there is one, comes first. To set one when opening the app on macOS:

```sh
open --env DUOCUT_RECORDINGS="$HOME/Movies/Lectures" "build/DuoCut.app"
```
