//! 편집 도구 모음. 화면의 단추, MCP로 붙은 바깥 AI, 앱 안의 AI가 모두 같은 도구를 쓴다.
use crate::{asks::{self, Keep, Who}, clips, connect, make, projects, social, state::*, talk, tell, voices};
use base64::Engine as _;
use duocut_ai::{ToolDef, ToolOut, Tools};
use duocut_core::{analysis, voice, model::{ACCENTS, CUTS, LOOKS}, captions::Heard, transcript::Picked, Effect, Kind, Layout, Place, Project, Proposal, Settings, Shape, Status};
use duocut_engine::Engine;
use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use std::{future::Future, path::Path, pin::Pin, sync::Arc, time::Instant};

/// 앱이 시작한 Claude Code가 바깥 도구를 쓰기 전에 부르는 문
pub const GATE: &str = "approve_tool";
/// 바꾼 뒤의 상태를 덧붙이지 않는 도구들.
pub const READS: [&str; 11] = ["get_state", "check_post", "get_chapters", "list_recordings", "list_projects", "list_assets", "get_transcript", "snapshot", "wait_job", GATE, "play"];

pub fn list() -> Vec<ToolDef> {
    let t = |name: &str, description: &str, props: Value, required: &[&str]| ToolDef { name: name.into(), description: description.into(), schema: json!({ "type": "object", "properties": props, "required": required }) };
    let (num, s) = (json!({ "type": "number" }), json!({ "type": "string" }));
    let layout = json!({ "type": "string", "enum": ["screenOnly", "pip", "faceFull"], "description": "screenOnly=화면만, pip=화면+작은 얼굴, faceFull=얼굴 크게" });
    let place = json!({ "type": "string", "enum": ["top", "center", "bottom", "topLeft", "topRight", "bottomLeft", "bottomRight"] });
    let effect = json!({ "type": "string", "enum": ["zoom", "mono", "vivid", "warm", "blur"], "description": "zoom=화면 확대, mono=흑백, vivid=선명, warm=따뜻하게, blur=흐리게" });
    let shape = json!({ "type": "string", "enum": ["wide", "square", "tall"], "description": "wide=16:9, square=1:1, tall=9:16" });
    let style = json!({ "type": "string", "enum": LOOKS, "description": "글자 모양. box=상자(어두운 판), plain=그림자, outline=외곽선, color=색 글자, bar=밝은 상자, neon=네온, karaoke=따라 칠하기, word=말하는 단어, pop=한 단어씩" });
    let (int, bool) = (json!({ "type": "integer" }), json!({ "type": "boolean" }));
    let put = json!({ "type": "string", "enum": ["layer", "clip", "none"], "description": "layer=타임라인 위에 얹기(기본), clip=본 영상으로 이어 붙이기(그림은 seconds초짜리 장면이 된다), none=보관함에만. clip은 다 된 차례로 맨 뒤에 붙으니, 장면을 여럿 만들 때는 wait_job으로 앞의 것이 끝난 것을 본 다음에 다음 것을 시작한다" });
    let color = json!({ "type": "string", "description": "#RRGGBB" });
    let reader = json!({ "type": "string", "enum": ["system", "gemini", "elevenlabs"] });
    let site = json!({ "type": "string", "enum": social::PLACES.iter().map(|p| p.id).collect::<Vec<_>>() });
    let ranges = json!({ "type": "array", "description": "[[처음 번호, 끝 번호], …] 끝 번호도 포함. 한 단어면 [5,5]", "items": { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 } });
    vec![
        t("get_state", "지금 열린 편집의 상태(길이, 설정, 영상들, 제안과 레이어, 재생 위치, 내보내기 진행)를 본다. project.proposals는 시간 차례이고, status가 없으면 적용된 것, origin이 없으면 직접 넣은 것이다. segments는 결과에 남는 구간 [시작, 끝, 결과 영상에서의 시작]. 긴 편집은 앞부분만 나오고 more에 남은 수가 적힌다. start, end(초)를 주면 그 사이만, kind를 주면 그 종류만 본다.",
            json!({ "start": num, "end": num, "kind": { "type": "string", "enum": ["sync", "cut", "layout", "caption", "text", "effect", "image", "sound"] } }), &[]),
        t("list_recordings", "녹화 폴더의 화면·얼굴 영상 짝을 새것부터 본다. find를 주면 이름에 그 글자가 든 것만.", json!({ "find": s }), &[]),
        t("open_recording", "녹화를 연다. 열려 있던 편집은 저장되어 있다. 하던 편집이 있으면 이어서 연다. face는 함께 찍은 얼굴 영상(생략하면 녹화 폴더에서 짝을 찾고, 빈 글자면 새로 붙이지 않는다. 하던 편집에 다른 얼굴을 주면 바꿔 붙인다).", json!({ "screen": s, "face": s }), &["screen"]),
        t("auto_improve", "자동으로 다듬는다: sync=두 영상 싱크, silence=말 없는 곳 자르기, layout=화면 구성 제안. 생략하면 전부.", json!({ "features": { "type": "array", "items": { "type": "string", "enum": ["sync", "silence", "layout"] } } }), &[]),
        t("make_transcript", "말소리를 글자로 바꿔 대본을 만든다.", json!({ "language": { "type": "string", "description": "예: ko-KR, en-US" } }), &[]),
        t("auto_captions", "자막을 만든다. 대본이 있으면 다시 듣지 않고 그 글(고친 단어도)로 만들고, 없으면 말소리를 듣고 대본도 함께 만든다. 전에 저절로 만든 자막은 바뀐다.", json!({ "language": s }), &[]),
        t("get_transcript", "대본을 본다. 줄마다 [시작 초] 번호:단어 순서로 나오고, 지운 단어는 ~번호:단어~, 말이 없는 곳은 (쉼 n초). 대본을 만든 뒤에 넣은 영상은 (받아쓰지 않은 영상 n초)로 나온다. 쉼이 아니며, 자막이나 대본을 다시 만들면 채워진다. start, end를 주면 그 구간만. 길면 끊어서 주고 이어 볼 시간을 적는다.", json!({ "start": num, "end": num }), &[]),
        t("cut_words", "대본의 단어를 지운다. 그 말이 나오는 영상도 함께 잘린다. 번호는 지운 뒤에도 바뀌지 않는다.", json!({ "ranges": ranges }), &["ranges"]),
        t("restore_words", "지운 단어를 영상과 함께 되살린다.", json!({ "ranges": ranges }), &["ranges"]),
        t("fix_word", "잘못 알아들은 단어의 글자를 고친다. 영상은 그대로다.", json!({ "index": { "type": "integer" }, "text": s }), &["index", "text"]),
        t("add_cut", "구간을 잘라낸다.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("set_layout", "구간의 화면 구성을 정한다. 자동 제안보다 우선한다.", json!({ "start": num, "end": num, "layout": layout }), &["start", "end", "layout"]),
        t("add_text", "글자를 넣는다. caption=아래 자막, title=큰 제목. *별표*로 감싼 말은 강조 색이 된다. 제목은 style이 없으면 그림자만 있는 흰 글자라 밝은 화면 위에서 잘 안 읽힌다.", json!({ "kind": { "type": "string", "enum": ["caption", "title"] }, "text": s, "start": num, "end": num, "place": place, "scale": num, "style": style }), &["text", "start", "end"]),
        t("update_layer", "자막·제목 같은 레이어 하나를 고친다. 준 값만 바뀐다. x,y는 화면 비율 0~1. fade는 나타나고 사라지는 데 걸리는 초(0~3, 0이면 바로 나타난다).", json!({ "id": s, "text": s, "start": num, "end": num, "place": place, "x": num, "y": num, "scale": num, "style": style, "volume": num, "fade": num, "effect": effect, "resetPosition": bool }), &["id"]),
        t("remove_proposal", "제안이나 레이어 하나를 지운다.", json!({ "id": s }), &["id"]),
        t("review_proposals", "제안을 승인하거나 거절하거나 대기로 되돌린다. ids를 생략하면 대기 중인 제안 전부.", json!({ "action": { "type": "string", "enum": ["accept", "reject", "pending"] }, "kind": { "type": "string", "enum": ["sync", "cut", "layout"] }, "ids": { "type": "array", "items": s } }), &["action"]),
        t("update_settings", "설정을 바꾼다. get_state의 project.settings에 있는 이름을 그대로 쓴다. 무음 관련 값(silenceMin, silencePad)을 바꾼 뒤에는 auto_improve를 다시 해야 반영된다.",
            json!({ "removeBackground": { "type": "boolean" }, "defaultLayout": layout, "fill": { "type": "number", "description": "화면과 모양이 다른 영상을 키워 넣는 정도. 0=다 보이게, 1=꽉 차게(넘치는 곳은 잘림)" }, "pipScale": num, "pipX": num, "pipY": num, "faceFlip": { "type": "boolean" }, "silenceMin": num, "silencePad": num, "keepActiveSilence": { "type": "boolean" },
                "pipLeft": bool, "silenceThresholdDB": { "type": "number", "description": "0이면 자동" }, "cutStyle": { "type": "string", "enum": CUTS }, "introPath": { "type": "string", "description": "앞에 붙일 영상. 빈 글자면 뺀다" }, "outroPath": { "type": "string", "description": "뒤에 붙일 영상. 빈 글자면 뺀다" },
                "captionSize": num, "captionPlace": place, "captionStyle": style, "captionAccent": { "type": "string", "enum": ACCENTS, "description": "강조 색" }, "micVolume": num, "systemVolume": num, "swapAudio": { "type": "boolean", "description": "화면 녹화의 소리 트랙 순서가 반대일 때(1번이 컴퓨터 소리, 2번이 마이크) true" }, "musicVolume": num, "musicDuck": { "type": "boolean", "description": "말하는 동안 배경 음악을 줄인다" }, "layoutTransition": num }), &[]),
        t("list_projects", "저장된 프로젝트 목록을 새것부터 본다. find를 주면 이름에 그 글자가 든 것만.", json!({ "find": s }), &[]),
        t("open_project", "저장된 프로젝트를 연다. list_projects의 id를 쓴다.", json!({ "id": s }), &["id"]),
        t("new_project", "빈 프로젝트를 만들어 연다. 녹화 없이 처음부터 만들 때 쓴다. 놓는 만큼 길이가 저절로 늘어난다.", json!({ "name": s, "shape": shape, "background": color }), &[]),
        t("set_project", "열린 프로젝트의 이름·모양·배경색을 바꾼다. shape의 original은 녹화의 원래 크기(4K까지).", json!({ "name": s, "shape": { "type": "string", "enum": ["wide", "square", "tall", "original"] }, "background": color }), &[]),
        t("add_blank", "단색 빈 화면을 끼워 넣는다. at을 생략하면 맨 뒤.", json!({ "seconds": num, "color": color, "at": num }), &["seconds"]),
        t("add_clip", "영상 파일을 이어 붙이거나 at 자리에 끼운다. face는 함께 찍은 얼굴 영상(생략하면 녹화 폴더에서 짝을 찾는다).", json!({ "path": s, "at": num, "face": s }), &["path"]),
        t("split_clip", "그 시간에서 영상을 나눈다.", json!({ "at": num }), &["at"]),
        t("move_clip", "영상의 순서를 바꾼다. 그 위의 자막·효과도 함께 움직인다. index는 옮긴 뒤의 차례(0부터).", json!({ "id": s, "index": int }), &["id", "index"]),
        t("remove_clip", "영상 하나를 뺀다. 그 위의 항목도 함께 빠진다.", json!({ "id": s }), &["id"]),
        t("duplicate_clip", "영상 하나를 바로 뒤에 복제한다.", json!({ "id": s }), &["id"]),
        t("replace_clip", "자리와 길이는 두고 영상 파일만 바꾼다.", json!({ "id": s, "path": s, "face": s }), &["id", "path"]),
        t("edit_clip", "영상 하나를 고친다. fileStart/fileEnd=파일 안에서 쓰는 구간(초), volume=0~2, faceOffset=얼굴 싱크(±10초).", json!({ "id": s, "fileStart": num, "fileEnd": num, "volume": num, "faceOffset": num }), &["id"]),
        t("copy_range", "구간을 복사해 pasteAt 자리에 끼워 넣는다.", json!({ "start": num, "end": num, "pasteAt": num }), &["start", "end", "pasteAt"]),
        t("move_range", "구간을 통째로 to 자리로 옮긴다.", json!({ "start": num, "end": num, "to": num }), &["start", "end", "to"]),
        t("delete_range", "구간을 타임라인에서 완전히 뺀다(뒤가 당겨진다). 되살릴 수 있게 자르려면 add_cut을 쓴다.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("add_effect", "구간에 효과를 건다. scale은 zoom의 배율(1.05~3).", json!({ "start": num, "end": num, "effect": effect, "scale": num }), &["start", "end", "effect"]),
        t("add_image", "그림이나 영상 파일을 화면 위에 얹는다. scale은 화면 높이에 대한 크기(0.05~1).", json!({ "start": num, "end": num, "path": s, "place": place, "scale": num }), &["start", "end", "path"]),
        t("add_sound", "소리 파일을 넣는다. at을 생략하면 재생 위치.", json!({ "path": s, "at": num, "volume": num }), &["path"]),
        t("set_music", "배경 음악을 정한다. path가 빈 글자면 뺀다. volume 0~1.", json!({ "path": s, "volume": num }), &[]),
        t("list_assets", "보관함에 있는 그림·영상·소리를 새것부터 본다. find를 주면 이름에 그 글자가 든 것만.", json!({ "find": s }), &[]),
        t("import_media", "주소(https), 파일 경로, data: 글을 보관함에 넣고 타임라인에 놓는다. 다른 도구가 만든 결과를 가져올 때 쓴다. 주소에서 받을 때는 사용자가 허락해야 한다.", json!({ "source": s, "name": s, "put": put, "at": num, "seconds": num, "scale": num }), &["source"]),
        t("set_sync_offset", "처음 연 녹화의 얼굴 싱크를 직접 맞춘다(±10초). 얼굴이 늦게 나오면 값을 키운다.", json!({ "seconds": num }), &["seconds"]),
        t("play", "미리보기를 재생하거나 멈춘다.", json!({ "playing": bool }), &["playing"]),
        t("create_motion", "움직이는 그래픽(무료)을 만든다. 틀: title=제목, lower=이름표, points=목록, number=숫자, outro=마무리. text의 줄마다 한 항목. 틀로 안 되면 code에 Remotion 컴포넌트(TSX)를 쓴다. export default 하나, import는 react와 remotion만(AbsoluteFill, Sequence, Series, Loop, Freeze, Easing, interpolate, interpolateColors, spring, random, useCurrentFrame, useVideoConfig 등). 그림은 태그·CSS·SVG·canvas로 직접 그린다. img·video·audio·iframe·script, Img·staticFile, url(http…), fetch, window·document, setTimeout은 쓸 수 없다. 글은 props.lines, 색은 props.accent로 받는다. 거절되면 오류가 말한 줄을 고쳐 다시 보낸다. code는 돌리기 전에 사용자가 허락해야 한다. 작업 번호가 나오면 wait_job으로 기다린다.",
            json!({ "template": { "type": "string", "enum": ["title", "lower", "points", "number", "outro"] }, "text": s, "code": s, "seconds": num, "transparent": { "type": "boolean", "description": "뒤가 비치게. 영상 위에 얹을 때 true. 윈도우에서는 안 된다" }, "accent": color, "put": put, "at": num }), &[]),
        t("generate_image", "이미지를 만든다(유료, 사용자 허락 필요. engine이면 내 컴퓨터의 모델). 사람이 읽을 글자는 되도록 그림에 넣지 않는다. 실제 있는 사람의 모습을 허락 없이 진짜처럼 만들지 않는다.",
            json!({ "prompt": s, "provider": { "type": "string", "enum": ["openai", "gemini"] }, "engine": s, "seconds": num, "shape": shape, "transparent": bool, "put": put, "at": num, "end": num, "scale": num, "place": place }), &["prompt"]),
        t("generate_video", "짧은 영상(3~15초)을 만든다(유료, 사용자 허락 필요). imagePath를 주면 그 그림에서 시작한다. 모양은 wide나 tall(직접 연결한 모델은 square도 된다). 실제 있는 사람의 모습을 허락 없이 진짜처럼 만들지 않는다.", json!({ "prompt": s, "seconds": num, "engine": s, "shape": shape, "imagePath": s, "put": put, "at": num, "scale": num }), &["prompt"]),
        t("generate_voice", "글을 읽어 음성을 만든다. provider system=무료(이 컴퓨터 목소리. 맥의 목소리는 개인적으로만 쓸 수 있고 공개하는 영상에는 못 쓴다), gemini와 elevenlabs=유료(공개하는 영상용. speed는 gemini에서 듣지 않는다). 생략하면 설정에서 고른 것.", json!({ "text": s, "at": num, "provider": { "type": "string", "enum": ["system", "gemini", "elevenlabs"] }, "engine": s, "voice": s, "speed": num, "tone": s, "volume": num, "put": put }), &["text"]),
        t("generate_sound_effect", "효과음을 넣는다. system(무료)은 whoosh, pop, click, ding, success, error, boom, riser, typing 가운데. elevenlabs(유료)는 설명으로.", json!({ "sound": s, "at": num, "provider": { "type": "string", "enum": ["system", "elevenlabs"] }, "engine": s, "seconds": num, "volume": num, "put": put }), &["sound"]),
        t("generate_music", "배경 음악을 만들어 깐다. system(무료)은 calm, bright, lofi, tense 가운데. elevenlabs(유료)는 설명으로. 설명에 가수·작곡가 이름, 노래·앨범 제목, 가사를 넣지 않는다.", json!({ "mood": s, "seconds": num, "provider": { "type": "string", "enum": ["system", "elevenlabs"] }, "engine": s, "volume": num, "put": put }), &["mood"]),
        t("voice_effect", "녹화나 소리 레이어의 목소리를 다듬거나 바꾼다(무료, 이 컴퓨터에서). denoise=잡음 줄이기, clear=또렷하게, even=크기를 고르게 맞추기, effect=목소리 효과(deep=낮게, high=높게, chipmunk=다람쥐, monster=괴물, robot=로봇, whisper=속삭임, phone=전화기, megaphone=확성기, echo=메아리, cave=동굴). 준 값이 그대로 전부가 된다. 아무것도 주지 않으면 원래 목소리로 돌아간다. id는 영상이나 소리 레이어(생략하면 모두). 다른 사람인 척 속이는 데 쓰지 않는다.", json!({ "id": s, "denoise": bool, "clear": bool, "even": bool, "effect": { "type": "string", "enum": voice::EFFECTS.map(|e| e.0) } }), &[]),
        t("captions_to_voice", "자막을 읽어 자막 자리마다 넣는다. 다음 자막보다 길면 조금 빨리 읽는다. mute면 원래 말소리를 끈다. 다시 부르면 전에 읽은 것을 바꾼다. provider와 목소리는 generate_voice와 같다. 생략하면 설정에서 고른 것.", json!({ "provider": reader, "engine": s, "voice": s, "speed": num, "tone": s, "mute": bool }), &[]),
        t("write_script", "나레이션 대본을 적어 둔다(읽지는 않는다). 줄마다 한 마디로 읽고, 빈 줄에서 조금 더 쉰다. 줄 앞에 [0:12]처럼 적으면 완성 영상의 그 시간에 읽는다. 지금 대본은 get_state의 script. 영상에 없는 내용을 지어내지 않는다.", json!({ "text": s }), &["text"]),
        t("narrate", "대본을 읽어 타임라인에 차례로 넣는다. text를 생략하면 적어 둔 대본. 시간을 적지 않은 줄은 at(생략하면 재생 위치)부터 이어 읽는다. 다시 부르면 전에 넣은 나레이션을 바꾸고, 고치지 않은 줄은 다시 만들지 않는다(돈도 들지 않는다). tone은 말투로 gemini만 듣는다(차분하고 또렷하게). provider와 목소리는 generate_voice와 같다. 사용자가 대본을 볼 수 있게, 시키지 않았으면 먼저 write_script로 적어 두고 묻는다.", json!({ "text": s, "at": num, "provider": reader, "engine": s, "voice": s, "speed": num, "tone": s, "mute": bool }), &[]),
        t("extract_sound", "영상의 말소리를 소리 파일로 꺼내 보관함에 넣는다.", json!({ "id": s }), &["id"]),
        t("check_post", "올리기 전에 그곳의 규칙(길이, 화면 모양, 글자 수, 해시태그)에 맞는지 본다. loudness면 마지막으로 내보낸 영상의 소리 크기도 잰다.", json!({ "place": site, "loudness": bool }), &["place"]),
        t("set_post", "올릴 때 쓸 제목, 설명, 해시태그를 적어 둔다. 준 것만 바뀐다. 올리지는 않는다. 영상에 없는 내용을 지어내지 않는다. 릴스와 틱톡은 제목 칸이 없다.", json!({ "place": site, "title": s, "text": s, "tags": { "type": "string", "description": "#말 #말 처럼 띄어 적는다" } }), &["place"]),
        t("get_chapters", "제목 레이어로 유튜브 설명에 넣을 챕터 글을 만든다.", json!({}), &[]),
        t("export_captions", "자막을 자막 파일(SRT)로 저장한다. 완성 영상의 시간에 맞는다.", json!({}), &[]),
        t("save_cover", "그 시간의 장면을 표지 그림(jpg)으로 저장한다.", json!({ "time": num }), &["time"]),
        t("make_short", "구간만 남긴 세로(9:16) 사본을 만들어 연다. 원래 편집은 그대로 있다. 쇼츠는 3분까지.", json!({ "start": num, "end": num }), &["start", "end"]),
        t("make_ranking", "영상 여러 개로 순위 쇼츠(TOP 5 같은 세로 영상)를 만들어 연다. 제목, 순위표, 순위 글자, 효과음이 함께 들어가고 모두 고칠 수 있는 레이어가 된다. items는 1위부터. start를 생략하면 소리가 가장 큰 곳을 고른다. again이면 지금 열린 순위 쇼츠를 고쳐 만든다(지금 값은 get_state의 project.rank). 이름이나 순위를 지어내지 말고, 모르면 묻는다.",
            json!({ "title": { "type": "string", "description": "맨 위에 내내 보이는 제목" }, "items": { "type": "array", "minItems": 2, "maxItems": 50, "items": { "type": "object", "properties": { "path": s, "name": s, "start": num, "seconds": num, "mute": bool }, "required": ["path", "name"] } },
                "countdown": { "type": "boolean", "description": "마지막 순위부터 보여 준다(기본 true)" }, "seconds": { "type": "number", "description": "영상마다 보여 줄 초(기본 8)" }, "list": { "type": "boolean", "description": "순위표를 내내 띄운다(기본 true, 10개까지)" },
                "sound": { "type": "string", "description": "넘어갈 때 낼 효과음: whoosh, pop, ding, boom 등. 빈 글자면 없음" }, "music": { "type": "string", "description": "calm, bright, lofi, tense나 소리 파일 경로. 빈 글자면 없음" }, "even": { "type": "boolean", "description": "영상마다 다른 소리 크기를 맞춘다(기본 true)" },
                "fill": { "type": "number", "description": "0=영상이 다 보이게(기본), 1=화면을 꽉 채우게" }, "accent": { "type": "string", "enum": ACCENTS }, "again": bool }), &["items"]),
        t("wait_job", "만들기 작업이 끝날 때까지 기다린다(한 번에 45초까지). 아직 running이면 다시 부른다.", json!({ "id": s }), &["id"]),
        t(GATE, "바깥 도구를 쓰기 전에 사용자의 허락을 받는다. 직접 부르지 않는다.", json!({ "tool_name": s, "input": { "type": "object" }, "tool_use_id": s }), &["tool_name"]),
        t("undo", "마지막 변경을 되돌린다.", json!({}), &[]),
        t("redo", "되돌린 것을 다시 한다.", json!({}), &[]),
        t("seek", "재생 위치를 옮긴다(타임라인 초).", json!({ "time": num }), &["time"]),
        t("snapshot", "그 시간의 완성 화면을 그림으로 본다(타임라인 초).", json!({ "time": num }), &["time"]),
        t("export", "완성 영상을 mp4로 내보낸다. 뒤에서 진행되며 get_state의 export로 확인한다. 사용자가 분명히 요청했을 때만 쓴다.", json!({}), &[]),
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
        "set_project" => { projects::set(c, opt(a, "name")?, opt(a, "shape")?, opt(a, "background")?)?; "프로젝트를 바꿨습니다".into() }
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
        "set_layout" => { let (s, e) = span(a, &c.need()?)?; let l: Layout = get(a, "layout")?; c.edit(|p| p.set_layout(s, e, l))?; "화면 구성을 바꿨습니다".into() }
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
            if q.kind.reviewable() && ["text", "place", "x", "y", "scale", "style", "fade"].iter().any(|k| !a[*k].is_null()) { return Err("글자나 그림에만 쓸 수 있는 값입니다".into()); }
            if q.kind == Kind::Sound && !a["fade"].is_null() { return Err("소리에는 쓸 수 없는 값입니다: fade".into()); }
            let (s0, e0) = (opt::<f64>(a, "start")?, opt::<f64>(a, "end")?);
            if s0.is_some() || e0.is_some() {
                q.start = s0.unwrap_or(q.start).max(0.0);
                q.end = e0.unwrap_or(q.end).max(q.start + 0.1);
                if !p.standalone() { q.end = q.end.min(p.duration); q.start = q.start.min((q.end - 0.1).max(0.0)); }
            }
            if let Some(x) = opt::<Effect>(a, "effect")? { q.effect = Some(x); if x != Effect::Zoom { q.scale = None; } else if q.scale.is_none() { q.scale = Some(1.3); } }
            if opt::<bool>(a, "resetPosition")? == Some(true) { q.x = None; q.y = None; }
            if let Some(x) = opt::<String>(a, "path")? { if !(is_image(&x) || is_video(&x) || is_sound(&x)) { return Err("쓸 수 없는 파일입니다".into()); } q.path = Some(x); }
            if let Some(x) = opt::<Place>(a, "place")? { q.place = Some(x); q.x = None; q.y = None; }
            if let Some(x) = look(a)? { q.style = Some(x).filter(|x| !x.is_empty()); }
            put_num(&mut q.x, a, "x", 0.0, 1.0)?; put_num(&mut q.y, a, "y", 0.0, 1.0)?; put_num(&mut q.scale, a, "scale", 0.05, 5.0)?; put_num(&mut q.volume, a, "volume", 0.0, 2.0)?; put_num(&mut q.fade, a, "fade", 0.0, 3.0)?;
            c.edit_grow(q.end, |p| if let Some(old) = p.proposals.iter_mut().find(|x| x.id == id) { *old = q })?;
            "고쳤습니다".into()
        }
        "remove_proposal" => { let id: String = get(a, "id")?; if c.edit(|p| p.proposals.retain(|q| q.id != id))? { "지웠습니다".into() } else { return Err("그런 항목이 없습니다".into()) } }
        "review_proposals" => {
            let st = match get::<String>(a, "action")?.as_str() { "accept" => Status::Accepted, "reject" => Status::Rejected, "pending" => Status::Pending, _ => return Err("action은 accept나 reject여야 합니다".into()) };
            let ids: Option<Vec<String>> = opt(a, "ids")?;
            let kind: Option<Kind> = opt(a, "kind")?;
            let mut n = 0;
            c.edit(|p| for q in p.proposals.iter_mut().filter(|q| q.kind.reviewable() && kind.is_none_or(|k| k == q.kind) && match &ids { Some(i) => i.contains(&q.id), None => q.status == Status::Pending }) { q.status = st; n += 1; })?;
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
fn export_path(c: &Core, name: &str) -> Res<String> {
    let dir = &c.exports();
    std::fs::create_dir_all(dir).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    for f in entries(dir).1.iter().filter(|f| file_name(&f.path().to_string_lossy()).ends_with(".만드는중.mp4")) {
        let old = f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 600);
        if old && c.engine.probe(&f.path().to_string_lossy()).is_err() { let _ = std::fs::remove_file(f.path()); }
    }
    let base: String = name.chars().map(|c| if r#"/\:*?"<>|"#.contains(c) || c.is_control() { '-' } else { c }).collect();
    let tail = c.tail();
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
    let path = export_path(c, &name(&p)).inspect_err(|_| *lock(&c.export) = was)?;
    let (c, file) = (c.clone(), path.clone());
    std::thread::spawn(move || {
        let start = Instant::now();
        let _awake = crate::awake::Awake::hold();
        // 다 될 때까지는 다른 이름으로 둔다. 도중에 앱이 꺼지면 열리지 않는 파일이 완성본처럼 남는다.
        let part = std::path::Path::new(&file).with_extension("만드는중.mp4").to_string_lossy().to_string();
        lock(&c.export).part = Some(part.clone());
        let r = match c.engine.export(&p, &part, &|v| { lock(&c.export).progress = Some(v); (c.emit)("export", json!(v)); }) {
            Ok(_) => Ok(settle(&c, part, file)),
            Err(e) => { let _ = std::fs::remove_file(&part); log(&format!("내보내기 실패: {e}")); Err(e) }
        };
        *lock(&c.export) = Export { last: r.clone().ok(), error: r.clone().err(), seconds: start.elapsed().as_secs_f64(), ..Default::default() };
        c.changed();
        crate::remote::exported(&c, to, r);
    });
    Ok(format!("내보내기를 시작했습니다: {path}"))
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
