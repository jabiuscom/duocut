# How to use DuoCut

[한국어](ko/guide.md)

This page takes you, in order, from two recordings (screen and face) to one video. If you only have a screen recording, follow the same steps. How to open the app for the first time is in the [README](../README.md#opening-it-the-first-time).

The order is **prepare → cut → decorate → export**. In a hurry? [1](#1-open-your-recordings), [2](#2-clean-up-in-one-go) and [9](#9-export) are enough to get a video.

The app follows your computer's language. To choose one yourself, go to `Settings > General > Language`. There are packs for English, Korean, Japanese, Chinese (Simplified and Traditional), Spanish, Portuguese (Brazil), French, German, Italian, Russian, Turkish, Indonesian and Vietnamese; any other language is shown in English. The menus, the hints and the AI's answers all use that language. The translations were made by AI, so please [tell us](https://github.com/jabiuscom/duocut/issues) if something reads oddly.

## Record in DuoCut

On macOS you can record without another program: every connected monitor and camera at once, each to its own file. This is new: the automated tests only use made-up sources, not real cameras, microphones or screens. Recording several real monitors and several real cameras together, the live preview with many sources and the videos made afterwards have not been tried on real devices yet, so please [report problems](https://github.com/jabiuscom/duocut/issues). On Windows it is not there yet; record with OBS as described in [Record your screen and face separately](recording.md).

1. On the start screen press `Record` (`⇧⌘R`).
2. On the left choose what to record: the screens you tick (up to four; screen 1 is the main video), the cameras you tick (their order is the camera number; you can name each one), one microphone, and whether to record the computer's sound too. `Select everything connected` ticks all monitors and cameras and the first microphone; `All` and `None` do the same for one group. Besides the main video you can record nine more sources. Under the buttons you see about how many MB one minute will take and how much space is free. `Save this setup…` keeps the choice, with its scenes and videos, under a name for next time. If a saved screen, camera or microphone is unplugged, the rest still opens and the missing one is pointed out in its tile.
3. The first time, macOS asks for permission for the **camera**, the **microphone** and **screen recording** (which also covers the computer's sound). If you said no, the tile shows why, with a button that opens the right page of System Settings. After allowing screen recording, macOS wants the app to be opened again.
4. **Scenes.** With two or more sources, DuoCut makes scenes for you: first the first screen with the first camera small (this one is on key `1` and is where recording starts unless you pick another), then each screen alone, the other screen and camera pairs, and each camera large. Under `Scenes` on the left you can add, rename, reorder and remove them, and choose for each source whether it is `Full`, a `Window` or `Hidden` (up to four windows at once), the place and size of each window, and how the picture changes into the scene (the preview here switches at once; the transition shows in the editor and in exported videos). The large picture in the middle shows the current scene; the small tiles around it are the sources. Click a scene or press `1`–`9` to switch. This picture is only a preview: nothing is composed into the files, and background removal is not shown in it.
5. Check the previews and the microphone meter, then press `Start recording` (or the space bar, or `⌘R`). Press again to finish. While recording, switch scenes with `1`–`9`; the setup cannot be changed. A tile shows a warning badge if that source drops frames. DuoCut's own window is not in the screen recording.
6. Every source is saved to its own file in the recordings folder: `2026-01-02 10-00-00 screen.mov`, further screens `… screen2.mov`, `… screen3.mov`, camera 1 `… face.mov`, then `… cam2.mov`, `… cam3.mov` (in Korean: `화면`, `화면2`, `얼굴`, `카메라2`). The first screen file has the microphone on audio track 1 and the computer's sound on track 2; every other file has the microphone. Without a screen, camera 1 becomes the main file.
7. When you finish, the recording opens in the editor: the first screen is the main video, camera 1 is the face, and the other screens and cameras are attached as sources. Their sync comes from the clock of the recording itself, so there is nothing to line up. Your scenes become the project's scenes. The edit starts with one layout, the scene you started with, over the whole recording. The switches you made wait as suggestions under `Improve`, each with the name of its scene: accept them one by one, or press `Apply … scene switches from the recording` to put them all in at once (`⌘Z` takes it back). After that they are ordinary ranges you can change or delete ([5](#5-place-the-face)). The original files are never changed.
8. **Videos to make afterwards.** Under this heading you can list videos DuoCut should export when recording ends: a name, a shape (wide, tall, square, original), a resolution, and either `As switched live` or one scene for the whole recording (for example "face only, large"). `As switched live` includes your switches even though they are only suggestions in the editor. The videos are made one after another in the background, as `<time of recording> <name>.mp4` in the exports folder, and each result is announced. You can keep editing meanwhile; your own export has to wait until they are done. They show the recording as it was when you stopped, without the edits you make afterwards. If the list is empty, nothing is exported.

Recording needs 2 GB of free space to start, and stops by itself and saves what it has when the disk is nearly full (then no videos are made afterwards). The files are written in 10-second pieces, so that a crash should leave them playable up to the last piece (this was not tried by actually cutting the power). On the start screen the files of one recording show as a single card.

## 1. Open your recordings

- Recordings in your Movies folder (Videos on Windows) show up by themselves under `Recordings` on the start screen. If one of two matching names has `face` in it, the two are paired and the card says `Screen + face`. Click a card to start editing.
- If yours is not there, press `Screen and face recordings` and pick the screen file first, then the face file. If you have no face file, cancel the second window.
- How to record is in [Record your screen and face separately](recording.md).

![The start screen. 1 is a recording found automatically, 2 is Screen and face recordings](images/guide-open.jpg)

You only need to know four places in the editor. The tools are at the top left, the preview is in the middle, the settings of whatever you selected are on the right, and the timeline is at the bottom.

## 2. Clean up in one go

1. Press `Improve` at the top left, then `Clean up in one go` at the very top (`Auto improve` at the top right does the same). It lines up the different starts of the two recordings and cuts the places where nobody speaks.
2. The darkened parts of the timeline are the cuts. Playback skips them.
3. Press `×` in the list on any cut you do not like. Only that part comes back. The rest is already applied, so you can leave it as it is.

![1 is Clean up in one go, 2 is a darkened cut in the timeline, 3 is the button that brings it back](images/guide-auto.jpg)

To hurry through a dull part instead of cutting it, drag on the ruler to mark it, press `Speed` above the timeline and pick from 0.5× to 8×. For a whole clip, select the clip first. Voices keep their pitch, and captions and your face follow along. Select the bar on the speed row to fine-tune it (0.25× to 8×), mute that part, drag its ends or delete it. Sounds and music you added play at their normal speed.

Pressed the wrong thing? `⌘Z`. You can undo up to 100 steps, and the original recordings are never changed. Saving is automatic.

## 3. Cut by text

1. Press `Script` at the top left, then `Make transcript`. The Mac asks once whether the app may use speech recognition. If you said no, you can turn it on in `System Settings > Privacy & Security > Speech Recognition`.
2. Drag over the words you want to remove and press `Delete`. The video where those words were spoken is cut too.
3. To put them back, select the words and press `Bring back`.

![1 is deleted words, 2 is Delete](images/guide-script.jpg)

## 4. Ask the AI

1. At the top right, open `Settings > Choose an AI > Editing by words` and choose the AI you already use. If this is your first time, see [Connect your own AI and keys](connect.md).
2. Press `AI` at the top left and write what you want done.

   > Take out the parts where I stumble
   >
   > Put a title at the very start, and show the scenes with photos large
   >
   > Make the captions yellow and a little bigger

3. If you do not like the result, press `Undo what the AI did`. It undoes everything from your last request, and only that.

![1 is the box for your request, 2 is Undo what the AI did](images/guide-ai.jpg)

The video file is not sent to the AI. Your request and the editing information are sent, and a picture of a scene goes only when the AI needs to see that scene.

## 5. Place the face

- Under `Face` on the right, turn on `Remove background` (Mac only).
- In the preview, drag the face to move it and drag a corner to resize it.
- `Screen only`, `Screen + face` and `Face large` under the preview change the layout from the playhead onwards. To change just one part, press `I` at its start and `O` at its end, then choose the layout.
- **Several sources.** A video can carry more than a face: other cameras and other monitors recorded with it (add them under `Sources shot together` in the video's settings, or record them in DuoCut). They show as small pictures under the preview. Click one to fill the frame with it from the playhead on; hold `⌥` (`Alt`) while clicking to put it on top as a window.
- **A row for each source.** When a video has two or more sources besides its own picture, the timeline shows one row per source instead of the single `Face` row. A bar marked `Full` means the source fills the frame there, `Window` means it is a small picture on top, and an empty part means it is hidden. Click a row (or right-click it) and choose `Full`, `Window` or `Hidden`. The choice applies to the part you marked with `I` and `O`, otherwise to the stretch around that point that looks the same. Drag the end of a bar to change where it starts or stops. The same three choices are listed for every source on the right. One source always fills the frame: hide it and the video's own picture takes over.
- **Several windows.** Up to four sources can sit on top at once. Each new one takes the next free corner. Drag any of them in the preview, or drag a corner to resize it.
- **Scenes.** A scene is a layout with a name: which source is large, which is small, where and how big. The scene bar under the preview lists them. Click one to apply it from the playhead on, or to the marked part if you set `I` and `O`. The keys `1`–`9` always apply from the playhead on and also work while the video plays, so you can switch as you watch. `+` saves what you see as a scene, and `⋯` renames, reorders or removes one. A recording with two or more sources gets default scenes.
- **One range at a time.** Select a layout range in the timeline: on the right you choose what each source does, the place and size of each window (or drag it in the preview), and how the picture changes into the range (`Smooth`, `Dissolve`, `Through black`, `Slide`, `Cut`) and how long it takes. If you choose nothing, a change of source dissolves and a change of place or size is animated. Both pictures keep playing during the change. It takes at most half of the shorter of the two ranges, and there is none right after a place you cut.
- **Look closer.** `−`, `%`, `+` and `Fit` under the preview zoom the preview from 25% to 800%. You can also hold `⌘` and scroll, or pinch, to zoom around the pointer. Hold the space bar and drag (or drag with the middle button) to move around, and double-click the `%` to fit. This changes only what you see, never the exported video.

![1 is Remove background, 2 is the face you can drag, 3 is the layout that changes from here on](images/guide-face.jpg)

## 6. Captions and titles

- In `Captions` at the top left, press `Make captions from transcript`. Words you deleted from the transcript are not in the captions either.
- There are nine styles. Click one and it changes at once. If people will watch on a phone, make the size bigger.
- Add a title in `Text`. It goes in at the playhead and lasts 3 seconds. Wrap a word in `*stars*` to change the colour of just that word.

![1 is the nine caption styles, 2 is the size](images/guide-caption.jpg)

## 7. Make music and graphics

Make them in `Create` at the top left.

| What | Cost |
|---|---|
| Background music, sound effects | Made by the app itself. Free, and you may use them in any video you make |
| Motion (moving graphics) | Made on this computer. The first time, it needs [Node.js](https://nodejs.org) and a download of about 1 GB. Companies of four or more people need a [Remotion licence](https://www.remotion.dev/docs/license) |
| Images, video, speech | Whatever the AI provider you connected charges. Nothing if you connect a model on your own computer |

![For music, press 1 Music, 2 the mood, 3 Create, in that order](images/guide-music.jpg)

## 8. Polish the voice

Everything you can do with a voice is in `Voice` at the top left. If you select a clip or a sound, it applies to that one only; with nothing selected, it applies to every clip.

- **Improve in one go**: reduces noise, makes speech clearer and evens out the loudness. The original file stays as it was, so turning this off brings it back. Noise reduction learns the noise from the quiet parts, so it works better if you pause for about a second before and after speaking.
- **Voice effects**: ten of them, such as low, robot, phone and echo. Please do not use them to deceive people by posing as someone else.
- **Make narration**
  - `Script`: one line is one phrase. A blank line adds a slightly longer pause. Put `[0:12]` in front and the line is read at 12 seconds in the finished video. `Ask the AI to write it` looks at the scenes and writes a script for you, and `From file…` loads a text or subtitle file (TXT, MD, SRT, VTT).
  - `Read captions`: reads each caption in its own place.
  - `Record myself` (Mac): speak while you watch the video, and it goes in at that spot. The script you wrote is shown alongside. Wear earphones so the sound of the video does not get mixed in.
  - Choose who reads it and the voice, check it with `Listen to the first line`, then press `Add narration`. Press it again and it replaces what it added before, making only the lines you changed.
  - The voices in macOS are for personal use only. For a video you will publish, record yourself or choose another source.
- **Lower under speech**: if you added background music, this lowers it while you speak.

## 9. Export

1. Press `Export` at the top right.
2. When it is done, there is an mp4 in the `DuoCut` folder inside your Movies folder (Videos on Windows). Press `Show in Finder` in the notice (`Show in folder` on Windows) to go straight to it.

![1 is Export, 2 is Show in Finder, which appears when it is done](images/guide-export.jpg)

To make a vertical video such as a Short, select nothing, choose `Tall` as the `Shape` under `Project` on the right, and export. To turn just one part of a long video into a Short, mark the range and press `Post > Make a tall copy`.

To export in 4K, choose `4K` as the `Resolution` in the same place. Text gets sharper, but footage recorded smaller does not gain detail, and exporting takes longer. Motion graphics are still drawn at 1080p and enlarged. For a smaller file, choose `1080p`.

### Ranking shorts

These are vertical videos that rank several clips, like "TOP 5 fastest animals". Make one with `Ranking Short` on the start screen, or `New ranking…` in the `Media` tab.

1. Pick several videos at once with `Choose videos…`. You can also use `Add a folder…` or drag them onto the window. Up to 50 fit, and files that cannot be used are left out with the reason.
2. Drag the handle on the left to set the ranks, and write the names. The file name is the first name.
3. Leave `Start` empty and the app uses the loudest part of that video. If you do not like it, write the second to start from.
4. Press `Create`, and a new project opens with the title, the ranking list, the rank text and the sound effects in place. Videos with different loudness are evened out too.

The ranking list fills in one name at a time as each clip appears, and shows up to 10 only. The text and videos placed for you are ordinary layers, so you can edit each one. To change the ranks or lengths, use `Edit this ranking…` in the `Media` tab and make it again. Text and sounds you added yourself stay.

By default, wide videos are fitted in so that all of the picture shows. Choose `Fill the screen` and the sides are cut off. In other projects you can choose this in `Other shapes` under `Project` on the right.

Use other people's videos only if you have permission or are otherwise allowed to.

## 10. Get ready to post

In `Post` at the top left, choose YouTube, Shorts, Reels or TikTok.

1. Fix the red lines in `Check before posting`. It checks against the rules in that site's official guide. The rules can change (checked on 25 December 2026).
2. Write the title, description and hashtags. They are saved with your edit. Press `Ask the AI to write it` and the AI you connected reads the transcript and writes a draft.
3. For YouTube, press `Add chapters to description`. You need at least three titles.
4. Press the button that opens the upload page (`Open the YouTube upload page`), drag the finished video onto the page that opens and paste in the text.

For YouTube and Shorts, [connect your account](connect.md#youtube-account) and you can upload directly with `Upload to YouTube…` in this tab. Upload as private first, check it, then make it public.

For Reels, [connect your Instagram account](connect.md#instagram-account) and you can post directly with `Post to Instagram…`. It is public as soon as it is posted. For TikTok, press `Copy the text and open the upload page`, then drag the video from the folder that opens with it and paste in the description.

## Shortcuts you will use a lot

| Key | What it does |
|---|---|
| Space | Play, pause |
| `I`, `O` | Start and end of a range |
| `⌘B` | Split at the playhead |
| `⌘Z` | Undo |
| `⌘E` | Export |
| `⇧⌘=`, `⇧⌘-` | Zoom the preview in, out |
| `⌘0` | Fit the preview |

On Windows, press `Ctrl` instead of `⌘`. The rest are all listed in `Settings > Shortcuts`, where you can click one to change it to the key you want.

## If you get stuck

- **A recording is not on the start screen**: check `Settings > General > Where recordings are found`. The app looks only in that folder and the folders directly inside it.
- **The sync is off**: the same voice has to be in both files for the app to line them up. You can also do it by hand: select nothing and use `Sync` on the right.
- **The transcript is not made**: Windows has no built-in transcription, so you need an ElevenLabs key.
- **Anything else**: the reason may be in `Settings > General > Open log`. Please tell us in an [issue](https://github.com/jabiuscom/duocut/issues).
