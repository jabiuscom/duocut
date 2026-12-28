//! 편집 도구 모음. 화면의 단추, MCP로 붙은 바깥 AI, 앱 안의 AI가 모두 같은 도구를 쓴다.
use crate::{asks::{self, Keep, Who}, clips, connect, make, projects, social, state::*, talk, tell, voices};
use base64::Engine as _;
use duocut_ai::{ToolDef, ToolOut, Tools};
use duocut_core::{analysis, voice, model::{ACCENTS, CUTS, INSET, LOOKS, SCENES, SPEED, TURN, TURNS, WINDOWS}, captions::Heard, transcript::Picked, Effect, Inset, Kind, Layout, Place, Project, Proposal, Scene, Settings, Shape, Show, Status, Window};
use duocut_engine::Engine;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use std::{future::Future, path::Path, pin::Pin, sync::Arc, time::Instant};

/// 앱이 시작한 Claude Code가 바깥 도구를 쓰기 전에 부르는 문
pub const GATE: &str = "approve_tool";
/// 바꾼 뒤의 상태를 덧붙이지 않는 도구들.
pub const READS: [&str; 12] = ["list_scenes", "get_state", "check_post", "get_chapters", "list_recordings", "list_projects", "list_assets", "get_transcript", "snapshot", "wait_job", GATE, "play"];

