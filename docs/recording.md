# Record your screen and face separately

[한국어](ko/recording.md)

DuoCut takes a screen recording and a face recording as two files and combines them into one video. This page shows how to make both files at once with the free program [OBS Studio](https://obsproject.com). The menu names are those of OBS 33.

**On macOS you can now record inside DuoCut** — screen, several cameras, microphone and the computer's sound — and skip this page: see [Record in DuoCut](guide.md#record-in-duocut). It is new, so please report problems. OBS is only needed on Windows, or for setups DuoCut's recording does not cover (several screens at once, scenes, streaming).

It does not have to be OBS. You can record the screen with another program and your face with a phone, then pick the two files yourself.

## Four things worth doing

1. **Get the same voice into both files.** DuoCut lines them up by comparing the voice. If the two files start within 3 seconds of each other, it does this automatically; beyond that you can adjust by hand, up to 10 seconds. Only the sound of the screen file is heard in the finished video.
2. **Make audio track 1 the microphone and track 2 the computer's sound.** Then you can set the two volumes separately. If you recorded them the other way round, turn on `Swap mic and computer sound` in the audio tab. You can still edit with only one track.
3. **Put the recording time and a `face` mark in the file names.** Then they show up as one pair on the start screen.
4. **Record to mov or mp4.** mkv files cannot be opened on a Mac.

## File names

```
2026-01-02 10-00-00 screen.mov
2026-01-02 10-00-00 face.mov
```

- Files whose times are within 3 seconds of each other are treated as a pair. If there is no time, files in the same folder that differ only in the mark (`intro screen.mp4` and `intro face.mp4`) are a pair.
- The words that mark a face are `face`, `facecam`, `cam`, `webcam`, `camera` and `selfie`. The screen file needs no mark: a file without a face mark counts as the screen. The Korean marks `화면` (screen) and `얼굴` (face) work too.
- A file whose name ends in `cam2`, `cam3`… (Korean `카메라2`, `카메라3`…) is one more camera of the recording made at the same time in the same folder. DuoCut's own recording names its files this way; such files are attached as extra cameras when the recording is first opened and do not show as recordings of their own.
- A file whose name ends in `screen2`, `screen3`… (Korean `화면2`, `화면3`…) and has the time of recording in its name is one more monitor of the recording made at the same time in the same folder. It is attached as a screen source in front of the extra cameras, and does not show as a recording of its own. A `screen2` file without a time in its name is treated as a recording of its own.
- Whatever the names are, you can pick the two files yourself with `Screen and face recordings` on the start screen.

DuoCut looks for recordings in your Movies folder (Videos on Windows) and the folders directly inside it. If you record somewhere else, change it in `Settings > General > Where recordings are found`.

## Setting up OBS

### 1. The screen file

1. In `Settings > Output`, change Output Mode to `Advanced` and open the `Recording` tab.
2. For Recording Format, `Hybrid MOV` or `Hybrid MP4` is a good choice. If the recording stops suddenly, what you recorded up to then is kept ([OBS guide](https://obsproject.com/kb/hybrid-mp4)).
3. For Audio Track, tick `1` and `2`.
4. In `Settings > Advanced`, set Filename Formatting under Recording to `%CCYY-%MM-%DD %hh-%mm-%ss screen`.

### 2. Splitting the sound

Open `Edit > Advanced Audio Properties` and tick only track `1` for the microphone and only track `2` for the computer's sound ([OBS guide](https://obsproject.com/kb/multiple-audio-track-recording-guide)).

To capture the computer's sound on a Mac, add `macOS Audio Capture` to your sources. It works from macOS 13 and OBS 30 ([OBS guide](https://obsproject.com/kb/macos-desktop-audio-capture-guide)).

### 3. The face file

On its own, OBS makes only one file. To save the face separately you need the [Source Record](https://github.com/exeldro/obs-source-record) plugin. It is a public plugin made by someone unrelated to DuoCut, and it works on Mac, Windows and Linux ([about it](https://obsproject.com/forum/resources/source-record.1285/)).

1. Install the plugin and restart OBS.
2. Right-click the camera source, open `Filters` and add `Source Record`.
3. Set it up like this.

| Setting | Value |
|---|---|
| Record Mode | `Recording` (starts together with the recording) |
| Path | The same folder as the screen file |
| Filename Formatting | `%CCYY-%MM-%DD %hh-%mm-%ss face` |
| Rec Format | The same as the screen file |
| Different Audio | Turn it on and choose track 1, the one with the microphone |

4. Do not hide the camera source. Put it **below** the screen source in the source list. The screen covers the camera, so the screen file shows only the screen and the face file shows only your face.

### 4. Try it

Record yourself talking for about 5 seconds. If DuoCut's start screen shows one picture labelled `Screen + face`, you are done. Open it and press `Auto improve` to see whether the sync is right.

## If you already recorded to mkv

On Windows, just open it. On a Mac, convert it to mp4 with `File > Remux Recordings` in OBS. Nothing is compressed again, so it is quick and the quality stays the same.

## If you moved the recordings

An edit only points to the recording files, so if you move or rename them, DuoCut cannot find them. If the start screen says `Original not found`, click it and show the app the folder the files are in. If you renamed a file, pick that file yourself. Your edit carries on as it was.
