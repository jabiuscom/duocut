# What changed in each version

[한국어](CHANGELOG.ko.md) · [Downloads](https://github.com/jabiuscom/duocut/releases)

The Windows file is a trial version. Versions 0.8.0 to 0.10.0 were built for Windows without errors but have not been started on a Windows computer yet. From 0.2.1 to 0.7.0 the Windows file stayed at 0.2.0.

## 0.12.0 (2026-12-28)

- Record everything that is connected: several monitors and several cameras at once, each saved to its own file ("Select everything connected").
- Scenes: named looks such as "Screen 1 + camera", "Screen 2", "Camera large". Switch with keys 1–9 while recording or while editing; any source can fill the frame, and each range can have its own inset corner and size.
- Transitions between scenes: crossfade, dip to black, slide, or cut.
- One timeline row per source: for any range choose Full, Window or Hidden for each source. Up to four windows at once, each dragged and resized in the preview.
- After recording nothing is decided for you: the scene switches you made live wait as suggestions that one button applies.
- Zoom the preview (25–800 %) to look closely; the exported video is not changed.
- Fixed: the word "null" next to the layout buttons in a plain screen and face project.
- Output set: choose formats before recording (wide, tall, square; live switching or one fixed scene) and they are made one after another when you finish. The originals are kept.
- The automated tests use made-up sources only. Recording several monitors and the new scene switching have not been tried with real devices yet.

## 0.11.0 (2026-12-28)

- Record inside the app on macOS: one screen, any number of cameras, a microphone and the computer's sound, each saved to its own file. Setups can be saved by name. The automated tests use made-up sources only; with a real camera, microphone and screen it was tried by hand on one Mac.
- Several cameras per video: switch cameras range by range while editing, add or remove a camera, and correct its sync.

## 0.10.0 (2026-12-27)

- Speed up or slow down any part from 0.25× to 8×. Voices keep their pitch, and captions, your face, titles and effects follow along. You can mute just that part.

## 0.9.0 (2026-12-27)

- Choose 1080p or 4K for any shape: wide, square, tall or the shape of your recording.

## 0.8.0 (2026-12-25)

- 14 languages. The app follows your computer's language, or you can pick one.
- The README, the guides and the instructions for AI are in English first, with Korean next to them.
- The Windows file caught up with the Mac: voice and posting tabs, ranking shorts and the 14 languages.

## 0.7.0 (2026-12-25)

- The app can be used in English as well as Korean.

## 0.6.0 (2026-12-25)

- Ranking shorts: drop in up to 50 clips, drag them into order, and get a vertical countdown with a title, a ranking list and sound effects. You can change the order and lengths later.
- The loudest moment of each clip is picked, the volumes are evened out and the lengths are fitted into a minute. You can change all of it.
- Choose how a wide video sits in a tall frame: show all of it, enlarge it a little, or fill the frame.
- Fixed: waiting forever when the speech service in macOS stops answering, and text with several lines on the left or right always being centred.

## 0.5.0 (2026-12-24)

- Upload Reels to Instagram with your own Meta app. Tested against a mock server, not yet with a real account.
- TikTok: one button copies your text and opens the video folder and the upload page.
- Videos exported on a Mac can start playing before they are fully downloaded.

## 0.4.0 (2026-12-24)

- Make a narration: write it, let an AI write it, load a text or subtitle file, read the captions, or record with the script on screen (macOS).
- Preview the first line, and make only the changed lines again.
- Upload to YouTube with your own Google Cloud client: privacy, schedule, cover, and resuming after a dropped connection. Tested against a mock server, not yet with a real account.

## 0.3.0 (2026-12-24)

- Voice tab: noise reduction, clarity, loudness levelling, ten voice effects, voice-over recording, captions read aloud and sound extraction.
- Music gets quieter while you speak.
- Posting tab: checks against the limits of YouTube, Shorts, Reels and TikTok, title and description, chapters, SRT, cover and a vertical copy.

## 0.2.1 (2026-12-24)

- Fixed on macOS: long exports stopping halfway. They now continue from where they stopped.
- Videos that macOS cannot decode are reported instead of being exported as black.
- Slightly higher picture quality on macOS, so files are a little larger.

## 0.2.0 (2026-12-24)

- Every shortcut can be changed.
- New projects can start with your own caption style, face position, silence rules and intro.
- A standing note for the AI, a button that checks whether a key or sign-in works, and Gemini voices.
- Messenger commands `/list`, `/open`, `/undo` and `/redo`.
- Outside AI programs can be limited to looking only.
- Fixed: rotated videos, black flashes at joins, exports hanging on broken files, and a hang when making the small copy for the messenger.

## 0.1.1 (2026-12-24)

- Fixed on macOS: long videos with many cuts drifting by a frame.
- Fixed: words deleted in the transcript still showing in the captions.
- Set how long pictures and titles take to fade in and out. Music and sound effects made by the app are in stereo.

## 0.1.0 (2026-12-24)

- First public version: screen and face editing, automatic silence cuts, editing by text, captions, layers, and editing by asking an AI in the app, from Telegram or Discord, or from other AI programs.