pub fn list() -> Vec<ToolDef> {
    let t = |name: &str, description: &str, props: Value, required: &[&str]| ToolDef { name: name.into(), description: description.into(), schema: json!({ "type": "object", "properties": props, "required": required }) };
    let (num, s) = (json!({ "type": "number" }), json!({ "type": "string" }));
    let layout = json!({ "type": "string", "enum": ["screenOnly", "pip", "faceFull"], "description": "screenOnly=screen only, pip=screen + small face, faceFull=large face" });
    let turn = json!({ "type": "string", "enum": TURNS, "description": "How the picture changes into this range or scene, used when fade (or the project's layoutTransition) is above 0. cross=crossfade, dip=through black, slide=pushed in from the right, cut=no effect. Omitted: a change of source crossfades, and a change of only position or size is animated" });
    let place = json!({ "type": "string", "enum": ["top", "center", "bottom", "topLeft", "topRight", "bottomLeft", "bottomRight"] });
    let effect = json!({ "type": "string", "enum": ["zoom", "mono", "vivid", "warm", "blur"], "description": "zoom=enlarge the screen, mono=black and white, vivid=vivid, warm=warmer, blur=blurred" });
    let shape = json!({ "type": "string", "enum": ["wide", "square", "tall"], "description": "wide=16:9, square=1:1, tall=9:16" });
    let style = json!({ "type": "string", "enum": LOOKS, "description": "Text look. box=box (dark plate), plain=shadow, outline=outline, color=colored text, bar=bright box, neon=neon, karaoke=fills in along with the speech, word=the word being spoken, pop=one word at a time" });
    let (int, bool) = (json!({ "type": "integer" }), json!({ "type": "boolean" }));
    let cam = json!({ "type": "integer", "minimum": 0 });
    let windows = json!({ "type": "array", "maxItems": WINDOWS, "description": "More small pictures besides cam, drawn in order (later on top); the list replaces the one before. src is the source number (null or omitted=the video itself). Without place or x,y each takes the next free corner (bottom right, bottom left, top right, top left), and without scale the size of the first small picture", "items": { "type": "object", "properties": { "src": { "type": ["integer", "null"], "minimum": 0 }, "place": place, "scale": num, "x": num, "y": num } } });
    let put = json!({ "type": "string", "enum": ["layer", "clip", "none"], "description": "layer=place over the timeline (default), clip=join on as main video (a picture becomes a scene of seconds seconds), none=library only. Clips are joined at the very end in the order they finish, so when making several scenes, see with wait_job that the previous one is finished before starting the next" });
    let color = json!({ "type": "string", "description": "#RRGGBB" });
    let reader = json!({ "type": "string", "enum": ["system", "gemini", "elevenlabs"] });
    let site = json!({ "type": "string", "enum": social::PLACES.iter().map(|p| p.id).collect::<Vec<_>>() });
    let ranges = json!({ "type": "array", "description": "[[first number, last number], …] The last number is included. For one word, [5,5]", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 } });
    vec![
        t("get_state", "Shows the state of the edit that is open now (length, settings, videos, proposals and layers, playback position, export progress). project.proposals is in time order; one without status is applied, and one without origin was put in by hand. segments are the parts that stay in the result: [start, end, start in the finished video], with the speed added as a fourth value where it is not 1, and the camera shown as a fifth value (after the speed) where it is not 0, and the source that fills the frame as a sixth value where a layout chose one (main). Where a range shows more small pictures, the seventh value is their list (windows; the sixth is then null if the video itself fills the frame). Layout proposals with origin live are the scenes switched during recording: one that is pending is a suggestion and does not show until it is accepted with review_proposals. Each clip lists its extra sources in cameras (number, name, label, path, offset, screen=true for a recording of another monitor); project.scenes are the saved scenes. For a long edit only the first part comes out, and more says how many are left. Give start, end (seconds) to see only what is between them, and kind to see only that kind.",
            json!({ "start": num, "end": num, "kind": { "type": "string", "enum": ["sync", "cut", "layout", "caption", "text", "effect", "image", "sound", "speed"] } }), &[]),
        t("list_recordings", "Lists the screen and face video pairs in the recordings folder, newest first. With find, only those whose name contains that text.", json!({ "find": s }), &[]),
        t("open_recording", "Opens a recording. The edit that was open is already saved. If there is an earlier edit of this recording, it is opened to continue. face is the face video shot together with it (if omitted, its pair is looked for in the recordings folder; if an empty string, none is newly attached; giving a different face to an earlier edit replaces the attached one).", json!({ "screen": s, "face": s }), &["screen"]),
        t("auto_improve", "Polishes automatically: sync=sync the two videos, silence=cut the places without speech, layout=propose screen layouts. If omitted, all of them.", json!({ "features": { "type": "array", "items": { "type": "string", "enum": ["sync", "silence", "layout"] } } }), &[]),
        t("make_transcript", "Turns the speech into text and makes a transcript.", json!({ "language": { "type": "string", "description": "e.g. ko-KR, en-US" } }), &[]),
        t("auto_captions", "Makes captions. If there is a transcript, they are made from its text (corrected words included) without listening again; if not, the speech is listened to and a transcript is made as well. Captions made automatically before are replaced.", json!({ "language": s }), &[]),
        t("get_transcript", "Shows the transcript. Each line is [start in seconds] followed by number:word in order; a deleted word is ~number:word~, and a place without speech is \"(쉼 n초)\" (pause of n seconds). A video added after the transcript was made appears as \"(받아쓰지 않은 영상 n초)\" (video not transcribed yet, n seconds). That is not a pause, and it is filled in when the captions or the transcript are made again. With start, end, only that range. If it is long it is given in parts, with the time to continue from.", json!({ "start": num, "end": num }), &[]),
        t("cut_words", "Deletes words of the transcript. The video where they are spoken is cut with them. Numbers do not change after deleting.", json!({ "ranges": ranges }), &["ranges"]),
        t("restore_words", "Brings deleted words back together with their video.", json!({ "ranges": ranges }), &["ranges"]),
        t("fix_word", "Corrects the text of a word that was misheard. The video stays as it is.", json!({ "index": { "type": "integer" }, "text": s }), &["index", "text"]),
        t("add_cut", "Cuts out a range.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("set_layout", "Sets the screen layout of a range. It takes priority over automatic proposals. If start is omitted it starts at the playback position; if end is omitted it runs to the next layout range set by hand, or to the end of that video. A video can have several sources shot together (cameras of the clip in get_state): 0=the face video, 1 or more=the extra cameras and monitors. main is the source that fills the frame instead of the video itself (for screenOnly and pip; omit it for the video itself). cam is the source shown small (pip) or large (faceFull); 0 or omitted is the face video. Where the video has no such source, the usual one is shown. place (a corner), scale (height of the small picture as a ratio of the frame, 0.1~0.9) and x,y (its center, ratios 0~1; they win over place) move the small picture for this range only; without them the project settings apply. fade is the seconds the change into this range takes (0=hard cut, up to 2; omitted=the project setting; never more than half of the shorter of the two ranges). transition is how it looks; without it a change of source crossfades and a change of only position or size is animated. Right after a cut in the video there is no transition; cutStyle applies there. windows adds more small pictures (up to 4 in all). To change just one source and keep the others, use set_source.", json!({ "start": num, "end": num, "layout": layout, "windows": windows, "main": cam, "cam": cam, "place": place, "scale": num, "x": num, "y": num, "fade": num, "transition": turn }), &["layout"]),
        t("set_source", "Chooses how one source is shown in a range and leaves the others as they are: full=it fills the frame (what filled it before is hidden), window=a small picture (up to 4 at once), hidden=not shown. src is the source number (0=the face video, 1 or more=cameras of the clip; null or omitted=the video itself). Exactly one source always fills the frame: hiding or shrinking the one that fills it puts the video itself there, or for the video itself the first small picture. place, scale, x and y are for window. If start is omitted it starts at the playback position; if end is omitted it runs to the next layout range set by hand, or to the end of that video.", json!({ "start": num, "end": num, "src": { "type": ["integer", "null"], "minimum": 0 }, "show": { "type": "string", "enum": ["full", "window", "hidden"] }, "place": place, "scale": num, "x": num, "y": num }), &["show"]),
        t("list_scenes", "Lists the scenes of this project. A scene is a named layout (layout, main, cam, windows, place, scale, x, y, fade, transition as in set_layout) that can be applied to any range; the first nine are on the number keys 1~9.", json!({}), &[]),
        t("save_scene", "Saves a scene. With id it changes that scene (only the values given, and clear lists the values to take away); without id it adds a new one, which needs name and layout. number moves it to that place in the list (1=first).", json!({ "id": s, "name": s, "layout": layout, "windows": windows, "main": cam, "cam": cam, "place": place, "scale": num, "x": num, "y": num, "fade": num, "transition": turn, "number": int, "clear": { "type": "array", "items": { "type": "string", "enum": ["main", "cam", "place", "scale", "position", "fade", "transition", "windows"] } } }), &[]),
        t("remove_scene", "Removes a scene from the list. Ranges it was applied to stay as they are.", json!({ "id": s }), &["id"]),
        t("apply_scene", "Applies a scene (by id, or by name) to a range, as set_layout would. If start is omitted it starts at the playback position; if end is omitted it runs to the next layout range set by hand, or to the end of that video.", json!({ "id": s, "name": s, "start": num, "end": num }), &[]),
        t("default_scenes", "Adds the usual scenes for the sources of this video where they are missing: the first screen with the first camera small, each screen alone, the other screen and camera pairs, each camera large.", json!({}), &[]),
        t("edit_camera", "Renames one extra source of a video (cam 1 or more) or says whether it is a recording of a screen (screen=true: another monitor; its background is never removed and it is never mirrored) or a camera. clip is the id of the video (if omitted, the one at the playback position).", json!({ "clip": s, "cam": cam, "name": s, "screen": bool }), &["cam"]),
        t("add_text", "Adds text. caption=caption at the bottom, title=large title. Words wrapped in *asterisks* get the accent color. A title without style is white text with only a shadow, so it is hard to read on a bright screen.", json!({ "kind": { "type": "string", "enum": ["caption", "title"] }, "text": s, "start": num, "end": num, "place": place, "scale": num, "style": style }), &["text", "start", "end"]),
        t("update_layer", "Changes one layer, such as a caption or title. Only the values given change. x,y are screen ratios 0~1. fade is the seconds it takes to appear and disappear (0~3; 0 means it appears at once). A layout item takes main, cam, windows, place, scale, x, y, fade and transition as set_layout does.", json!({ "id": s, "text": s, "start": num, "end": num, "place": place, "x": num, "y": num, "scale": num, "style": style, "volume": num, "fade": num, "effect": effect, "resetPosition": bool, "cam": { "type": "integer", "minimum": 0, "description": "Only for a layout item: the camera to show" }, "main": { "type": "integer", "minimum": 0, "description": "Only for a layout item: the source that fills the frame" }, "layout": layout, "windows": windows, "transition": turn, "clear": { "type": "array", "items": { "type": "string", "enum": ["main", "cam", "place", "scale", "position", "fade", "transition", "windows"] }, "description": "Only for a layout item: values to take away, so that the project settings apply again" } }), &["id"]),
        t("remove_proposal", "Deletes one proposal or layer.", json!({ "id": s }), &["id"]),
        t("set_speed", "Plays a range faster or slower (0.25~8). 1 puts it back to normal. Voices keep their pitch, and captions, face video and layers follow along; added sounds and music keep their own speed. mute=true turns off the sound of the video in the range, which suits 4 and above. All times in every tool stay the times before speeding up.", json!({ "start": num, "end": num, "speed": num, "mute": { "type": "boolean" } }), &["start", "end", "speed"]),
        t("review_proposals", "Accepts or rejects proposals, or puts them back to pending. If ids is omitted, all pending proposals.", json!({ "action": { "type": "string", "enum": ["accept", "reject", "pending"] }, "kind": { "type": "string", "enum": ["sync", "cut", "layout"] }, "ids": { "type": "array", "items": s } }), &["action"]),
        t("update_settings", "Changes settings. Use the names in project.settings of get_state exactly as they are. After changing the silence values (silenceMin, silencePad), auto_improve must be run again for them to take effect.",
            json!({ "removeBackground": { "type": "boolean" }, "defaultLayout": layout, "fill": { "type": "number", "description": "How much a video whose shape differs from the screen is enlarged. 0=all of it visible, 1=fills the screen (what overflows is cut off)" }, "pipScale": num, "pipX": num, "pipY": num, "faceFlip": { "type": "boolean" }, "silenceMin": num, "silencePad": num, "keepActiveSilence": { "type": "boolean" },
                "pipLeft": bool, "silenceThresholdDB": { "type": "number", "description": "0 means automatic" }, "cutStyle": { "type": "string", "enum": CUTS }, "introPath": { "type": "string", "description": "Video to put at the front. An empty string removes it" }, "outroPath": { "type": "string", "description": "Video to put at the end. An empty string removes it" },
                "captionSize": num, "captionPlace": place, "captionStyle": style, "captionAccent": { "type": "string", "enum": ACCENTS, "description": "Accent color" }, "micVolume": num, "systemVolume": num, "swapAudio": { "type": "boolean", "description": "true when the sound tracks of the screen recording are in the opposite order (track 1 is the computer sound, track 2 the microphone)" }, "musicVolume": num, "musicDuck": { "type": "boolean", "description": "Lowers the background music during speech" }, "layoutTransition": num }), &[]),
        t("list_projects", "Lists the saved projects, newest first. With find, only those whose name contains that text.", json!({ "find": s }), &[]),
        t("open_project", "Opens a saved project. Use the id from list_projects.", json!({ "id": s }), &["id"]),
        t("new_project", "Makes an empty project and opens it. Used to make something from scratch without a recording. Its length grows by itself as things are placed.", json!({ "name": s, "shape": shape, "background": color }), &[]),
        t("set_project", "Changes the name, shape, resolution or background color of the open project. original in shape is the recording's own size (up to 4K). quality sets the resolution of the exported video and keeps the shape: 1080p, 4k, or original (the size that comes with the shape: 1080p for wide, square and tall). 4k makes text and graphics sharper but adds no detail to smaller footage, and exporting takes longer.", json!({ "name": s, "shape": { "type": "string", "enum": ["wide", "square", "tall", "original"] }, "quality": { "type": "string", "enum": ["original", "1080p", "4k"] }, "background": color }), &[]),
        t("add_blank", "Inserts a blank screen of a single color. If at is omitted, at the very end.", json!({ "seconds": num, "color": color, "at": num }), &["seconds"]),
        t("add_clip", "Joins a video file on at the end, or inserts it at the position given in at. face is the face video shot together with it (if omitted, its pair is looked for in the recordings folder).", json!({ "path": s, "at": num, "face": s }), &["path"]),
        t("split_clip", "Splits the video at that time.", json!({ "at": num }), &["at"]),
        t("move_clip", "Changes the order of the videos. The captions and effects on it move with it. index is its position after the move (from 0).", json!({ "id": s, "index": int }), &["id", "index"]),
        t("remove_clip", "Removes one video. The items on it are removed with it.", json!({ "id": s }), &["id"]),
        t("duplicate_clip", "Duplicates one video right after itself.", json!({ "id": s }), &["id"]),
        t("replace_clip", "Changes only the video file, keeping the place and length.", json!({ "id": s, "path": s, "face": s }), &["id", "path"]),
        t("edit_clip", "Changes one video. fileStart/fileEnd=the range used inside the file (seconds), volume=0~2, faceOffset=face sync (±10 seconds).", json!({ "id": s, "fileStart": num, "fileEnd": num, "volume": num, "faceOffset": num }), &["id"]),
        t("add_camera", "Attaches one more camera video, shot together with a video, so that set_layout can show it where the face goes. clip is the id of the video (if omitted, the one at the playback position); every piece split from the same file gets it. If offset (camera time minus screen time, ±10 seconds) is omitted, it is synced by sound like the face video. Only the picture is used, not its sound. Up to 8 per video. The answer gives its number (cam).", json!({ "clip": s, "path": s, "name": { "type": "string", "description": "Label shown on screen, up to 30 characters" }, "offset": num }), &["path"]),
        t("set_camera_offset", "Sets the sync of one camera attached with add_camera by hand (camera time minus screen time, ±10 seconds). If that camera comes late, raise the value. cam is 1 or more; for cam 0, the face video, use set_sync_offset or the faceOffset of edit_clip. clip is the id of the video (if omitted, the one at the playback position); every piece split from the same file changes.", json!({ "clip": s, "cam": { "type": "integer", "minimum": 1 }, "seconds": num }), &["cam", "seconds"]),
        t("remove_camera", "Detaches one camera from a video (cam 0 is the face video). Layouts that showed it go back to the face video, and the cameras after it move up one number.", json!({ "clip": s, "cam": cam }), &["cam"]),
        t("copy_range", "Copies a range and inserts it at pasteAt.", json!({ "start": num, "end": num, "pasteAt": num }), &["start", "end", "pasteAt"]),
        t("move_range", "Moves a whole range to the position given in to.", json!({ "start": num, "end": num, "to": num }), &["start", "end", "to"]),
        t("delete_range", "Removes a range from the timeline completely (what follows moves up). To cut so that it can be brought back, use add_cut.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("add_effect", "Applies an effect to a range. scale is the magnification of zoom (1.05~3).", json!({ "start": num, "end": num, "effect": effect, "scale": num }), &["start", "end", "effect"]),
        t("add_image", "Places a picture or video file over the screen. scale is its size relative to the screen height (0.05~1).", json!({ "start": num, "end": num, "path": s, "place": place, "scale": num }), &["start", "end", "path"]),
        t("add_sound", "Adds a sound file. If at is omitted, at the playback position.", json!({ "path": s, "at": num, "volume": num }), &["path"]),
        t("set_music", "Sets the background music. If path is an empty string, it is removed. volume 0~1.", json!({ "path": s, "volume": num }), &[]),
        t("list_assets", "Lists the pictures, videos and sounds in the library, newest first. With find, only those whose name contains that text.", json!({ "find": s }), &[]),
        t("import_media", "Puts an address (https), a file path or data: text into the library and places it on the timeline. Used to bring in results made by other tools. Downloading from an address needs the user's permission.", json!({ "source": s, "name": s, "put": put, "at": num, "seconds": num, "scale": num }), &["source"]),
        t("set_sync_offset", "Sets the face sync of the first opened recording by hand (±10 seconds). If the face comes late, raise the value.", json!({ "seconds": num }), &["seconds"]),
        t("play", "Plays or stops the preview.", json!({ "playing": bool }), &["playing"]),
        t("create_motion", "Makes a motion graphic (free). Templates: title=title, lower=name tag, points=list, number=number, outro=closing. Each line of text is one item. If no template will do, write a Remotion component (TSX) in code. Exactly one export default, import only from react and remotion (AbsoluteFill, Sequence, Series, Loop, Freeze, Easing, interpolate, interpolateColors, spring, random, useCurrentFrame, useVideoConfig and so on). Draw pictures yourself with tags, CSS, SVG or canvas. img, video, audio, iframe, script, Img, staticFile, url(http…), fetch, window, document and setTimeout cannot be used. The text comes in as props.lines and the color as props.accent. If it is refused, fix the line the error names and send it again. The user must allow code before it runs. If a job number comes back, wait with wait_job.",
            json!({ "template": { "type": "string", "enum": ["title", "lower", "points", "number", "outro"] }, "text": s, "code": s, "seconds": num, "transparent": { "type": "boolean", "description": "See-through background. true when placing it over a video. Does not work on Windows" }, "accent": color, "put": put, "at": num }), &[]),
        t("generate_image", "Makes an image (paid, needs the user's permission; with engine, a model on the user's own computer). Avoid putting text that people should read into the picture as far as possible. Do not make realistic likenesses of real people without their permission.",
            json!({ "prompt": s, "provider": { "type": "string", "enum": ["openai", "gemini"] }, "engine": s, "seconds": num, "shape": shape, "transparent": bool, "put": put, "at": num, "end": num, "scale": num, "place": place }), &["prompt"]),
        t("generate_video", "Makes a short video (3~15 seconds) (paid, needs the user's permission). With imagePath, it starts from that picture. The shape is wide or tall (models the user connected directly can also do square). Do not make realistic likenesses of real people without their permission.", json!({ "prompt": s, "seconds": num, "engine": s, "shape": shape, "imagePath": s, "put": put, "at": num, "scale": num }), &["prompt"]),
        t("generate_voice", "Reads text aloud and makes speech. provider system=free (this computer's voice; Mac voices may only be used personally and cannot be used in videos that are published), gemini and elevenlabs=paid (for videos that are published; gemini ignores speed). If omitted, the one chosen in the settings.", json!({ "text": s, "at": num, "provider": { "type": "string", "enum": ["system", "gemini", "elevenlabs"] }, "engine": s, "voice": s, "speed": num, "tone": s, "volume": num, "put": put }), &["text"]),
        t("generate_sound_effect", "Adds a sound effect. system (free) is one of whoosh, pop, click, ding, success, error, boom, riser, typing. elevenlabs (paid) takes a description.", json!({ "sound": s, "at": num, "provider": { "type": "string", "enum": ["system", "elevenlabs"] }, "engine": s, "seconds": num, "volume": num, "put": put }), &["sound"]),
        t("generate_music", "Makes background music and lays it under the video. system (free) is one of calm, bright, lofi, tense. elevenlabs (paid) takes a description. Do not put names of singers or composers, titles of songs or albums, or lyrics in the description.", json!({ "mood": s, "seconds": num, "provider": { "type": "string", "enum": ["system", "elevenlabs"] }, "engine": s, "volume": num, "put": put }), &["mood"]),
        t("voice_effect", "Cleans up or changes the voice of a recording or sound layer (free, on this computer). denoise=reduce noise, clear=make it clearer, even=even out the loudness, effect=voice effect (deep=lower, high=higher, chipmunk=chipmunk, monster=monster, robot=robot, whisper=whisper, phone=telephone, megaphone=megaphone, echo=echo, cave=cave). The values given become the whole setting. If nothing is given, the original voice comes back. id is a video or a sound layer (if omitted, all). Do not use it to deceive by posing as another person.", json!({ "id": s, "denoise": bool, "clear": bool, "even": bool, "effect": { "type": "string", "enum": voice::EFFECTS.map(|e| e.0) } }), &[]),
        t("captions_to_voice", "Reads the captions aloud and places each reading at its caption. If one is longer than the time until the next caption, it is read a little faster. With mute, the original speech is turned off. Calling it again replaces what was read before. provider and voice are the same as in generate_voice. If omitted, the one chosen in the settings.", json!({ "provider": reader, "engine": s, "voice": s, "speed": num, "tone": s, "mute": bool }), &[]),
        t("write_script", "Writes down the narration script (does not read it aloud). Each line is read as one utterance, with a slightly longer rest at an empty line. If a line starts with a time like [0:12], it is read at that time of the finished video. The current script is script in get_state. Do not make up things that are not in the video.", json!({ "text": s }), &["text"]),
        t("narrate", "Reads the script aloud and places it on the timeline in order. If text is omitted, the script written down before. Lines without a time are read one after another from at (if omitted, the playback position). Calling it again replaces the narration placed before, and lines that were not changed are not made again (and cost nothing). tone is the manner of speaking and only gemini follows it (for example, calm and clear). provider and voice are the same as in generate_voice. So that the user can see the script, unless told to go ahead, first write it down with write_script and ask.", json!({ "text": s, "at": num, "provider": reader, "engine": s, "voice": s, "speed": num, "tone": s, "mute": bool }), &[]),
        t("extract_sound", "Takes the speech out of a video as a sound file and puts it in the library.", json!({ "id": s }), &["id"]),
        t("check_post", "Checks before posting whether the video fits the rules of that place (length, screen shape, number of characters, hashtags). With loudness, it also measures the loudness of the last exported video.", json!({ "place": site, "loudness": bool }), &["place"]),
        t("set_post", "Writes down the title, description and hashtags to use when posting. Only what is given changes. It does not post. Do not make up things that are not in the video. Reels and TikTok have no title field.", json!({ "place": site, "title": s, "text": s, "tags": { "type": "string", "description": "Written with spaces between, like #word #word" } }), &["place"]),
        t("get_chapters", "Makes chapter text for the YouTube description from the title layers.", json!({}), &[]),
        t("export_captions", "Saves the captions as a caption file (SRT). It matches the times of the finished video.", json!({}), &[]),
        t("save_cover", "Saves the scene at that time as a cover picture (jpg).", json!({ "time": num }), &["time"]),
        t("make_short", "Makes a vertical (9:16) copy with only the range left, and opens it. The original edit stays as it is. Shorts can be up to 3 minutes.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("make_ranking", "Makes a ranking short (a vertical video like a TOP 5) from several videos and opens it. The title, ranking list, rank text and sound effects are put in together, and all become layers that can be edited. items start from 1st place. If start is omitted, the loudest place is chosen. With again, the ranking short that is open now is remade with the changes (its current values are project.rank in get_state). Do not make up names or ranks; if you do not know, ask.",
            json!({ "title": { "type": "string", "description": "Title shown at the very top the whole time" }, "items": { "type": "array", "minItems": 2, "maxItems": 50, "items": { "type": "object", "properties": { "path": s, "name": s, "start": num, "seconds": num, "mute": bool }, "required": ["path", "name"] } },
                "countdown": { "type": "boolean", "description": "Shows from the last place up (default true)" }, "seconds": { "type": "number", "description": "Seconds to show each video (default 8)" }, "list": { "type": "boolean", "description": "Keeps the ranking list on screen the whole time (default true, up to 10 items)" },
                "sound": { "type": "string", "description": "Sound effect played at each change: whoosh, pop, ding, boom and so on. An empty string means none" }, "music": { "type": "string", "description": "calm, bright, lofi, tense or a sound file path. An empty string means none" }, "even": { "type": "boolean", "description": "Evens out the loudness that differs between videos (default true)" },
                "fill": { "type": "number", "description": "0=all of the video visible (default), 1=fills the screen" }, "accent": { "type": "string", "enum": ACCENTS }, "again": bool }), &["items"]),
        t("wait_job", "Waits until a making job is finished (up to 45 seconds at a time). If it is still running, call it again.", json!({ "id": s }), &["id"]),
        t(GATE, "Gets the user's permission before an outside tool is used. Do not call it yourself.", json!({ "tool_name": s, "input": { "type": "object" }, "tool_use_id": s }), &["tool_name"]),
        t("undo", "Undoes the last change.", json!({}), &[]),
        t("redo", "Does again what was undone.", json!({}), &[]),
        t("seek", "Moves the playback position (timeline seconds).", json!({ "time": num }), &["time"]),
        t("snapshot", "Shows the finished screen at that time as a picture (timeline seconds).", json!({ "time": num }), &["time"]),
        t("export", "Exports the finished video as mp4. It runs in the background; check it with export in get_state. Use it only when the user has clearly asked for it.", json!({}), &[]),
    ]
}

fn get<T: DeserializeOwned>(a: &Value, k: &str) -> Res<T> { serde_json::from_value(a[k].clone()).map_err(|_| format!("{k} 값이 없거나 올바르지 않습니다")) }
fn opt<T: DeserializeOwned>(a: &Value, k: &str) -> Res<Option<T>> { if a[k].is_null() { Ok(None) } else { get(a, k).map(Some) } }
/// 이름으로 고르는 값에 모르는 이름이 오면, 바꾼 척하지 않고 쓸 수 있는 이름을 알려 준다.
fn named(k: &str, v: &str, names: &[&str]) -> Res<()> { if names.contains(&v) { Ok(()) } else { Err(format!("{k}에 그런 이름은 없습니다: {v} (쓸 수 있는 이름: {})", names.join(", "))) } }
/// 글자 하나의 모양. 빈 글자는 따로 고르지 않는다는 뜻이다.
fn look(a: &Value) -> Res<Option<String>> { let v = opt::<String>(a, "style")?; if let Some(x) = v.as_deref().filter(|x| !x.is_empty()) { named("style", x, &LOOKS)?; } Ok(v) }
/// 타임라인 안의 구간으로 다듬는다.
fn span(a: &Value, p: &Project) -> Res<(f64, f64)> {
    let (s, e) = (get::<f64>(a, "start")?.clamp(0.0, p.duration), get::<f64>(a, "end")?.clamp(0.0, p.duration));
    if e - s < 0.05 { return Err("구간이 너무 짧거나 영상 밖입니다".into()); }
    Ok((s, e))
}
/// 카메라 번호. 0보다 작거나 정수가 아니면 받지 않는다.
fn cam_of(a: &Value) -> Res<Option<usize>> { if a["cam"].is_null() { Ok(None) } else { a["cam"].as_u64().map(|n| Some(n as usize)).ok_or("cam은 0 이상의 정수여야 합니다 (0은 얼굴 영상)".into()) } }
/// 소스 번호(main). cam과 같은 번호를 쓴다.
fn src_of(a: &Value, k: &str) -> Res<Option<usize>> { if a[k].is_null() { Ok(None) } else { a[k].as_u64().map(|n| Some(n as usize)).ok_or(format!("{k}은 0 이상의 정수여야 합니다 (0은 얼굴 영상)")) } }
/// 더 띄울 작은 화면들. 같은 소스를 두 번 적거나 넷을 넘기면 받지 않는다.
fn windows_of(a: &Value) -> Res<Option<Vec<Window>>> {
    if a["windows"].is_null() { return Ok(None); }
    let mut out: Vec<Window> = vec![];
    for v in a["windows"].as_array().ok_or("windows 값이 없거나 올바르지 않습니다")? {
        let mut w = Window { src: src_of(v, "src")?, place: opt(v, "place")?, ..Window::default() };
        put_num(&mut w.scale, v, "scale", INSET.0, INSET.1)?; put_num(&mut w.x, v, "x", 0.0, 1.0)?; put_num(&mut w.y, v, "y", 0.0, 1.0)?;
        if out.iter().any(|x| x.src == w.src) { return Err("작은 화면 하나에는 서로 다른 소스를 적어 주세요".into()); }
        out.push(w);
    }
    if out.len() > WINDOWS { return Err(format!("작은 화면은 한 번에 {WINDOWS}개까지 띄울 수 있습니다")); }
    Ok(Some(out))
}
/// 적어 준 작은 화면들의 소스가 그 구간에 있는가
fn check_windows(p: &Project, s: f64, e: f64, l: &[Window]) -> Res<()> { match l.iter().filter_map(|w| w.src).find(|n| !has_source(p, s, e, *n)) { Some(n) => Err(format!("그 구간의 영상에 {n}번 소스가 없습니다")), None => Ok(()) } }
/// 구간에 걸친 영상 가운데 n번 소스를 가진 것이 있는가
fn has_source(p: &Project, s: f64, e: f64, n: usize) -> bool { p.track().iter().zip(p.clip_starts()).any(|(k, at)| at < e && at + k.length() > s && k.cam_path(n).is_some()) }
/// 시작과 끝을 주지 않은 구간: 재생 위치부터, 직접 정한 다음 화면 구성이나 그 영상의 끝까지.
fn span_here(c: &Core, a: &Value, p: &Project) -> Res<(f64, f64)> {
    let s = opt::<f64>(a, "start")?.unwrap_or_else(|| lock(&c.at).0).clamp(0.0, p.duration);
    let e = match opt::<f64>(a, "end")? { Some(e) => e.clamp(0.0, p.duration), None => p.scene_span(s).1 };
    if e - s < 0.05 { return Err("구간이 너무 짧거나 영상 밖입니다".into()); }
    Ok((s, e))
}
/// 장면과 화면 구성이 함께 쓰는 값들(main, cam, 작은 화면의 자리와 크기, 바뀌는 시간과 모습)을 받아 적는다. clear에 적은 것은 지운다.
#[allow(clippy::type_complexity)]
fn look_of(a: &Value, main: &mut Option<usize>, cam: &mut Option<usize>, place: &mut Option<Place>, scale: &mut Option<f64>, x: &mut Option<f64>, y: &mut Option<f64>, fade: &mut Option<f64>, transition: &mut Option<String>, windows: &mut Vec<Window>) -> Res<()> {
    for k in opt::<Vec<String>>(a, "clear")?.unwrap_or_default() { match k.as_str() { "main" => *main = None, "cam" => *cam = None, "place" => *place = None, "scale" => *scale = None, "position" => { *x = None; *y = None; } "fade" => *fade = None, "transition" => *transition = None, "windows" => windows.clear(), k => return Err(format!("clear에 그런 이름은 없습니다: {k} (쓸 수 있는 이름: main, cam, place, scale, position, fade, transition, windows)")) } }
    if let Some(n) = src_of(a, "main")? { *main = Some(n); }
    if let Some(n) = cam_of(a)? { *cam = Some(n).filter(|n| *n > 0); }
    if let Some(v) = opt::<Place>(a, "place")? { *place = Some(v); *x = None; *y = None; }
    put_num(scale, a, "scale", INSET.0, INSET.1)?; put_num(x, a, "x", 0.0, 1.0)?; put_num(y, a, "y", 0.0, 1.0)?; put_num(fade, a, "fade", 0.0, TURN)?;
    if let Some(v) = opt::<String>(a, "transition")? { if !TURNS.contains(&v.as_str()) { return Err(format!("바뀌는 모습에 그런 이름은 없습니다: {v} (쓸 수 있는 이름: {})", TURNS.join(", "))); } *transition = Some(v); }
    if let Some(l) = windows_of(a)? { *windows = l; }
    Ok(())
}
fn put_num(slot: &mut Option<f64>, a: &Value, k: &str, lo: f64, hi: f64) -> Res<()> { if let Some(v) = opt::<f64>(a, k)? { *slot = Some(v.clamp(lo, hi)); } Ok(()) }

/// 녹화의 싱크를 새로 정하면, 그 녹화의 영상에 따로 적어 둔 값을 지운다. 남아 있으면 그 영상은 새 싱크를 따르지 않는다.
fn unpin(p: &mut Project) { let (s, f) = (p.screen_path.clone(), p.face_path.clone()); for k in p.clips.iter_mut().flatten().filter(|k| k.path == s && k.face == f) { k.offset = None; } }

/// 준 값만 바꾼 설정. 모르는 이름이나 종류가 다른 값은 받지 않고, 숫자는 쓸 수 있는 범위로 맞춘다.
pub fn merge(st: &Settings, a: &Map<String, Value>) -> Res<Settings> {
    let mut v = json!(st);
    for (k, x) in a {
        if ["introPath", "outroPath", "musicPath"].contains(&k.as_str()) {
            let f = x.as_str().unwrap_or("");
            let ok = f.is_empty() || (Path::new(f).is_file() && if k == "musicPath" { is_sound(f) || is_video(f) } else { is_video(f) });
            if !ok { return Err(format!("쓸 수 없는 파일입니다: {}", file_name(f))); }
            v[k] = if f.is_empty() { Value::Null } else { json!(f) };
            continue;
        }
        let one = x.as_str().unwrap_or("");
        match k.as_str() { "cutStyle" => named(k, one, &CUTS)?, "captionAccent" => named(k, one, &ACCENTS)?, "captionStyle" if one.is_empty() => { v[k] = Value::Null; continue; } "captionStyle" => named(k, one, &LOOKS)?, _ => {} }
        if k == "pipLeft" { v["pipX"] = Value::Null; v["pipY"] = Value::Null; }
        if k == "captionBox" { v["captionStyle"] = Value::Null; }
        if k == "silenceThresholdDB" && x.as_f64().unwrap_or(0.0) == 0.0 { v[k] = Value::Null; continue; }
        let known = ["fill", "removeBackground", "defaultLayout", "pipScale", "pipX", "pipY", "pipLeft", "faceFlip", "silenceMin", "silencePad", "silenceThresholdDB", "keepActiveSilence", "captionSize", "captionPlace", "captionStyle", "captionAccent", "captionBox", "micVolume", "systemVolume", "swapAudio", "musicVolume", "musicDuck", "layoutTransition", "cutStyle"];
        if !known.contains(&k.as_str()) { return Err(format!("모르는 설정입니다: {k}")); }
        let r = match k.as_str() { "pipScale" => (0.1, 0.9), "pipX" | "pipY" | "musicVolume" | "fill" => (0.0, 1.0), "silenceMin" => (0.3, 10.0), "silencePad" => (0.0, 1.0), "captionSize" => (0.5, 2.5), "micVolume" | "systemVolume" => (0.0, 2.0), "layoutTransition" => (0.0, 1.5), _ => (-100.0, 0.0) };
        v[k] = match x.as_f64() { Some(n) => json!(n.clamp(r.0, r.1)), None => x.clone() };
    }
    serde_json::from_value(v).map_err(|e| format!("설정 값이 올바르지 않습니다: {e}"))
}

fn hear(c: &Core, who: Who, p: &Project, a: &Value, what: &str, regions: &[(f64, f64)]) -> Res<Vec<Heard>> {
    let lang = opt::<String>(a, "language")?.filter(|l| !l.is_empty()).unwrap_or_else(|| c.language());
    // 설정의 '말소리를 글자로'에서 고른 곳에 맡긴다.
    let to = lock(&c.ai).get(duocut_ai::config::Job::Speech).provider;   // 따로 읽는다. 아래의 match에 바로 쓰면 받아쓰는 몇 분 동안 AI 설정이 잠긴다
    let heard = match to {
        duocut_ai::Provider::System => c.engine.transcribe(p, regions, &lang, &|v| c.step(&format!("{what} 만드는 중… {}%", (v * 100.0) as i32)))?,
        to => outside(c, who, p, regions, &lang, what, to)?,
    };
    talk::going()?;
    Ok(heard)
}

/// 바깥 받아쓰기 서비스에 맡긴다. 말하는 구간만 모아 보내고, 돌아온 낱말의 시간을 타임라인 시간으로 되돌린다.
/// 소리가 바깥으로 나가고 돈이 드는 일이라, 누가 시켰든 보낼 때마다 화면에서 허락을 받는다.
fn outside(c: &Core, who: Who, p: &Project, regions: &[(f64, f64)], lang: &str, what: &str, to: duocut_ai::Provider) -> Res<Vec<duocut_core::captions::Heard>> {
    use duocut_core::captions::{pack, unpack, PACK_GAP};
    if to != duocut_ai::Provider::Elevenlabs { return Err(format!("{}(으)로는 받아쓸 수 없습니다", to.label())); }
    duocut_ai::key_ready(to)?;
    let total = regions.iter().map(|r| r.1 - r.0).sum::<f64>() + PACK_GAP * regions.len().saturating_sub(1) as f64;   // 사이에 넣는 틈도 보내고, 그만큼 돈이 든다
    let length = if total >= 60.0 { format!("{}분 {}초", (total / 60.0) as i64, (total % 60.0) as i64) } else { format!("{}초", total.ceil() as i64) };
    let title = if who == Who::User { format!("말소리 {length}를 {}에 보내 받아쓸까요?", to.label()) } else { format!("{} 말소리 {length}를 {}에 보내 받아쓰려고 합니다", who.subject(), to.label()) };
    asks::permit(c, who, None, &title, "녹음에서 말하는 부분의 소리가 그 회사로 전송되고, 보낸 길이만큼 그 계정의 크레딧(돈)이 듭니다. 다른 사람의 목소리가 들어 있으면 먼저 그 사람의 동의를 받으세요.", "받아쓰기를 허락하지 않았거나 5분 안에 답이 없었습니다")?;
    c.step(&format!("{what} 만드는 중… 말소리를 모으는 중"));
    let file = connect::Temp::new(".pcm");
    let made = c.engine.voice(p, &file.0.to_string_lossy());
    let data = std::fs::read(&file.0);
    drop(file);
    made?;
    let samples: Vec<i16> = data.map_err(|e| format!("말소리를 읽지 못했습니다: {e}"))?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let (sent, starts) = pack(&samples, regions, analysis::RATE);
    c.step(&format!("{what} 만드는 중… {}의 답을 기다리는 중", to.label()));
    let words = tauri::async_runtime::block_on(talk::unless(duocut_ai::gen::eleven_words(sent.iter().flat_map(|v| v.to_le_bytes()).collect(), lang)))?;
    Ok(unpack(&words, &starts, regions))
}

pub fn run(c: &Arc<Core>, who: Who, name: &str, a: &Value) -> Res<String> {
    let r = act(c, who, name, a)?;
    if !READS.contains(&name) { voices::listen(c); }   // 영상을 새로 넣었거나 '말할 때 음악 줄이기'를 켰으면 말하는 곳을 찾아 둔다
    Ok(r)
}
fn act(c: &Arc<Core>, who: Who, name: &str, a: &Value) -> Res<String> {
    Ok(match name {
        "get_state" => tell::state(c, opt(a, "start")?.unwrap_or(f64::MIN), opt(a, "end")?.unwrap_or(f64::MAX), opt(a, "kind")?).to_string(),
        "list_recordings" => tell::rows(c.scan(), opt(a, "find")?),
        "open_recording" => { let _b = c.busy("여는 중…")?; c.open(&get::<String>(a, "screen")?, opt::<String>(a, "face")?.as_deref())? }
        "list_projects" => tell::rows(projects::list(c), opt(a, "find")?),
        "open_project" => { let _b = c.busy("여는 중…")?; let id: String = get(a, "id")?; c.open(&id, Some(""))? }   // 하던 대로 연다. 얼굴 없이 하던 편집에 짝을 찾아 붙이지 않는다
        "new_project" => {
            let _b = c.busy("새 프로젝트 만드는 중…")?;
            let k = Shape::parse(&opt::<String>(a, "shape")?.unwrap_or("wide".into())).ok_or("모양은 wide, square, tall 중 하나입니다")?;
            projects::create(c, &opt::<String>(a, "name")?.unwrap_or_default(), k.size(), &opt::<String>(a, "background")?.unwrap_or("#101014".into()))?;
            "새 프로젝트를 만들었습니다".into()
        }
        "set_project" => { projects::set(c, opt(a, "name")?, opt(a, "shape")?, opt(a, "quality")?, opt(a, "background")?)?; "프로젝트를 바꿨습니다".into() }
        "add_blank" => format!("빈 화면을 넣었습니다 (id {})", clips::add_blank(c, get(a, "seconds")?, opt::<String>(a, "color")?.as_deref(), opt(a, "at")?)?),
        "add_clip" => { let _b = c.busy("영상 넣는 중…")?; format!("영상을 넣었습니다 (id {})", clips::add(c, &[get(a, "path")?], opt(a, "at")?, opt::<String>(a, "face")?.as_deref())?[0]) }
        "split_clip" => { clips::split(c, get(a, "at")?)?; "나눴습니다".into() }
        "move_clip" => { clips::range(&c.need()?, &get::<String>(a, "id")?)?; clips::reorder(c, &get::<String>(a, "id")?, get(a, "index")?)?; "순서를 바꿨습니다".into() }
        "remove_clip" => { clips::remove(c, &get::<String>(a, "id")?)?; "영상을 뺐습니다".into() }
        "duplicate_clip" => { clips::duplicate(c, None, Some(&get::<String>(a, "id")?), None)?; "복제했습니다".into() }
        "replace_clip" => { let _b = c.busy("영상 바꾸는 중…")?; clips::replace(c, &get::<String>(a, "id")?, &get::<String>(a, "path")?, opt::<String>(a, "face")?.as_deref())?; "영상을 바꿨습니다".into() }
        "edit_clip" => {
            let id: String = get(a, "id")?;
            let (s, e) = (opt(a, "fileStart")?, opt(a, "fileEnd")?);
            if s.is_some() || e.is_some() { clips::trim(c, &id, s, e)?; }
            let (v, o) = (opt(a, "volume")?, opt(a, "faceOffset")?);
            if v.is_some() || o.is_some() { clips::tune(c, &id, v, o)?; }
            "영상을 고쳤습니다".into()
        }
        "copy_range" => {
            let p = c.need()?;
            let (s, e) = span(a, &p)?;
            let (b, at) = (p.copy_range(s, e), get::<f64>(a, "pasteAt")?);
            c.edit(|p| { p.paste(&b, at); })?;
            "복사해 넣었습니다".into()
        }
        "move_range" => { let (s, e) = span(a, &c.need()?)?; let to: f64 = get(a, "to")?; if to > s && to < e { return Err("옮길 자리가 구간 안에 있습니다".into()); } c.edit(|p| p.move_range(s, e, to))?; "구간을 옮겼습니다".into() }
        "delete_range" => { let (s, e) = span(a, &c.need()?)?; c.edit(|p| p.remove_range(s, e))?; "구간을 뺐습니다".into() }
        "add_effect" => {
            let e: Effect = get(a, "effect")?;
            let mut q = Proposal::manual(Kind::Effect, get(a, "start")?, get(a, "end")?);
            q.effect = Some(e);
            q.scale = if e == Effect::Zoom { Some(opt::<f64>(a, "scale")?.unwrap_or(1.3).clamp(1.05, 3.0)) } else { None };
            format!("효과를 넣었습니다 (id {})", clips::put(c, q)?)
        }
        "add_image" => format!("넣었습니다 (id {})", clips::picture(c, &get::<String>(a, "path")?, get(a, "start")?, opt(a, "end")?, opt(a, "scale")?, None, opt(a, "place")?)?),
        "add_sound" => { let at = opt(a, "at")?.unwrap_or_else(|| lock(&c.at).0); format!("소리를 넣었습니다 (id {})", clips::sound(c, &get::<String>(a, "path")?, at, opt(a, "volume")?)?) }
        "set_music" => {
            let mut m = Map::new();
            if !a["path"].is_null() { m.insert("musicPath".into(), a["path"].clone()); }
            if !a["volume"].is_null() { m.insert("musicVolume".into(), json!(get::<f64>(a, "volume")?.clamp(0.0, 1.0))); }
            let st = merge(&c.need()?.settings, &m)?;
            c.edit(|p| p.settings = st)?;
            "배경 음악을 바꿨습니다".into()
        }
        "list_assets" => tell::rows(clips::assets(c), opt(a, "find")?),
        "import_media" => {
            // 받는 데 오래 걸릴 수 있다. 그 사이에 다른 영상을 열거나 재생 위치를 옮겨도, 시킬 때의 자리에 놓는다.
            let (was, now) = (c.project().map(|p| p.screen_path), lock(&c.at).0);
            let path = connect::import(c, who, &get::<String>(a, "source")?, opt::<String>(a, "name")?.as_deref())?;
            let (put, at, secs, scale) = (opt::<String>(a, "put")?.unwrap_or("layer".into()), opt::<f64>(a, "at")?, opt::<f64>(a, "seconds")?, opt::<f64>(a, "scale")?);
            if put == "none" || was.is_none() { format!("보관함에 넣었습니다: {path}") }
            else if c.project().map(|p| p.screen_path) != was { format!("다른 영상이 열려 보관함에만 넣었습니다: {path}") }
            else if put == "clip" && !is_sound(&path) { format!("이어 붙였습니다 (id {}): {path}", if is_image(&path) { make::scene(c, &path, at, secs, scale, None)? } else { clips::add(c, &[path.clone()], at, None)?.remove(0) }) }
            else {
                let t = at.unwrap_or(now);
                let id = if is_sound(&path) { clips::sound(c, &path, t, None)? } else { clips::picture(c, &path, t, secs.map(|s| t + s.max(0.2)), scale, None, None)? };
                format!("타임라인에 넣었습니다 (id {id}): {path}")
            }
        }
        "set_sync_offset" => {
            let (p, v) = (c.need()?, get::<f64>(a, "seconds")?.clamp(-10.0, 10.0));
            if p.face_path.is_none() { return Err("처음 연 녹화에 얼굴이 없습니다. 영상마다 맞추려면 edit_clip의 faceOffset을 쓰세요".into()); }
            c.edit(|p| {
                unpin(p);
                // 직접 맞춘 값은 하나만 둔다. 미는 동안 되돌리기가 한 단계로 묶이게 번호를 유지한다.
                // 맨 뒤의 싱크가 쓰인다. 그 뒤에 자동으로 맞춘 값이 생겼으면, 제자리에서 고쳐서는 아무 일도 일어나지 않는다.
                let mut q = match p.proposals.iter().rposition(|q| q.kind == Kind::Sync && q.origin == "manual") { Some(i) => p.proposals.remove(i), None => Proposal::manual(Kind::Sync, 0.0, p.duration).note("직접 맞춤") };
                (q.offset, q.status) = (Some(v), Status::Accepted);
                p.proposals.push(q);
            })?;
            format!("싱크를 {v:+.3}초로 맞췄습니다")
        }
        "play" => { let on: bool = get(a, "playing")?; c.need()?; (c.emit)("play", json!(on)); if on { "재생합니다" } else { "멈췄습니다" }.into() }
        "create_motion" | "generate_image" | "generate_video" | "generate_voice" | "generate_sound_effect" | "generate_music" => generate(c, who, name, a)?,
        "wait_job" => {
            let (id, t) = (get::<String>(a, "id")?, Instant::now());
            loop {
                let j = make::view(c, &id)?;
                if j["state"] != "running" || t.elapsed().as_secs() >= 45 { return Ok(j.to_string()); }
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
        "voice_effect" => {
            let on = |k: &str| opt::<bool>(a, k).map(|v| v.unwrap_or(false));
            let how = voice::How { denoise: on("denoise")?, clear: on("clear")?, even: on("even")?, effect: opt::<String>(a, "effect")?.filter(|e| !e.is_empty()) };
            let _b = c.busy("목소리 바꾸는 중…")?;
            voices::apply(c, opt::<String>(a, "id")?.as_deref(), &how)?
        }
        "write_script" => { voices::write(c, &get::<String>(a, "text")?)?; "대본을 적어 두었습니다. 목소리 탭에서 보고 고칠 수 있습니다".into() }
        "captions_to_voice" | "narrate" => {
            let mut o = a.as_object().cloned().unwrap_or_default();
            o.retain(|_, v| !v.is_null());
            let (text, at, mute) = (opt::<String>(a, "text")?, opt(a, "at")?, opt(a, "mute")?.unwrap_or(false));
            for k in ["text", "at", "mute"] { o.remove(k); }
            o.insert("kind".into(), json!("voice"));
            let r = serde_json::from_value(Value::Object(o)).map_err(|e| format!("값이 올바르지 않습니다: {e}"))?;
            let _b = c.busy("나레이션 준비 중…")?;
            if name == "narrate" { if let Some(t) = &text { voices::write(c, t)?; } voices::script(c, who, r, at, mute)? } else { voices::captions(c, who, r, mute)? }
        }
        "extract_sound" => { let _b = c.busy("소리 꺼내는 중…")?; voices::extract(c, &get::<String>(a, "id")?)? }
        "check_post" => social::check(c, &get::<String>(a, "place")?, opt(a, "loudness")?.unwrap_or(false))?.to_string(),
        "set_post" => { social::write(c, &get::<String>(a, "place")?, opt(a, "title")?, opt(a, "text")?, opt(a, "tags")?)?; "올릴 글을 적어 두었습니다".into() }
        "get_chapters" => social::chapter_text(c, &c.need()?)?,
        "export_captions" => format!("자막 파일을 저장했습니다: {}", social::save_srt(c)?),
        "save_cover" => format!("표지 그림을 저장했습니다: {}", social::cover(c, get(a, "time")?)?),
        "make_ranking" => {
            let _b = c.busy("순위 쇼츠 만드는 중…")?;
            crate::rank::build(c, serde_json::from_value(a.clone()).map_err(|e| format!("순위 값이 올바르지 않습니다: {e}"))?, opt(a, "again")?.unwrap_or(false))?
        }
        "make_short" => { let (s, e) = span(a, &c.need()?)?; let _b = c.busy("쇼츠 만드는 중…")?; social::short(c, s, e)? }
        GATE => connect::approve(c, who, a),
        // 여기부터는 화면에서만 쓴다(AI 도구 목록에는 없다).
        "record" => { voices::record(c)?; String::new() }
        "record_stop" => voices::stop(c, opt(a, "at")?, opt(a, "keep")?.unwrap_or(true))?,
        "make" => { let id = make::start(c, who, serde_json::from_value(a.clone()).map_err(|e| format!("만들기 값이 올바르지 않습니다: {e}"))?)?; json!({ "id": id }).to_string() }
        "start_videos" => { let _b = c.busy("영상 여는 중…")?; projects::from_videos(c, &get::<Vec<String>>(a, "paths")?)?; "영상으로 새 프로젝트를 만들었습니다".into() }
        "close_project" => { c.close(opt(a, "discard")?.unwrap_or(false))?; String::new() }
        "save_project" => { c.flush()?; c.changed(); "저장했습니다".into() }
        "rename_project" => { projects::rename(c, &get::<String>(a, "id")?, &get::<String>(a, "name")?)?; "이름을 바꿨습니다".into() }
        "duplicate_project" => { projects::duplicate(c, &get::<String>(a, "id")?)?; "사본을 만들었습니다".into() }
        "trash_project" => projects::trash(c, &get::<String>(a, "id")?)?,
        "relink_project" => projects::relink(c, &get::<String>(a, "id")?, opt::<String>(a, "folder")?.as_deref(), opt::<String>(a, "file")?.as_deref(), opt::<String>(a, "lost")?.as_deref())?,
        "drop_face" => { if clips::drop_face(c, &get::<String>(a, "path")?)? { "이 얼굴 영상을 쓰던 곳에서 모두 뺐습니다. 되돌리기로 살릴 수 있습니다".into() } else { return Err("그 얼굴 영상은 쓰고 있지 않습니다".into()) } }
        "add_clips" => { let _b = c.busy("영상 넣는 중…")?; let n = clips::add(c, &get::<Vec<String>>(a, "paths")?, opt(a, "at")?, None)?.len(); format!("영상 {n}개를 이어 붙였습니다") }
        "drop" => { let _b = c.busy("파일 넣는 중…")?; clips::drop(c, &get::<Vec<String>>(a, "paths")?, opt(a, "pos")?, opt(a, "time")?, opt(a, "main")?.unwrap_or(false))? }
        "copy" | "cut_out" | "duplicate" => {
            let (item, clip, r) = (opt::<String>(a, "item")?, opt::<String>(a, "clip")?, opt::<(f64, f64)>(a, "range")?);
            if name == "duplicate" { clips::duplicate(c, item.as_deref(), clip.as_deref(), r)?; return Ok("복제했습니다".into()); }
            let said = clips::copy(c, item.as_deref(), clip.as_deref(), r)?;
            if name == "copy" { return Ok(said); }
            if let Some(i) = item { c.edit(|p| p.proposals.retain(|q| q.id != i))?; } else if let Some(k) = clip { clips::remove(c, &k)?; } else if let Some((s, e)) = r { c.edit(|p| p.remove_range(s, e))?; }
            format!("잘라냈습니다. {}로 붙입니다", clips::PASTE)
        }
        "paste" => { clips::paste(c, get(a, "at")?)?; "붙여넣었습니다".into() }
        "keep" => format!("보관함에 {}개를 넣었습니다", clips::keep(c, &get::<Vec<String>>(a, "paths")?)?.len()),
        "clear_kind" => { let k: Kind = get(a, "kind")?; c.edit(|p| p.proposals.retain(|q| q.kind != k))?; "모두 지웠습니다. 되돌리기로 살릴 수 있습니다".into() }
        "reset_positions" => { let k: Kind = get(a, "kind")?; c.edit(|p| for q in p.proposals.iter_mut().filter(|q| q.kind == k) { q.x = None; q.y = None; })?; "기본 위치로 돌렸습니다".into() }
        "undo_ai" => { c.undo_ai()?; "AI가 일하기 전으로 돌아갔습니다(그 뒤에 직접 고친 것 포함). 되돌리기로 다시 살릴 수 있습니다".into() }
        "cancel_job" => make::cancel(c, &get::<String>(a, "id")?).into(),
        "auto_improve" => {
            let mut p = c.need()?;
            let want: Vec<String> = opt(a, "features")?.unwrap_or(vec!["sync".into(), "layout".into(), "silence".into()]);
            let _b = c.busy("소리 읽는 중…")?;
            let db = c.db(&p).or_else(|e| if want == ["sync"] { Ok(vec![0.0]) } else { Err(e) })?;   // 싱크만 맞출 때는 앞부분의 소리만 따로 읽어 견주므로, 끝까지 읽지 못했어도 한다
            if !db.iter().any(|x| *x > -119.0) { return Err("소리가 없는 영상입니다".into()); }
            let has = |k: &str| want.iter().any(|w| w == k);
            let mut notes = vec![];
            if has("sync") {
                // 한꺼번에 다듬을 때는 직접 맞춘 싱크를 덮지 않는다. 싱크를 콕 집어 시켰으면 다시 맞춘다.
                let own = a["features"].is_null() && (p.proposals.iter().any(|q| q.kind == Kind::Sync && q.origin == "manual" && q.active()) || p.clips.iter().flatten().any(|k| k.path == p.screen_path && k.face == p.face_path && k.offset.is_some()));
                match &p.face_path {
                    None => notes.push("싱크: 얼굴 영상이 없습니다".to_string()),
                    Some(_) if own => notes.push("싱크: 직접 맞춘 값을 그대로 두었습니다".into()),
                    Some(f) => { c.step("싱크 맞추는 중…"); match c.engine.sync(&p.screen_path, p.settings.swap_audio as usize, f) {
                        Ok(r) => { let found = r.is_some_and(|r| r.1 >= 0.3); c.edit_same(&p, |q| { if found { unpin(q); } notes.push(analysis::put_sync(q, r)) })?; if found { unpin(&mut p); } }
                        Err(e) if want.len() == 1 => return Err(e),
                        Err(e) => notes.push(format!("싱크: {e}")),   // 얼굴 영상에 소리가 없어도 나머지는 다듬을 수 있다
                    } }
                }
            }
            if has("layout") || (has("silence") && p.settings.keep_active_silence) {
                c.step("화면 변화 보는 중…");
                let act = c.activity(&p)?;
                c.edit_same(&p, |q| { if has("layout") { notes.push(analysis::put_layout(q, &db, &act)); } if has("silence") { notes.push(analysis::put_silence(q, &db, &act)); } })?;
            } else if has("silence") { c.edit_same(&p, |q| notes.push(analysis::put_silence(q, &db, &Default::default())))?; }
            notes.join("\n")
        }
        "make_transcript" | "auto_captions" => {
            let p = c.need()?;
            let captions = name == "auto_captions";
            let what = if captions { "자막" } else { "대본" };
            let _b = c.busy(&format!("{what} 만드는 중…"))?;
            let mut all = analysis::speech_regions(&c.db(&p)?, &p.settings, p.duration);
            let said = Heard { end: p.duration, words: p.tokens().into_iter().filter(|t| captions && !t.is_pause()).map(|t| (t.start, t.end, t.text)).collect() };
            if said.words.is_empty() {
                if all.is_empty() { return Err("말소리를 찾지 못했습니다".into()); }
                let heard = hear(c, who, &p, a, what, &all)?;
                if heard.iter().all(|h| h.words.is_empty()) { return Err("알아들은 말이 없습니다".into()); }
                return write_down(c, &p, &heard, captions);
            }
            // 대본이 있으면 그 글로 만든다. 다시 들으면 고쳐 둔 단어가 자막에서 사라지고, 시간과 돈도 또 든다. 대본을 만든 뒤에 넣은 영상만 듣는다.
            let new: Vec<_> = p.track().iter().zip(p.clip_starts()).filter(|(k, _)| p.words.as_ref().is_some_and(|w| !w.contains_key(&k.path))).map(|(k, a)| (a, a + k.length())).collect();
            let fresh: Vec<_> = all.iter().flat_map(|r| new.iter().map(|n| (r.0.max(n.0), r.1.min(n.1)))).filter(|r| r.1 - r.0 > 0.3).collect();
            let mut heard = if fresh.is_empty() { vec![] } else { hear(c, who, &p, a, what, &fresh)? };
            all.retain(|r| r.1 - r.0 > 1.5 && !new.iter().any(|n| n.0 < r.1 && r.0 < n.1) && !said.words.iter().any(|w| w.0 < r.1 && r.0 < w.1));
            let blank = all.iter().map(|r| r.1 - r.0).sum::<f64>();
            heard.push(said);
            let r = write_down(c, &p, &heard, true)?;
            if blank < 3.0 { r } else { format!("{r}. 소리가 있지만 대본에 글이 없는 곳이 {}초쯤 있습니다. 빠진 말이 있으면 대본을 다시 만든 다음 자막을 만드세요", blank.round()) }
        }
        "get_transcript" => { let ts = c.need()?.tokens(); if ts.iter().all(|t| t.is_pause()) { return Err("대본이 아직 없습니다. make_transcript로 만드세요".into()); } tell::transcript(&ts, opt(a, "start")?.unwrap_or(0.0), opt(a, "end")?.unwrap_or(f64::MAX)) }
        "cut_words" | "restore_words" => {
            let p = c.need()?;
            let ts = p.tokens();
            let mut picked = Picked::new();
            for r in get::<Vec<(usize, usize)>>(a, "ranges")? { if r.0 > r.1 || r.1 >= ts.len() { return Err(format!("대본에 없는 번호입니다: {}~{}", r.0, r.1)); } picked.extend(r.0..=r.1); }
            if picked.is_empty() { return Err("고른 단어가 없습니다".into()); }
            if name == "cut_words" {
                if picked.iter().all(|&i| ts[i].cut) { return Err("이미 지운 말입니다".into()); }
                let db = c.db(&p).unwrap_or_default();   // 자를 자리를 조용한 데로 조금 옮기는 데만 쓴다. 못 읽었으면 말의 시간 그대로 자른다
                let mut n = 0;
                c.edit_same(&p, |q| n = q.cut_tokens(&ts, &picked, &|t, lo, hi| analysis::quiet(&db, t, lo, hi)))?;
                if n == 0 { return Err("지운 것이 없습니다".into()); }
                format!("{n}곳을 지웠습니다")
            } else if c.edit_same(&p, |q| q.restore_tokens(&ts, &picked))? { "되살렸습니다".into() } else { return Err("되살릴 말이 없습니다".into()) }
        }
        "fix_word" => {
            let p = c.need()?;
            let ts = p.tokens();
            let t = ts.get(get::<usize>(a, "index")?).filter(|t| !t.is_pause()).ok_or("대본에 없는 번호입니다")?;
            // 고치는 사이에 앞에 영상이 들어오면 번호가 밀린다.
            if opt::<String>(a, "was")?.is_some_and(|w| w != t.text) { return Err("그 사이에 대본이 바뀌어서 고치지 않았습니다. 다시 고쳐 주세요".into()); }
            let text: String = get(a, "text")?;
            c.edit_same(&p, |q| q.fix_word(t, text.trim()))?;
            "고쳤습니다".into()
        }
        "add_cut" => { let (s, e) = span(a, &c.need()?)?; c.edit(|p| p.proposals.push(Proposal::manual(Kind::Cut, s, e).note("직접 자름")))?; "잘랐습니다".into() }
        "set_speed" => {
            let (s, e) = span(a, &c.need()?)?;
            let (speed, mute) = (get::<f64>(a, "speed")?, opt::<bool>(a, "mute")?.unwrap_or(false));
            if !(SPEED.0..=SPEED.1).contains(&speed) { return Err("빠르기는 0.25에서 8 사이여야 합니다".into()); }
            let mut id = None;
            c.edit(|p| id = p.set_speed(s, e, speed, mute))?;
            match id { Some(id) => format!("빠르기를 바꿨습니다 (id {id})"), None => "원래 빠르기로 되돌렸습니다".into() }
        }
        "set_layout" => {
            let p = c.need()?;
            let ((s, e), mut sc) = (span_here(c, a, &p)?, Scene::new("", get::<Layout>(a, "layout")?, None, None));
            look_of(&json!({ "main": a["main"], "cam": a["cam"], "place": a["place"], "scale": a["scale"], "x": a["x"], "y": a["y"], "fade": a["fade"], "transition": a["transition"], "windows": a["windows"] }), &mut sc.main, &mut sc.cam, &mut sc.place, &mut sc.scale, &mut sc.x, &mut sc.y, &mut sc.fade, &mut sc.transition, &mut sc.windows)?;
            // 구간에 걸친 어느 영상에도 없는 카메라면, 바꾼 척하지 않고 알려 준다.
            if let Some(n) = sc.cam.filter(|n| !has_source(&p, s, e, *n)) { return Err(format!("그 구간의 영상에 {n}번 카메라가 없습니다")); }
            if let Some(n) = sc.main.filter(|n| !has_source(&p, s, e, *n)) { return Err(format!("그 구간의 영상에 {n}번 소스가 없습니다")); }
            check_windows(&p, s, e, &sc.windows)?;
            c.edit(|p| { p.apply_scene(&sc, s, e); })?;
            "화면 구성을 바꿨습니다".into()
        }
        "set_source" => {
            let p = c.need()?;
            let ((s, e), src, show) = (span_here(c, a, &p)?, src_of(a, "src")?, get::<Show>(a, "show").map_err(|_| "show는 full, window, hidden 중 하나입니다".to_string())?);
            if let Some(n) = src.filter(|n| !has_source(&p, s, e, *n)) { return Err(format!("그 구간의 영상에 {n}번 소스가 없습니다")); }
            if !p.track().iter().zip(p.clip_starts()).any(|(k, at)| at < e && at + k.length() > s && k.first_cam().is_some()) { return Err("그 구간의 영상에는 소스가 하나뿐이라 바꿀 것이 없습니다".into()); }
            let mut at = Inset { place: opt(a, "place")?, ..Inset::default() };
            put_num(&mut at.scale, a, "scale", INSET.0, INSET.1)?; put_num(&mut at.x, a, "x", 0.0, 1.0)?; put_num(&mut at.y, a, "y", 0.0, 1.0)?;
            // 먼저 베낀 것에 해 본다. 넷을 넘으면 아무것도 바꾸지 않는다.
            if !p.clone().set_source(s, e, src, show, &at)? { return Ok("이미 그렇게 되어 있습니다".into()); }
            c.edit(|p| { let _ = p.set_source(s, e, src, show, &at); })?;
            "소스를 바꿨습니다".into()
        }
        "list_scenes" => json!(c.need()?.scenes.iter().enumerate().map(|(i, s)| { let mut v = json!(s); v["number"] = json!(i + 1); v }).collect::<Vec<_>>()).to_string(),
        "save_scene" => {
            let p = c.need()?;
            let id = opt::<String>(a, "id")?;
            let mut sc = match &id { Some(id) => p.scenes.iter().find(|s| s.id == *id).cloned().ok_or("그런 장면이 없습니다")?, None => Scene::new("", get::<Layout>(a, "layout")?, None, None) };
            if let Some(n) = opt::<String>(a, "name")? { sc.name = n; }
            if let Some(l) = opt::<Layout>(a, "layout")? { sc.layout = l; }
            look_of(a, &mut sc.main, &mut sc.cam, &mut sc.place, &mut sc.scale, &mut sc.x, &mut sc.y, &mut sc.fade, &mut sc.transition, &mut sc.windows)?;
            sc.tidy();
            if sc.name.is_empty() { return Err("장면의 이름을 적어 주세요".into()); }
            if id.is_none() && p.scenes.len() >= SCENES { return Err(format!("장면은 {SCENES}개까지 둘 수 있습니다")); }
            let (to, sid) = (opt::<usize>(a, "number")?, sc.id.clone());
            c.edit(|p| {
                let at = p.scenes.iter().position(|s| s.id == sc.id);
                if let Some(i) = at { p.scenes.remove(i); }
                let i = to.map(|n| n.saturating_sub(1)).or(at).unwrap_or(p.scenes.len()).min(p.scenes.len());
                p.scenes.insert(i, sc);
            })?;
            format!("장면을 저장했습니다 (id {sid})")
        }
        "remove_scene" => { let id: String = get(a, "id")?; if c.edit(|p| p.scenes.retain(|s| s.id != id))? { "장면을 지웠습니다".into() } else { return Err("그런 장면이 없습니다".into()) } }
        "apply_scene" => {
            let p = c.need()?;
            let (id, name) = (opt::<String>(a, "id")?, opt::<String>(a, "name")?);
            if id.is_none() && name.is_none() { return Err("id나 name으로 장면을 골라 주세요".into()); }
            let sc = p.scenes.iter().find(|s| id.as_ref().is_some_and(|i| s.id == *i)).or_else(|| p.scenes.iter().find(|s| name.as_ref().is_some_and(|n| s.name == n.trim()))).cloned().ok_or("그런 장면이 없습니다")?;
            let (s, e) = span_here(c, a, &p).map_err(|_| "여기에는 장면을 넣을 자리가 없습니다".to_string())?;
            let mut lid = String::new();
            c.edit(|p| lid = p.apply_scene(&sc, s, e))?;
            format!("장면을 넣었습니다: {} ({s:.2}~{e:.2}초, id {lid})", sc.name)
        }
        "default_scenes" => {
            let p = c.need()?;
            let new: Vec<Scene> = clips::starter_scenes(&p).into_iter().filter(|d| !p.scenes.iter().any(|s| s.name == d.name)).take(SCENES.saturating_sub(p.scenes.len())).collect();
            if new.is_empty() { return Err("더 만들 기본 장면이 없습니다. 소스가 둘 이상인 영상에서 만듭니다".into()); }
            let n = new.len();
            c.edit(|p| p.scenes.extend(new))?;
            format!("기본 장면 {n}개를 만들었습니다")
        }
        "edit_camera" => {
            let n = cam_of(a)?.ok_or("cam 값이 없거나 올바르지 않습니다")?;
            clips::edit_camera(c, opt::<String>(a, "clip")?.as_deref(), n, opt::<String>(a, "name")?.as_deref(), opt(a, "screen")?)?;
            "고쳤습니다".into()
        }
        "add_camera" => {
            let _b = c.busy("카메라 붙이는 중…")?;
            let (n, off, lost) = clips::add_camera(c, opt::<String>(a, "clip")?.as_deref(), &get::<String>(a, "path")?, opt::<String>(a, "name")?.as_deref(), opt(a, "offset")?)?;
            format!("카메라를 붙였습니다 (cam {n}, 싱크 {off:+.3}초){}", if lost { "\n소리로 싱크를 맞추지 못해 0으로 두었습니다. 맞지 않으면 빼고 offset을 주어 다시 붙이세요" } else { "" })
        }
        "set_camera_offset" => {
            let n = cam_of(a)?.ok_or("cam 값이 없거나 올바르지 않습니다")?;
            let v = clips::set_camera_offset(c, opt::<String>(a, "clip")?.as_deref(), n, get::<f64>(a, "seconds")?)?;
            format!("{n}번 카메라의 싱크를 {v:+.3}초로 맞췄습니다")
        }
        "remove_camera" => { let n = cam_of(a)?.ok_or("cam 값이 없거나 올바르지 않습니다")?; clips::remove_camera(c, opt::<String>(a, "clip")?.as_deref(), n)?; "카메라를 뺐습니다. 되돌리기로 살릴 수 있습니다".into() }
        "add_text" => {
            c.need()?;
            let kind = match opt::<String>(a, "kind")?.as_deref() { None | Some("caption") => Kind::Caption, Some("title") => Kind::Text, Some(k) => return Err(format!("모르는 종류입니다: {k}")) };
            let text: String = get(a, "text")?;
            if text.trim().is_empty() || text.chars().count() > 300 { return Err("글자는 1~300자로 적어 주세요".into()); }
            let mut q = Proposal::manual(kind, get(a, "start")?, get(a, "end")?);
            q.text = Some(text);
            q.place = opt(a, "place")?;
            q.scale = opt(a, "scale")?;
            q.style = look(a)?.filter(|x| !x.is_empty());
            format!("넣었습니다 (id {})", clips::put(c, q)?)
        }
        "update_layer" => {
            let (p, id) = (c.need()?, get::<String>(a, "id")?);
            let mut q = p.proposals.iter().find(|q| q.id == id).cloned().ok_or("그런 레이어가 없습니다")?;
            if let Some(t) = opt::<String>(a, "text")? { q.text = Some(p.rewrite(&q, &t)); }
            if q.kind.reviewable() && ["text", "place", "x", "y", "scale", "style", "fade"].iter().any(|k| !a[*k].is_null() && !(q.kind == Kind::Layout && *k != "text" && *k != "style")) { return Err("글자나 그림에만 쓸 수 있는 값입니다".into()); }
            if q.kind == Kind::Speed && ["text", "place", "x", "y", "style", "fade", "effect", "path"].iter().any(|k| !a[*k].is_null()) { return Err("속도에는 쓸 수 없는 값입니다".into()); }
            if q.kind == Kind::Sound && !a["fade"].is_null() { return Err("소리에는 쓸 수 없는 값입니다: fade".into()); }
            if q.kind != Kind::Layout { if let Some(k) = ["cam", "main", "clear", "layout", "transition", "windows"].iter().find(|k| !a[**k].is_null()) { return Err(format!("화면 구성에만 쓸 수 있는 값입니다: {k}")); } }
            if q.kind == Kind::Layout {
                if let Some(n) = cam_of(a)?.filter(|n| !has_source(&p, q.start, q.end, *n)) { return Err(format!("그 구간의 영상에 {n}번 카메라가 없습니다")); }
                if let Some(n) = src_of(a, "main")?.filter(|n| !has_source(&p, q.start, q.end, *n)) { return Err(format!("그 구간의 영상에 {n}번 소스가 없습니다")); }
                if let Some(l) = opt::<Layout>(a, "layout")? { q.layout = Some(l); }
                look_of(a, &mut q.main, &mut q.cam, &mut q.place, &mut q.scale, &mut q.x, &mut q.y, &mut q.fade, &mut q.transition, &mut q.windows)?;
                if !a["windows"].is_null() { check_windows(&p, q.start, q.end, &q.windows)?; }
            }
            let (s0, e0) = (opt::<f64>(a, "start")?, opt::<f64>(a, "end")?);
            if s0.is_some() || e0.is_some() {
                q.start = s0.unwrap_or(q.start).max(0.0);
                q.end = e0.unwrap_or(q.end).max(q.start + 0.1);
                if !p.standalone() || q.kind == Kind::Speed || q.kind.reviewable() { q.end = q.end.min(p.duration); q.start = q.start.min((q.end - 0.1).max(0.0)); }
            }
            if let Some(x) = opt::<Effect>(a, "effect")? { q.effect = Some(x); if x != Effect::Zoom { q.scale = None; } else if q.scale.is_none() { q.scale = Some(1.3); } }
            if opt::<bool>(a, "resetPosition")? == Some(true) { q.x = None; q.y = None; }
            if let Some(x) = opt::<String>(a, "path")? { if !(is_image(&x) || is_video(&x) || is_sound(&x)) { return Err("쓸 수 없는 파일입니다".into()); } q.path = Some(x); }
            if q.kind != Kind::Layout {
                if let Some(x) = opt::<Place>(a, "place")? { q.place = Some(x); q.x = None; q.y = None; }
                put_num(&mut q.x, a, "x", 0.0, 1.0)?; put_num(&mut q.y, a, "y", 0.0, 1.0)?; { let (lo, hi) = if q.kind == Kind::Speed { SPEED } else { (0.05, 5.0) }; put_num(&mut q.scale, a, "scale", lo, hi)? } put_num(&mut q.fade, a, "fade", 0.0, 3.0)?;
            }
            if let Some(x) = look(a)? { q.style = Some(x).filter(|x| !x.is_empty()); }
            put_num(&mut q.volume, a, "volume", 0.0, 2.0)?;
            c.edit_grow(q.end, |p| if let Some(old) = p.proposals.iter_mut().find(|x| x.id == id) { *old = q })?;
            "고쳤습니다".into()
        }
        "remove_proposal" => { let id: String = get(a, "id")?; if c.edit(|p| p.proposals.retain(|q| q.id != id))? { "지웠습니다".into() } else { return Err("그런 항목이 없습니다".into()) } }
        "review_proposals" => {
            let st = match get::<String>(a, "action")?.as_str() { "accept" => Status::Accepted, "reject" => Status::Rejected, "pending" => Status::Pending, _ => return Err("action은 accept나 reject여야 합니다".into()) };
            let ids: Option<Vec<String>> = opt(a, "ids")?;
            let kind: Option<Kind> = opt(a, "kind")?;
            let mut n = 0;
            c.edit(|p| n = p.review(st, |q| q.kind.reviewable() && kind.is_none_or(|k| k == q.kind) && match &ids { Some(i) => i.contains(&q.id), None => q.status == Status::Pending }))?;
            format!("제안 {n}개를 {}", match st { Status::Accepted => "승인했습니다", Status::Rejected => "거절했습니다", _ => "대기로 되돌렸습니다" })
        }
        "update_settings" => {
            let st = merge(&c.need()?.settings, a.as_object().ok_or("설정 값이 없습니다")?)?;
            c.edit(|p| { if p.settings.swap_audio != st.swap_audio { p.speech = None; } p.settings = st })?;   // 말소리 트랙이 바뀌면 말하는 곳도 다시 찾는다
            "설정을 바꿨습니다".into()
        }
        "undo" => { c.undo(true)?; "되돌렸습니다".into() }
        "redo" => { c.undo(false)?; "다시 했습니다".into() }
        "seek" => { let t = get::<f64>(a, "time")?.clamp(0.0, c.need()?.duration); c.seek(t); if who == Who::Ai { c.remote.show.store(true, std::sync::atomic::Ordering::Relaxed); } format!("{t:.1}초로 옮겼습니다") }
        "snapshot" => {
            let p = c.need()?;
            let f = c.data.join("snapshot.jpg").to_string_lossy().to_string();
            c.engine.snapshot(&p, get::<f64>(a, "time")?.clamp(0.0, p.duration), Some(540.0), &f)?;
            f
        }
        // AI에게 메신저로 시킨 것이면 완성 영상을 그 방으로 보낸다.
        "export" => export(c, c.talk.room().filter(|_| who == Who::Ai))?,
        _ => return Err(format!("모르는 도구입니다: {name}")),
    })
}

/// 알아들은 말로 대본이나 자막을 만든다. was는 받아쓰기를 맡길 때의 편집.
/// 받아쓰기에는 시간과 돈이 든다. 그 사이에 영상을 나누거나 순서를 바꿨어도, 닫고 시작 화면으로 나갔어도 결과를 버리지 않는다.
pub fn write_down(c: &Core, was: &Project, heard: &[Heard], captions: bool) -> Res<String> {
    let row = |p: &Project| p.track().into_iter().map(|k| (k.path, k.start, k.end)).collect::<Vec<_>>();
    let (mut same, mut made) = (true, 0);
    // 맡긴 그 편집이면 넣고 true
    let mut put = |q: &mut Project| {
        if q.screen_path != was.screen_path { return false; }
        same = row(q) == row(was);
        // 낱말은 파일마다 그 파일의 시간으로 적힌다. 맡길 때의 영상 줄로 적으면 지금 줄이 달라도 자리가 맞고, 자막은 지금 줄에서 다시 만든다.
        let mut t = Project { words: q.words.clone(), ..was.clone() };
        t.store_words(heard);
        // 자막을 만들 때는 이미 있는 대본을 그대로 두고, 처음 들은 영상의 말만 더한다. 듣는 사이에 고친 단어도 살아남는다.
        let first = !captions || q.tokens().iter().all(|t| t.is_pause());
        let old: Vec<_> = q.words.iter().flatten().filter(|(_, w)| !first && !w.is_empty()).map(|(k, w)| (k.clone(), w.clone())).collect();
        t.words.get_or_insert_default().extend(old);
        q.words = t.words;
        if captions { made = if same && first { q.put_captions(heard) } else { let words = q.tokens().into_iter().filter(|t| !t.is_pause()).map(|t| (t.start, t.end, t.text)).collect(); q.put_captions(&[Heard { end: q.duration, words }]) }; }
        true
    };
    let mut done = false;
    let r = c.edit(|q| done = put(q));
    // 열려 있는데 넣지 못했으면 그 까닭을 알린다. 저장된 파일에만 적으면 열려 있는 편집과 달라진다.
    let closed = if done || c.project().is_some_and(|p| p.screen_path == was.screen_path) { r?; None } else {
        let mut p = projects::load(c, &was.screen_path)?.0;
        put(&mut p);
        c.save(&p)?;
        Some(crate::state::name(&p))
    };
    let said = if captions { format!("자막 {made}개를 만들었습니다") } else { format!("대본을 만들었습니다 (단어 {}개)", heard.iter().map(|h| h.words.len()).sum::<usize>()) };
    Ok(match closed { Some(n) => format!("{said}. 그 사이에 닫은 '{n}'에 넣어 두었습니다"), None if same => said, None => format!("{said}. 그 사이에 바뀐 영상에 맞춰 넣었습니다") })
}

fn generate(c: &Arc<Core>, who: Who, name: &str, a: &Value) -> Res<String> {
    let mut o = a.as_object().cloned().unwrap_or_default();
    o.retain(|_, v| !v.is_null());
    let (kind, text) = match name { "create_motion" => ("motion", "text"), "generate_image" => ("image", "prompt"), "generate_video" => ("video", "prompt"), "generate_voice" => ("voice", "text"), "generate_sound_effect" => ("sfx", "sound"), _ => ("music", "mood") };
    if let Some(t) = o.remove(text) { o.insert("prompt".into(), t); }
    if let Some(t) = o.remove("at") { o.insert("start".into(), t); }
    o.insert("kind".into(), json!(kind));
    let id = make::start(c, who, serde_json::from_value(Value::Object(o)).map_err(|e| format!("값이 올바르지 않습니다: {e}"))?)?;
    Ok(format!("만들기를 시작했습니다. wait_job으로 기다리세요. 작업 번호: {id}"))
}

/// 뒤에서 내보낸다. 같은 이름이 있으면 번호를 붙여 예전 결과를 지우지 않는다. to는 다 되면 영상을 보낼 메신저 방.
/// 시작한 뒤에는 멈출 수 없다(엔진에 멈추는 길이 없다).
/// 완성된 영상을 둘 자리. 예전에 만들다 만 것이 남아 있으면 치운다. 10분 안에 바뀐 것은 함께 켜 둔 다른 DuoCut이 쓰는 중일 수 있고, 열리는 것은 이름만 붙이지 못한 완성본이라(settle) 둔다.
fn export_path(c: &Core, name: &str, tail: &str) -> Res<String> {
    let dir = &c.exports();
    std::fs::create_dir_all(dir).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    for f in entries(dir).1.iter().filter(|f| file_name(&f.path().to_string_lossy()).ends_with(".만드는중.mp4")) {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 600);
        if old && c.engine.probe(&f.path().to_string_lossy()).is_err() { let _ = std::fs::remove_file(f.path()); }
    }
    let base: String = name.chars().map(|c| if r#"/\:*?"<>|"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    Ok((1..).map(|n| dir.join(if n == 1 { format!("{base}{tail}.mp4") } else { format!("{base}{tail}{n}.mp4") })).find(|f| !f.exists() && !f.with_extension("만드는중.mp4").exists()).unwrap().to_string_lossy().to_string())
}
/// 다 만든 영상에 제 이름을 붙이고 그 자리를 준다. 백신이나 동기화 프로그램이 쥐고 있거나 네트워크 폴더가 받아 주지 않아 이름을 바꾸지 못하면 베낀다.
/// 베끼지도 못했으면(디스크가 가득 찼을 때) 임시 이름의 것이라도 준다. 그것은 다음에 내보낼 때 지우지 않는다(export_path).
pub fn settle(c: &Core, part: String, file: String) -> String {
    if std::fs::rename(&part, &file).is_ok() { return file; }
    if std::path::Path::new(&file).exists() { return part; }   // 내보내는 사이에 같은 이름으로 생긴 남의 파일은 건드리지 않는다
    let half = |f: &str| lock(&c.export).part = Some(f.into());   // 이때 앱이 꺼지면 지울 것. 다 베끼기 전에는 베끼던 것, 다 베낀 뒤에는 임시 이름의 것이다
    half(&file);
    match std::fs::copy(&part, &file) {
        Ok(_) => { half(&part); let _ = std::fs::remove_file(&part); file }
        Err(e) => { let _ = std::fs::remove_file(&file); log(&format!("내보낸 영상에 이름을 붙이지 못했습니다: {e}")); part }
    }
}
pub fn export(c: &Arc<Core>, to: Option<crate::remote::Room>) -> Res<String> {
    let p = c.need()?;
    let was = {
        let mut e = lock(&c.export);
        if e.progress.is_some() { return Err(crate::remote::already(c, to.as_ref(), e.to.as_ref())); }
        std::mem::replace(&mut *e, Export { progress: Some(0.0), to: to.clone(), ..Default::default() })
    };
    // 폴더를 만지는 동안에는 자물쇠를 쥐지 않는다. 끊긴 네트워크 드라이브에서는 오래 걸려서, 그동안 창도 닫히지 않는다.
    let path = export_path(c, &name(&p), &c.tail()).inspect_err(|_| *lock(&c.export) = was)?;
    let (c, file) = (c.clone(), path.clone());
    std::thread::spawn(move || {
        let start = Instant::now();
        let r = write_out(&c, &p, file);
        *lock(&c.export) = Export { last: r.clone().ok(), error: r.clone().err(), seconds: start.elapsed().as_secs_f64(), ..Default::default() };
        c.changed();
        crate::remote::exported(&c, to, r);
    });
    Ok(format!("내보내기를 시작했습니다: {path}"))
}
/// 편집 하나를 file로 쓴다. 다 될 때까지는 다른 이름으로 둔다. 도중에 앱이 꺼지면 열리지 않는 파일이 완성본처럼 남는다.
fn write_out(c: &Arc<Core>, p: &Project, file: String) -> Res<String> {
    let _awake = crate::awake::Awake::hold();
    let part = std::path::Path::new(&file).with_extension("만드는중.mp4").to_string_lossy().to_string();
    lock(&c.export).part = Some(part.clone());
    match c.engine.export(p, &part, &|v| { lock(&c.export).progress = Some(v); (c.emit)("export", json!(v)); }) {
        Ok(_) => Ok(settle(c, part, file)),
        Err(e) => { let _ = std::fs::remove_file(&part); log(&format!("내보내기 실패: {e}")); Err(e) }
    }
}
/// 촬영을 마친 뒤 만들어 두는 영상 하나를 내보내고 끝날 때까지 기다린다. 다른 내보내기가 돌고 있으면 그것이 끝난 뒤에 한다(한 번에 하나만 내보낸다).
/// 결과는 보통의 내보내기처럼 화면에 알린다. 안 된 것은 까닭 앞에 그 영상의 이름(label)을 적는다.
pub fn export_wait(c: &Arc<Core>, p: Res<Project>, base: &str, label: &str) -> Res<String> {
    loop {
        { let mut e = lock(&c.export); if e.progress.is_none() { *e = Export { progress: Some(0.0), label: Some(label.into()), ..Default::default() }; break; } }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    c.changed();
    let start = Instant::now();
    let r = p.and_then(|p| write_out(c, &p, export_path(c, base, "")?));
    *lock(&c.export) = Export { last: r.clone().ok(), error: r.clone().err().map(|e| format!("{label}: {}", crate::lang::told(&e))), seconds: start.elapsed().as_secs_f64(), ..Default::default() };
    c.changed();
    r
}

/// 이 컴퓨터의 보통 경로처럼 생겼는지 글자만 본다. 윈도우는 다른 컴퓨터를 가리키는 모양(\\서버, //서버, /\서버, \??\…)을 들여다보기만 해도 로그인 정보를 그 서버에 보낸다.
fn local(f: &str, windows: bool) -> bool {
    let (b, sep) = (f.as_bytes(), |b: Option<&u8>| matches!(b, Some(b'/' | b'\\')));
    !(sep(b.first()) && sep(b.get(1))) && (!windows || b.first().is_some_and(u8::is_ascii_alphabetic) && b.get(1) == Some(&b':') && sep(b.get(2)))
}
/// f가 dir에서 deep겹 안에 있는지 글자만 본다. ..이 들어 있으면 아닌 것으로 친다.
fn within(f: &str, dir: &str, deep: usize, windows: bool) -> bool {
    let parts = |s: &str| s.split(|c| c == '/' || windows && c == '\\').filter(|p| !p.is_empty()).map(|p| if windows { p.to_lowercase() } else { p.into() }).collect::<Vec<String>>();
    let (f, dir) = (parts(f), parts(dir));
    f.starts_with(&dir) && f.len() > dir.len() && f.len() <= dir.len() + deep && !f.iter().any(|p| p == "." || p == "..")
}
/// 윈도우가 푼 경로의 앞에 붙는 표시를 뺀 것. 사람에게 보일 때만 쓴다.
fn shown(real: &str) -> String { match real.strip_prefix(r"\\?\UNC\") { Some(s) => format!(r"\\{s}"), None => real.strip_prefix(r"\\?\").unwrap_or(real).into() } }

/// AI가 고른 파일을 쓰기 전에 본다. 앱이 보여 주는 녹화와 보관함의 파일, 지금까지 편집에 쓴 파일은 그냥 쓰고 그 밖의 것은 사용자에게 묻는다.
/// AI는 영상의 대본이나 웹의 글에 속을 수 있어서, 고른 파일이 사용자가 바란 것이라고 믿지 않는다.
fn guard(c: &Core, who: Who, name: &str, a: &Value) -> Res<()> {
    let mut files: Vec<String> = ["path", "face", "screen", "imagePath", "introPath", "outroPath", "musicPath"].iter().filter_map(|k| a[*k].as_str()).map(Into::into).collect();
    if name == "open_project" { files.extend(a["id"].as_str().filter(|i| !i.starts_with("project-")).map(Into::into)); }
    if name == "import_media" { files.extend(a["source"].as_str().map(str::trim).filter(|s| !["data:", "http://", "https://"].iter().any(|h| s.starts_with(h))).map(connect::full)); }
    // 폴더와, 그 아래 몇 겹까지인지. 녹화는 앱의 목록처럼 바로 아래 폴더까지만 본다(기본 폴더가 동영상 폴더 전체다).
    let (win, ours) = (cfg!(windows), [(c.recordings(), 2), (c.assets(), 1), (c.data.join("blank"), 1), (c.data.join("kept"), 1)]);
    let mut seen = vec![];
    for f in files.iter().filter(|f| !f.is_empty()) {
        let used = || c.project().is_some_and(|p| projects::used(&p).contains(f)) || projects::uses(c, f);
        // 녹화 폴더를 네트워크 드라이브로 정했으면 그 안의 것은 괜찮다. 앱이 이미 들여다보는 곳이다.
        if !local(f, win) && !ours.iter().any(|(d, n)| within(f, &d.to_string_lossy(), *n, win)) && !used() { return Err("이 컴퓨터에 있는 파일의 경로를 처음부터 모두 적어 주세요. 네트워크 주소의 파일은 먼저 이 컴퓨터의 폴더로 복사해야 쓸 수 있습니다".into()); }
        let Ok(real) = std::fs::canonicalize(f) else {   // 바로 가기와 ..을 풀어 진짜 자리로 본다
            // 처음 연 녹화가 없어졌어도 저장된 편집은 열 수 있다. 정말 열 수 있는지는 여는 쪽(state.rs의 find)이 본다.
            if name == "open_project" && projects::saved(c).contains_key(&key_of(f)) { continue; }
            return Err(format!("파일이 없습니다: {f}"));
        };
        seen.push((f, real.clone()));
        let shot = std::fs::canonicalize(c.data.join("snapshot.jpg")).is_ok_and(|s| s == real);
        if shot && !["import_media", "generate_video"].contains(&name) { return Err("장면 그림은 다음에 볼 때 바뀝니다. import_media로 보관함에 넣어 쓰세요".into()); }
        let text = real.to_string_lossy();
        if ours.iter().any(|(d, n)| std::fs::canonicalize(d).is_ok_and(|d| within(&text, &d.to_string_lossy(), *n, win))) || shot || used() { continue; }
        let keep = Keep { kind: format!("file:{}", real.parent().unwrap_or(&real).display()), amount: 0.0, covers: "'앱을 끌 때까지 허용'을 누르면 같은 폴더의 다른 파일도 묻지 않고 씁니다.".into() };
        asks::permit(c, who, Some(keep), &format!("{} 녹화 목록과 보관함에 없는 파일을 쓰려고 합니다", who.subject()), &shown(&text), "사용자가 이 파일을 쓰는 것을 허락하지 않았거나 5분 안에 답이 없었습니다")?;
    }
    // 묻는 동안 바로 가기를 다른 곳으로 돌려놓으면, 보여 준 것과 다른 파일을 열게 된다. 뒤의 파일을 묻는 동안 앞의 것이 바뀔 수도 있어서 다 묻고 나서 본다.
    if seen.iter().any(|(f, real)| std::fs::canonicalize(f).ok().as_ref() != Some(real)) { return Err("묻는 사이에 그 자리의 파일이 바뀌어서 쓰지 않았습니다".into()); }
    Ok(())
}

/// 다른 편집이 열려 있어도 AI가 할 수 있는 일. 무엇이 열렸는지 보고, 스스로 다른 것을 열 수는 있다.
const FREE: [&str; 10] = ["make_ranking", "get_state", "list_recordings", "list_projects", "list_assets", "wait_job", GATE, "open_recording", "open_project", "new_project"];

/// 열린 편집에 대해 아무것도 알려 주지 않는 것
const NEWS: [&str; 5] = ["list_recordings", "list_projects", "list_assets", "wait_job", GATE];

/// AI에게 주는 답. 바꾼 뒤에는 짧은 최신 상태를, 장면은 그림을 함께 준다.
pub fn answer(c: &Arc<Core>, who: Who, name: &str, a: &Value) -> ToolOut {
    // 화면에서만 쓰는 일은 AI가 부를 수 없다.
    if !list().iter().any(|t| t.name == name) { return ToolOut { text: format!("모르는 도구입니다: {name}"), error: true, image: None }; }
    let turn = talk::turn();
    let here = || c.project().map(|p| p.screen_path);
    let mine = || {
        talk::going()?;
        // 바깥 AI는 언제 다시 올지 모른다. 그 사이에 사용자가 다른 편집을 열었으면, 앞의 것을 보고 정한 시간과 번호로 고치지 못하게 한다.
        if who == Who::Outside && !FREE.contains(&name) && lock(&c.seen).as_ref().is_some_and(|s| *s != here()) { return Err("사용자가 그 사이에 다른 편집을 열었습니다. get_state로 다시 본 다음, 이 편집을 고쳐도 되는지 사용자에게 물어보세요".into()); }
        turn.as_ref().filter(|_| !FREE.contains(&name)).map_or(Ok(()), |t| t.fits(c.project().as_ref()))
    };
    // 묻는 동안 멈추거나 다른 편집을 열 수 있어서, 허락을 받은 뒤에 한 번 더 본다.
    let shut = || if who == Who::Outside && !READS.contains(&name) && lock(&c.prefs).look { Err("사용자가 바깥 프로그램에는 보기만 허락했습니다. 고치려면 사용자에게 DuoCut의 설정 > 바깥 AI에서 바꿔 달라고 하세요".to_string()) } else { Ok(()) };
    let r = shut().and_then(|_| mine()).and_then(|_| guard(c, who, name, a)).and_then(|_| mine()).and_then(|_| run(c, who, name, a));
    if who == Who::Outside && r.is_ok() && !NEWS.contains(&name) { *lock(&c.seen) = Some(here()); }
    match r {
        Err(e) => ToolOut { text: e, error: true, image: None },
        Ok(t) if name == "snapshot" => ToolOut { image: std::fs::read(&t).ok().map(|d| ("image/jpeg".into(), base64::prelude::BASE64_STANDARD.encode(d))), text: t, error: false },
        Ok(t) if READS.contains(&name) => ToolOut { text: t, ..Default::default() },
        Ok(t) => {
            if let (Some(turn), "undo" | "redo") = (&turn, name) { turn.mark(); }   // 나머지는 편집을 바꾸는 자리에서 적는다
            ToolOut { text: format!("{t}\n{}", tell::after(c, a)), ..Default::default() }
        }
    }
}

/// 앱의 도구를 누가 쓰는지. 앱 안의 AI면 어느 부탁으로 쓰는지도.
pub struct AppTools(pub Arc<Core>, pub Who, pub Option<Arc<talk::Turn>>);
impl Tools for AppTools {
    fn list(&self) -> Vec<ToolDef> { list().into_iter().filter(|t| t.name != GATE).collect() }
    fn call(&self, name: String, args: Value) -> Pin<Box<dyn Future<Output = ToolOut> + Send + '_>> {
        let (c, who, turn) = (self.0.clone(), self.1, self.2.clone());
        Box::pin(async move {
            // 도구는 다른 실에서 돌아서, 기다리던 쪽이 사라져도(멈추기, 끊긴 연결) 저절로 멈추지 않는다. 이 자리가 버려질 때 서는 깃발을 쥐여 보낸다.
            let gone = talk::Leave::default();
            let heed = talk::Heed { flags: vec![gone.0.clone()], turn, ai: false };
            tokio::task::spawn_blocking(move || talk::heeding(heed, || answer(&c, who, &name, &args))).await.unwrap_or_else(|e| ToolOut { text: format!("도구가 멈췄습니다: {e}"), error: true, image: None })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 다른_컴퓨터의_경로를_글자로_가린다() {
        for f in [r"\\host\s\a.mp4", "//host/s/a.mp4", r"\/host\s\a.mp4", r"/\host\s\a.mp4"] { assert!(!local(f, true) && !local(f, false), "{f}"); }
        for f in [r"\??\UNC\host\s\a.mp4", r"\??\C:\a.mp4", r"\\?\C:\a.mp4", r"\\.\pipe\x", "a.mp4", r"C:a.mp4", r"\a.mp4", "/a.mp4", "", "C:", "한:\\a"] { assert!(!local(f, true), "{f}"); }
        for f in [r"C:\a.mp4", "d:/영상/a.mp4"] { assert!(local(f, true), "{f}"); }
        assert!(local("/Users/a.mp4", false) && local("a.mp4", false));
        // 사용자가 정한 폴더는 네트워크 드라이브여도 된다.
        let nas = |f: &str| within(f, r"\\NAS\video\", 2, true);
        assert!(nas(r"\\NAS\video\a.mp4") && nas(r"\\nas\Video\3월\a.mp4") && nas("//NAS/video/a.mp4"));
        for f in [r"\\NAS\video\3월\1일\a.mp4", r"\\NAS\video", r"\\NAS\video2\a.mp4", r"\\NAS\video\..\secret\a.mp4", r"\\NAS@80\video\a.mp4", r"\\?\UNC\NAS\video\a.mp4", r"\\evil\NAS\video\a.mp4"] { assert!(!nas(f), "{f}"); }
        assert!(within("/a/b/c", "/a/b", 1, false) && !within("/a/B/c", "/a/b", 1, false) && !within(r"/a/b\c", "/a/b", 1, false));
        assert_eq!([shown(r"\\?\C:\a"), shown(r"\\?\UNC\NAS\a"), shown("/a")], [r"C:\a", r"\\NAS\a", "/a"]);
    }
}
