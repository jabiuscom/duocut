use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout { ScreenOnly, Pip, FaceFull }
impl Layout {
    pub fn label(self) -> &'static str {
        match self { Layout::ScreenOnly => "화면만", Layout::Pip => "화면+얼굴", Layout::FaceFull => "얼굴 크게" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
/// Speed는 그 구간을 빠르게(또는 느리게) 돌린다. 빠르기는 scale이고, volume이 0이면 그동안 영상의 소리를 끈다.
pub enum Kind { Sync, Cut, Layout, Caption, Text, Effect, Image, Sound, Speed }
impl Kind {
    /// 검토 목록에 나오는 종류. 나머지는 타임라인 레이어다.
    pub fn reviewable(self) -> bool { matches!(self, Kind::Sync | Kind::Cut | Kind::Layout) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effect { Zoom, Mono, Vivid, Warm, Blur }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place { Top, Center, Bottom, TopLeft, TopRight, BottomLeft, BottomRight }
impl Place {
    /// 여러 줄인 글자를 어느 쪽에 맞춰 쓰나: -1 왼쪽, 0 가운데, 1 오른쪽
    pub fn side(self) -> i32 { match self { Place::TopLeft | Place::BottomLeft => -1, Place::TopRight | Place::BottomRight => 1, _ => 0 } }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status { #[default] Pending, Accepted, Rejected }

/// 모든 편집은 "제안" 하나로 표현한다. 시간은 타임라인 초(잘라내기 전).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    pub kind: Kind,
    pub status: Status,
    pub origin: String,
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub offset: Option<f64>,
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub effect: Option<Effect>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub trim: Option<f64>,
    /// 레이어가 나타나고 사라지는 데 걸리는 초. 없으면 종류마다 정해 둔 값을 쓰고, 0이면 바로 나타난다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fade: Option<f64>,
    /// 다듬거나 바꾼 목소리. 원래 파일은 그대로 두고 이것을 대신 낸다. 파일이 없으면 원래 소리가 난다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub voice: Option<Voiced>,
    /// 화면 구성에서 보여 줄 카메라. 없으면 0번(얼굴 영상)이다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cam: Option<usize>,
}
impl Proposal {
    pub fn new(kind: Kind, start: f64, end: f64) -> Self {
        Proposal { id: new_id(), kind, status: Status::Pending, origin: "auto".into(), start, end, layout: None, offset: None, note: String::new(),
            text: None, effect: None, path: None, place: None, scale: None, style: None, x: None, y: None, volume: None, trim: None, fade: None, voice: None, cam: None }
    }
    pub fn manual(kind: Kind, start: f64, end: f64) -> Self {
        Proposal { status: Status::Accepted, origin: "manual".into(), ..Self::new(kind, start, end) }
    }
    pub fn note(mut self, n: impl Into<String>) -> Self { self.note = n.into(); self }
    /// 소리 레이어에서 실제로 낼 파일
    pub fn sound(&self) -> Option<&String> { self.voice.as_ref().map(|v| &v.path).filter(|f| std::path::Path::new(f).is_file()).or(self.path.as_ref()) }
    /// 말하는 소리인가. 앱이 만들거나 녹음한 음성은 이름으로 안다.
    pub fn speaks(&self) -> bool { self.kind == Kind::Sound && (self.voice.is_some() || self.path.as_deref().and_then(|p| p.rsplit(['/', '\\']).next()).is_some_and(|n| ["음성_", "녹음_", "Voice_", "Recording_"].iter().any(|k| n.starts_with(k)))) }
    /// 거절된 것만 결과에서 빠진다.
    pub fn active(&self) -> bool { self.status != Status::Rejected }
}

/// 다듬거나 바꾼 목소리: 만들어 둔 파일(시간은 원래 파일과 같다)과 그렇게 만든 방법. track은 원래 파일에서 몇 번째 소리 트랙이었는지다.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Voiced { pub path: String, pub track: usize, pub denoise: bool, pub clear: bool, pub even: bool, #[serde(skip_serializing_if = "Option::is_none")] pub effect: Option<String> }

/// 올릴 곳마다 적어 둔 글
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Post { pub title: String, pub text: String, pub tags: String }

/// 이름으로 고르는 값들. 두 엔진과 화면이 같은 이름을 쓴다. 엔진은 모르는 이름을 기본 모양으로 그리므로, 받을 때 걸러야 한다.
pub const LOOKS: [&str; 9] = ["box", "plain", "outline", "color", "bar", "neon", "karaoke", "word", "pop"];
pub const ACCENTS: [&str; 6] = ["yellow", "teal", "pink", "green", "orange", "white"];
pub const CUTS: [&str; 3] = ["none", "fade", "punch"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub remove_background: bool,
    pub silence_min: f64,
    pub silence_pad: f64,
    #[serde(rename = "silenceThresholdDB", skip_serializing_if = "Option::is_none")] pub silence_threshold_db: Option<f64>,
    pub default_layout: Layout,
    pub pip_scale: f64,
    pub pip_left: bool,
    pub face_flip: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub pip_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub pip_y: Option<f64>,
    pub layout_transition: f64,
    pub cut_style: String,
    pub caption_size: f64,
    pub caption_box: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub caption_style: Option<String>,
    pub caption_accent: String,
    pub caption_place: Place,
    #[serde(skip_serializing_if = "Option::is_none")] pub music_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub intro_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub outro_path: Option<String>,
    pub music_volume: f64,
    pub mic_volume: f64,
    pub keep_active_silence: bool,
    pub system_volume: f64,
    /// 화면 영상의 2번 소리 트랙이 말소리인가. 보통은 1번이 말소리(마이크), 2번부터가 컴퓨터 소리다.
    pub swap_audio: bool,
    /// 말하는 동안 배경 음악을 줄인다.
    pub music_duck: bool,
    /// 화면과 모양이 다른 영상을 얼마나 키워 넣나. 0이면 다 보이게(빈 곳은 흐린 화면), 1이면 꽉 차게(넘치는 곳은 잘림)
    pub fill: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { remove_background: true, silence_min: 1.0, silence_pad: 0.2, silence_threshold_db: None, default_layout: Layout::Pip, pip_scale: 0.36,
            pip_left: false, face_flip: false, pip_x: None, pip_y: None, layout_transition: 0.35, cut_style: "none".into(), caption_size: 1.0, caption_box: true,
            caption_style: None, caption_accent: "yellow".into(), caption_place: Place::Bottom, music_path: None, intro_path: None, outro_path: None,
            music_volume: 0.15, mic_volume: 1.0, keep_active_silence: true, system_volume: 1.0, swap_audio: false, music_duck: false, fill: 0.0 }
    }
}
impl Settings {
    /// 소리 트랙이 count개인 영상에서 말소리가 몇 번째(0부터)인가. 트랙이 하나뿐이면 바꿀 것이 없어서 그것이 말소리다.
    pub fn voice_track(&self, count: usize) -> usize { (self.swap_audio && count > 1) as usize }
}

/// 이어 붙인 영상 하나. start~end는 파일 안에서 쓰는 구간.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub face: Option<String>,
    pub start: f64,
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub offset: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub volume: Option<f64>,
    /// 다듬거나 바꾼 목소리. 원래 파일은 그대로 두고 이것을 대신 낸다. 파일이 없으면 원래 소리가 난다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub voice: Option<Voiced>,
    /// 함께 찍은 다른 카메라들. 얼굴 영상이 0번 카메라고 cams[i]가 i+1번이다.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub cams: Vec<Cam>,
}
impl Clip {
    pub fn length(&self) -> f64 { (self.end - self.start).max(0.0) }
    /// n번 카메라의 파일
    pub fn cam_path(&self, n: usize) -> Option<&str> { if n == 0 { self.face.as_deref() } else { self.cams.get(n - 1).map(|c| c.path.as_str()) } }
    /// 얼굴로 쓰는 카메라. 얼굴 영상이 없으면 첫 카메라다.
    pub fn first_cam(&self) -> Option<usize> { if self.face.is_some() { Some(0) } else if self.cams.is_empty() { None } else { Some(1) } }
}

/// 함께 찍은 카메라 하나. offset은 카메라 시간 − 화면 시간(얼굴의 싱크와 같은 뜻)이고, name은 화면에 보이는 이름이다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cam { pub path: String, #[serde(default)] pub offset: f64, #[serde(default, skip_serializing_if = "Option::is_none")] pub name: Option<String> }
/// 영상 하나에 붙일 수 있는 카메라의 수(얼굴 영상은 빼고)
pub const CAMS: usize = 8;

/// 인식한 낱말. s~e는 그 파일 안의 시간.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spoken { pub s: f64, pub e: f64, pub t: String }
impl Spoken { pub fn mid(&self) -> f64 { (self.s + self.e) / 2.0 } }

/// 자르기와 구성을 반영한 최종 조각.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start: f64, pub end: f64, pub layout: Layout, pub out_start: f64,
    pub after_cut: bool, pub before_cut: bool, pub clip: usize, pub run: usize,
    /// 이 조각을 돌리는 빠르기(1이 원래대로)와, 그동안 영상의 소리를 끄는지
    pub speed: f64, pub mute: bool,
    /// 얼굴 자리에 보여 줄 카메라
    pub cam: usize,
}
impl Segment {
    /// 결과 영상에서의 길이와 끝나는 자리
    pub fn out_len(&self) -> f64 { (self.end - self.start) / self.speed }
    pub fn out_end(&self) -> f64 { self.out_start + self.out_len() }
}
/// 구간을 돌릴 수 있는 빠르기. 맥 엔진(Model.swift)과 같다.
pub const SPEED: (f64, f64) = (0.25, 8.0);

/// 영상을 옮기고 나눌 때 쓰는 조각.
#[derive(Clone, Debug)]
pub struct Piece { pub clip: Clip, pub base: Option<f64>, pub lo: f64, pub hi: f64 }
impl Piece { fn mid(&self) -> f64 { (self.lo + self.hi) / 2.0 } }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub screen_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub face_path: Option<String>,
    pub duration: f64,
    pub face_duration: f64,
    pub settings: Settings,
    pub proposals: Vec<Proposal>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub clips: Option<Vec<Clip>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub canvas: Option<Vec<i64>>,
    /// 고른 해상도(짧은 쪽): 1080이나 2160. 없으면 정해 둔 모양이나 원본의 크기 그대로다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub quality: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub words: Option<BTreeMap<String, Vec<Spoken>>>,
    /// 처음 연 녹화 파일의 길이. 영상을 잘라 낸 뒤에는 편집만 보고 알 수 없어서, 이름이 같은 다른 녹화와 가리려고 적어 둔다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub screen_duration: Option<f64>,
    /// 파일마다 말하는 구간(그 파일 안의 시간). 음악을 줄일 자리를 정하는 데 쓴다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub speech: Option<BTreeMap<String, Vec<(f64, f64)>>>,
    /// 나레이션 대본. 줄마다 한 번에 읽는다
    #[serde(default, skip_serializing_if = "Option::is_none")] pub script: Option<String>,
    /// 올릴 곳(youtube, shorts …)마다 적어 둔 글
    #[serde(default, skip_serializing_if = "Option::is_none")] pub post: Option<BTreeMap<String, Post>>,
    /// 순위 쇼츠를 만든 방법. 다시 고쳐 만들 때 쓴다
    #[serde(default, skip_serializing_if = "Option::is_none")] pub rank: Option<crate::rank::Rank>,
}

/// 고를 수 있는 해상도(짧은 쪽)
pub const QUALITY: [i64; 2] = [1080, 2160];
const STANDALONE: &str = "project-";
/// 다룰 수 있는 가장 긴 시간(초). 하루보다 긴 영상은 없다고 본다.
pub const DAY: f64 = 86400.0;

impl Project {
    pub fn new(screen: &str, face: Option<&str>, duration: f64, face_duration: f64) -> Self {
        Project { screen_path: screen.into(), face_path: face.map(Into::into), duration, face_duration, settings: Settings::default(), proposals: vec![],
            clips: None, title: None, canvas: None, quality: None, background: None, words: None, screen_duration: None, speech: None, script: None, post: None, rank: None }
    }

    /// 하나가 깨졌다고 편집 전체를 버리지 않게, 항목마다 따로 읽는다.
    pub fn load(data: &[u8]) -> Option<Project> {
        let mut v: Value = serde_json::from_slice(data).ok()?;
        let o = v.as_object_mut()?;
        fn each<T: serde::de::DeserializeOwned>(v: Option<Value>) -> Vec<T> {
            match v { Some(Value::Array(a)) => a.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect(), _ => vec![] }
        }
        let settings = o.remove("settings").and_then(|s| serde_json::from_value(s).ok()).unwrap_or_default();
        let proposals: Vec<Proposal> = each(o.remove("proposals"));
        let clips: Vec<Clip> = each(o.remove("clips"));
        let words = o.remove("words").and_then(|w| w.as_object().map(|m| {
            m.iter().filter_map(|(k, v)| serde_json::from_value(v.clone()).ok().map(|x| (k.clone(), x))).collect::<BTreeMap<_, _>>()
        }));
        let s = |k: &str| o.get(k).and_then(Value::as_str).map(String::from);
        let canvas = o.get("canvas").and_then(|c| serde_json::from_value::<Vec<i64>>(c.clone()).ok()).filter(|c| c.len() == 2 && c.iter().all(|x| (64..=8192).contains(x)));
        let duration = o.get("duration").and_then(Value::as_f64);
        let mut p = Project {
            screen_path: s("screenPath")?, face_path: s("facePath"), duration: duration.unwrap_or(0.0),
            face_duration: o.get("faceDuration").and_then(Value::as_f64).unwrap_or(0.0),
            settings, proposals, clips: Some(clips), title: s("title"), canvas, quality: o.get("quality").and_then(Value::as_i64).filter(|q| QUALITY.contains(q)), background: s("background"), words,
            screen_duration: o.get("screenDuration").and_then(Value::as_f64).map(|x| x.clamp(0.0, DAY)),
            speech: o.get("speech").and_then(|x| serde_json::from_value(x.clone()).ok()), script: o.get("script").and_then(|x| x.as_str()).map(String::from), post: o.get("post").and_then(|x| serde_json::from_value(x.clone()).ok()),
            rank: o.get("rank").and_then(|x| serde_json::from_value(x.clone()).ok()),
        };
        p.tidy();
        // 영상이 있으면 길이는 다시 셀 수 있다. 없으면 적힌 길이 말고는 알 길이 없다.
        if p.clips.is_none() && duration.is_none() { return None; }
        Some(p)
    }

    /// 손으로 고쳤거나 깨진 파일의 말이 안 되는 숫자를 바로잡는다. 그대로 두면 뒤에서 메모리를 다 쓰거나 음수 자리를 읽다가 앱이 죽는다.
    /// 앱에서 고를 수 있는 값은 모두 이 범위 안이라서 정상 파일은 하나도 바뀌지 않는다.
    fn tidy(&mut self) {
        fn fit(x: &mut f64, lo: f64, hi: f64) { *x = x.clamp(lo, hi); }
        fn opt(x: &mut Option<f64>, lo: f64, hi: f64) { if let Some(x) = x { fit(x, lo, hi); } }
        let mut t = 0.0;
        let mut clips = self.clips.take().unwrap_or_default();
        clips.retain_mut(|c| {
            fit(&mut c.start, 0.0, DAY); fit(&mut c.end, 0.0, DAY);
            c.end = c.end.min(c.start + (DAY - t).max(0.0));   // 다 이어도 하루를 넘지 않게
            opt(&mut c.offset, -DAY, DAY); opt(&mut c.volume, 0.0, 2.0);
            c.cams.truncate(CAMS);
            for k in &mut c.cams { fit(&mut k.offset, -DAY, DAY); }
            t += c.length();
            c.start < c.end
        });
        // 영상이 없는 새 프로젝트에 길이만 적혀 있으면, 없는 영상을 찾다가 죽는다.
        if self.standalone() { self.duration = 0.0; }
        if clips.is_empty() { fit(&mut self.duration, 0.0, DAY); } else { self.duration = clips.iter().map(Clip::length).sum(); self.clips = Some(clips); }
        fit(&mut self.face_duration, 0.0, DAY);
        self.proposals.retain_mut(|p| {
            fit(&mut p.start, 0.0, DAY); fit(&mut p.end, 0.0, DAY);
            opt(&mut p.offset, -DAY, DAY); opt(&mut p.trim, 0.0, DAY); opt(&mut p.volume, 0.0, 2.0); opt(&mut p.fade, 0.0, 10.0);
            opt(&mut p.scale, 0.01, 10.0); opt(&mut p.x, -1.0, 2.0); opt(&mut p.y, -1.0, 2.0);
            if let Some(n) = &mut p.cam { *n = (*n).min(CAMS); }
            p.kind == Kind::Sync || p.start < p.end   // 싱크는 시간이 없는 제안이다
        });
        let s = &mut self.settings;
        fit(&mut s.silence_min, 0.05, 3600.0); fit(&mut s.silence_pad, 0.0, 60.0); opt(&mut s.silence_threshold_db, -200.0, 100.0);
        fit(&mut s.pip_scale, 0.01, 2.0); opt(&mut s.pip_x, -1.0, 2.0); opt(&mut s.pip_y, -1.0, 2.0);
        fit(&mut s.layout_transition, 0.0, 10.0); fit(&mut s.caption_size, 0.1, 10.0); fit(&mut s.fill, 0.0, 1.0);
        for v in [&mut s.music_volume, &mut s.mic_volume, &mut s.system_volume] { fit(v, 0.0, 2.0); }
        for w in self.words.iter_mut().flat_map(|m| m.values_mut()) { w.retain(|w| w.s.abs() <= DAY && w.e.abs() <= DAY); }
        for v in self.speech.iter_mut().flat_map(|m| m.values_mut()) { v.retain(|r| r.0 >= 0.0 && r.0 < r.1 && r.1 <= DAY); }
    }

    /// 계산이 잘못돼 숫자가 아닌 값이 섞였는가. 저장하면 빈칸(null)이 되어, 다음에 열 때 그 항목이나 편집 전체를 잃는다.
    pub fn broken(&self) -> bool {
        let s = &self.settings;
        let some = [s.silence_threshold_db, s.pip_x, s.pip_y].into_iter()
            .chain(self.clips.iter().flatten().flat_map(|c| [Some(c.start), Some(c.end), c.offset, c.volume])).chain(self.clips.iter().flatten().flat_map(|c| &c.cams).map(|k| Some(k.offset)))
            .chain(self.proposals.iter().flat_map(|p| [Some(p.start), Some(p.end), p.offset, p.scale, p.x, p.y, p.volume, p.trim, p.fade])).flatten();
        [self.duration, self.face_duration, s.silence_min, s.silence_pad, s.pip_scale, s.layout_transition, s.caption_size, s.music_volume, s.mic_volume, s.system_volume, s.fill].into_iter()
            .chain(some).chain(self.words.iter().flat_map(|m| m.values()).flatten().flat_map(|w| [w.s, w.e])).any(|x| !x.is_finite())
    }

    /// 타임라인 시간이 결과 영상(인트로는 빼고)에서 몇 초인지. 잘린 곳이면 그 뒤에 이어지는 자리다.
    pub fn out_time(segs: &[Segment], t: f64) -> f64 {
        segs.iter().find(|s| t < s.end).or(segs.last()).map_or(0.0, |s| s.out_start + (t - s.start).clamp(0.0, s.end - s.start) / s.speed)
    }
    /// 결과 영상의 t초가 타임라인에서 몇 초인지. 끝을 넘으면 넘은 만큼 더한다.
    pub fn edit_time(segs: &[Segment], t: f64) -> f64 {
        segs.iter().find(|s| t < s.out_end()).or(segs.last()).map_or(t, |s| if t < s.out_end() { s.start + (t - s.out_start).max(0.0) * s.speed } else { s.end + t - s.out_end() })
    }
    /// 말하는 동안 음악을 줄이는 곡선: (결과 시간, 배율)의 꺾이는 점들. 점과 점 사이는 곧게 잇는다. 줄이지 않으면 비어 있다.
    /// 두 엔진이 이것을 그대로 쓴다. 맥 엔진에는 편집과 함께 넘겨준다(engine/src/mac.rs).
    pub fn duck_curve(&self) -> Vec<(f64, f64)> {
        const LOW: f64 = 0.3; const DOWN: f64 = 0.25; const UP: f64 = 0.6;
        let s = &self.settings;
        if !s.music_duck || s.music_path.is_none() { return vec![]; }
        let (segs, track, starts) = (self.segments(), self.track(), self.clip_starts());
        let mut v: Vec<(f64, f64)> = vec![];
        for g in &segs {
            let c = &track[g.clip];
            if g.mute || s.mic_volume * c.volume.unwrap_or(1.0) <= 0.01 { continue; }   // 꺼 둔 말에는 줄이지 않는다
            let shift = c.start - starts[g.clip];
            for r in self.speech.iter().filter_map(|m| m.get(&c.path)).flatten() {
                let (a, b) = (r.0.max(g.start + shift), r.1.min(g.end + shift));
                if b - a > 0.05 { v.push((g.out_start + (a - g.start - shift) / g.speed, g.out_start + (b - g.start - shift) / g.speed)); }
            }
        }
        let end = segs.last().map_or(0.0, Segment::out_end);
        for q in self.proposals.iter().filter(|q| q.active() && q.speaks() && q.volume.unwrap_or(1.0) > 0.01) {
            let a = Self::out_time(&segs, q.start);
            if a < end { v.push((a, end.min(a + q.end - q.start))); }
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut all: Vec<(f64, f64)> = vec![];
        for r in v { match all.last_mut() { Some(l) if r.0 - l.1 < DOWN + UP + 0.4 => l.1 = l.1.max(r.1), _ => all.push(r) } }   // 짧게 쉬는 동안에는 올리지 않는다. 음악이 출렁거린다
        all.into_iter().flat_map(|(a, b)| [((a - DOWN).max(0.0), if a < DOWN { LOW } else { 1.0 }), (a, LOW), (b, LOW), (b + UP, 1.0)]).collect()
    }
    /// 곡선에서 그 시간의 배율
    pub fn duck_at(curve: &[(f64, f64)], t: f64) -> f64 {
        let i = curve.partition_point(|p| p.0 <= t);
        match (i.checked_sub(1).map(|i| curve[i]), curve.get(i)) { (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0), (Some(a), _) => a.1, (None, Some(b)) => b.1, _ => 1.0 }
    }

    pub fn standalone(&self) -> bool { self.screen_path.starts_with(STANDALONE) }

    /// 이어 붙인 영상들. 하나만 연 프로젝트는 녹화 전체가 유일한 영상이다.
    pub fn track(&self) -> Vec<Clip> {
        match &self.clips {
            Some(c) if !c.is_empty() => c.clone(),
            _ if self.standalone() => vec![],
            _ => vec![Clip { id: "main".into(), path: self.screen_path.clone(), face: self.face_path.clone(), start: 0.0, end: self.duration, offset: None, volume: None, voice: None, cams: vec![] }],
        }
    }
    pub fn has_face(&self) -> bool { self.track().iter().any(|c| c.first_cam().is_some()) }
    pub fn clip_starts(&self) -> Vec<f64> {
        let mut t = 0.0;
        self.track().iter().map(|c| { let a = t; t += c.length(); a }).collect()
    }
    pub fn sync_offset(&self) -> f64 {
        self.proposals.iter().rev().find(|p| p.kind == Kind::Sync && p.active()).and_then(|p| p.offset).unwrap_or(0.0)
    }

    /// 겹치지 않게 합친 자르기 구간.
    pub fn cuts(&self) -> Vec<(f64, f64)> {
        let d = self.duration;
        let mut raw: Vec<(f64, f64)> = self.proposals.iter().filter(|p| p.kind == Kind::Cut && p.active())
            .map(|p| (p.start.max(0.0).min(d), p.end.max(0.0).min(d))).filter(|c| c.1 > c.0).collect();
        raw.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out: Vec<(f64, f64)> = vec![];
        for c in raw {
            match out.last_mut() { Some(l) if c.0 <= l.1 => l.1 = l.1.max(c.1), _ => out.push(c) }
        }
        out
    }

    pub fn segments(&self) -> Vec<Segment> {
        let (track, starts) = (self.track(), self.clip_starts());
        let mut keeps = vec![];
        let mut cursor = 0.0f64;
        for c in self.cuts() {
            if c.0 > cursor { keeps.push((cursor, c.0)); }
            cursor = cursor.max(c.1);
        }
        if cursor < self.duration { keeps.push((cursor, self.duration)); }
        let layouts: Vec<&Proposal> = self.proposals.iter().filter(|p| p.kind == Kind::Layout && p.active()).collect();
        let paces: Vec<&Proposal> = self.proposals.iter().filter(|p| p.kind == Kind::Speed && p.active()).collect();
        // 겹치면 나중에 넣은 것을 따른다.
        let pace_at = |t: f64| paces.iter().rev().find(|p| t >= p.start && t < p.end).map_or((1.0, false), |p| (p.scale.unwrap_or(1.0).clamp(SPEED.0, SPEED.1), p.volume.is_some_and(|v| v <= 0.0)));
        let marks: Vec<f64> = layouts.iter().chain(&paces).flat_map(|p| [p.start, p.end]).chain(starts.iter().copied()).collect();
        let clip_at = |t: f64| starts.iter().rposition(|&a| a <= t + 0.0005).unwrap_or(0);
        // 구성과 카메라는 같은 제안이 정한다. 그 영상에 없는 카메라면 얼굴 영상을, 얼굴 영상도 없으면 첫 카메라를 쓴다.
        let layout_at = |t: f64| {
            let Some((c, first)) = track.get(clip_at(t)).and_then(|c| Some((c, c.first_cam()?))) else { return (Layout::ScreenOnly, 0) };
            // 자동 제안 위에 직접 지시가 덮어쓴다.
            let hit = |manual: bool| layouts.iter().rev().find(|p| (p.origin == "manual") == manual && t >= p.start && t < p.end && p.layout.is_some());
            let p = hit(true).or_else(|| hit(false));
            (p.and_then(|p| p.layout).unwrap_or(self.settings.default_layout), p.and_then(|p| p.cam).filter(|&n| c.cam_path(n).is_some()).unwrap_or(first))
        };
        let mut out: Vec<Segment> = vec![];
        let (mut out_cursor, mut run) = (0.0, 0);
        for (n, k) in keeps.iter().enumerate() {
            let first = out.len();
            if n > 0 { run += 1; }
            let mut pts: Vec<f64> = [k.0, k.1].into_iter().chain(marks.iter().copied().filter(|&m| m > k.0 && m < k.1)).collect();
            pts.sort_by(f64::total_cmp);
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                if b - a < 0.05 { continue; }
                let ((l, cam), c, (speed, mute)) = (layout_at((a + b) / 2.0), clip_at((a + b) / 2.0), pace_at((a + b) / 2.0));
                match out.last_mut() {
                    Some(last) if last.layout == l && last.cam == cam && last.clip == c && last.speed == speed && last.mute == mute && (last.end - a).abs() < 0.0005 => last.end = b,
                    _ => {
                        let mut seg = Segment { start: a, end: b, layout: l, out_start: out_cursor, after_cut: false, before_cut: false, clip: c, run, speed, mute, cam };
                        if out.len() > first {
                            let last = out.last_mut().unwrap();
                            if last.clip != c {
                                // 같은 파일을 나누기만 한 곳은 이어진 것으로 본다.
                                let (x, y) = (&track[last.clip], &track[c]);
                                if x.path != y.path || (x.end - y.start).abs() > 0.002 {
                                    run += 1; seg.run = run; seg.after_cut = true; last.before_cut = true;
                                }
                            }
                        }
                        out.push(seg);
                    }
                }
                out_cursor += (b - a) / speed;
            }
            if out.len() > first {
                if n > 0 { out[first].after_cut = true; }
                if n + 1 < keeps.len() { out.last_mut().unwrap().before_cut = true; }
            }
        }
        out
    }

    pub fn pieces(&self, times: &[f64]) -> Vec<Piece> {
        let mut out = vec![];
        for (c, a) in self.track().into_iter().zip(self.clip_starts()) {
            let b = a + c.length();
            let mut pts: Vec<f64> = times.iter().copied().filter(|&t| t > a + 0.05 && t < b - 0.05).collect();
            pts.sort_by(f64::total_cmp);
            pts.insert(0, a); pts.push(b);
            for (i, w) in pts.windows(2).enumerate() {
                if w[1] - w[0] <= 0.001 { continue; }
                let mut n = c.clone();
                if i > 0 { n.id = new_id(); }
                n.start = c.start + w[0] - a; n.end = c.start + w[1] - a;
                out.push(Piece { clip: n, base: Some(w[0]), lo: w[0], hi: w[1] });
            }
        }
        out
    }

    /// 영상 순서를 바꾸고, 그 위에 있던 자막·자르기·효과를 함께 옮긴다.
    pub fn arrange(&mut self, pieces: &[Piece]) {
        let (mut starts, mut t) = (vec![], 0.0);
        for p in pieces { starts.push(t); t += p.clip.length(); }
        let mut moved = vec![];
        for q in &self.proposals {
            if q.kind == Kind::Sync { moved.push(q.clone()); continue; }
            struct Part { a: f64, b: f64, old: f64, old_end: f64 }
            let mut parts: Vec<Part> = vec![];
            for (p, &ns) in pieces.iter().zip(&starts) {
                let Some(base) = p.base else { continue };
                let (lo, hi) = (p.lo.max(base), p.hi.min(base + p.clip.length()));
                if q.kind == Kind::Sound {
                    // 소리는 나누지 않고 시작한 곳을 따라 통째로 움직인다.
                    if q.start >= lo - 0.0005 && q.start < hi - 0.0005 {
                        let a = ns + q.start - base;
                        parts.push(Part { a, b: t.min(a + q.end - q.start), old: q.start, old_end: q.end });
                    }
                    continue;
                }
                let (a, b) = (q.start.max(lo), q.end.min(hi));
                if b - a <= 0.02 { continue; }
                match parts.last_mut() {
                    Some(l) if (l.b - (ns + a - base)).abs() < 0.001 && (l.old_end - a).abs() < 0.001 => { l.b = ns + b - base; l.old_end = b; }
                    _ => parts.push(Part { a: ns + a - base, b: ns + b - base, old: a, old_end: b }),
                }
            }
            for (i, r) in parts.iter().enumerate() {
                if r.b - r.a < 0.05 { continue; }
                let mut n = q.clone();
                if i > 0 { n.id = new_id(); }
                n.start = r.a; n.end = r.b;
                if q.kind == Kind::Image && r.old - q.start > 0.001 { n.trim = Some(q.trim.unwrap_or(0.0) + r.old - q.start); }
                moved.push(n);
            }
        }
        self.clips = Some(pieces.iter().map(|p| p.clip.clone()).collect());
        self.duration = t;
        self.proposals = moved;
    }

    pub fn insert(&mut self, new: Vec<Clip>, at: f64) {
        let mut ps = self.pieces(&[at]);
        let i = ps.iter().position(|p| p.mid() > at).unwrap_or(ps.len());
        ps.splice(i..i, new.into_iter().map(|clip| Piece { clip, base: None, lo: 0.0, hi: 0.0 }));
        self.arrange(&ps);
    }
    pub fn remove_range(&mut self, a: f64, b: f64) {
        let ps: Vec<Piece> = self.pieces(&[a, b]).into_iter().filter(|p| !(p.mid() > a && p.mid() < b)).collect();
        self.arrange(&ps);
    }
    pub fn move_range(&mut self, a: f64, b: f64, to: f64) {
        if to > a && to < b { return; }
        let (picked, mut rest): (Vec<Piece>, Vec<Piece>) = self.pieces(&[a, b, to]).into_iter().partition(|p| p.mid() > a && p.mid() < b);
        let i = rest.iter().position(|p| p.mid() > to).unwrap_or(rest.len());
        rest.splice(i..i, picked);
        self.arrange(&rest);
    }

    /// 겹치는 부분에서 새 구성이 이기도록 직접 지시를 넣는다.
    pub fn set_layout(&mut self, a: f64, b: f64, l: Layout, cam: Option<usize>) {
        let mut out = vec![];
        for q in self.proposals.drain(..) {
            if q.kind != Kind::Layout || q.origin != "manual" || q.end <= a || q.start >= b { out.push(q); continue; }
            if a - q.start >= 0.05 { let mut x = q.clone(); x.end = a; out.push(x); }
            if q.end - b >= 0.05 { let mut x = q.clone(); x.id = new_id(); x.start = b; out.push(x); }
        }
        let mut p = Proposal::manual(Kind::Layout, a, b).note("직접 지정");
        (p.layout, p.cam) = (Some(l), cam.filter(|&n| n > 0));
        out.push(p);
        self.proposals = out;
    }

    /// 구간의 빠르기를 정한다. 겹치는 부분에서는 새 것이 이기고, 1이면 원래대로 돌린다. 넣은 것의 id를 준다.
    pub fn set_speed(&mut self, a: f64, b: f64, speed: f64, mute: bool) -> Option<String> {
        let mut out = vec![];
        for q in self.proposals.drain(..) {
            if q.kind != Kind::Speed || q.end <= a || q.start >= b { out.push(q); continue; }
            if a - q.start >= 0.05 { let mut x = q.clone(); x.end = a; out.push(x); }
            if q.end - b >= 0.05 { let mut x = q.clone(); if a - q.start >= 0.05 { x.id = new_id(); } x.start = b; out.push(x); }
        }
        let speed = speed.clamp(SPEED.0, SPEED.1);
        let new = (speed != 1.0 || mute).then(|| Proposal { scale: Some(speed), volume: mute.then_some(0.0), ..Proposal::manual(Kind::Speed, a, b) });
        let id = new.as_ref().map(|q| q.id.clone());
        out.extend(new);
        self.proposals = out;
        id
    }

    /// 구간의 영상과 그 위의 항목을 그대로 담는다.
    pub fn copy_range(&self, a: f64, b: f64) -> Clipboard {
        let mut c = self.clone();
        let ps: Vec<Piece> = c.pieces(&[a, b]).into_iter().filter(|p| p.mid() > a && p.mid() < b).collect();
        c.arrange(&ps);
        Clipboard { clips: if ps.is_empty() { vec![] } else { c.track() }, items: c.proposals.into_iter().filter(|p| p.kind != Kind::Sync).collect(), length: c.duration, from: self.screen_path.clone(), sync: self.sync_offset() }
    }
    /// 붙인 뒤 새로 생긴 항목의 이름표를 돌려준다.
    pub fn paste(&mut self, board: &Clipboard, t: f64) -> Vec<String> {
        let mut at = t.max(0.0).min(self.duration);
        if !board.clips.is_empty() {
            at = self.pieces(&[at]).iter().find(|p| p.mid() > at).map_or(self.duration, |p| p.lo);
            let away = board.from != self.screen_path;
            self.insert(board.clips.iter().map(|c| Clip { id: new_id(), offset: c.offset.or((away && c.face.is_some()).then_some(board.sync)), ..c.clone() }).collect(), at);
        }
        let mut ids = vec![];
        for q in &board.items {
            let n = Proposal { id: new_id(), start: self.duration.min(q.start + at), end: self.duration.min(q.end + at), ..q.clone() };
            if n.end - n.start >= 0.05 { ids.push(n.id.clone()); self.proposals.push(n); }
        }
        ids
    }
    /// 파일 안에서 쓰는 구간을 바꾼다. 앞을 당기면 그 위의 항목도 제자리를 지킨다.
    pub fn trim(&mut self, id: &str, start: f64, end: f64) {
        let mut ps = self.pieces(&[]);
        let Some(p) = ps.iter_mut().find(|p| p.clip.id == id) else { return };
        let Some(base) = p.base else { return };
        p.base = Some(base + start - p.clip.start);
        p.clip.start = start; p.clip.end = end;
        self.arrange(&ps);
    }
    /// 직접 만든 프로젝트는 항목을 놓는 만큼 빈 화면이 늘어난다.
    pub fn grow(&mut self, to: f64, blank: &str) {
        if !self.standalone() || to <= self.duration + 0.01 { return; }
        let mut need = to.min(7200.0) - self.duration;
        let mut track = self.track();
        if let Some(l) = track.last_mut().filter(|l| l.path == blank) {
            let add = need.min(BLANK_LENGTH - l.end).max(0.0);
            l.end += add; need -= add;
        }
        while need > 0.001 {
            let n = need.min(BLANK_LENGTH);
            track.push(Clip { id: new_id(), path: blank.into(), face: None, start: 0.0, end: n, offset: None, volume: None, voice: None, cams: vec![] });
            need -= n;
        }
        self.duration = track.iter().map(Clip::length).sum();
        self.clips = Some(track);
    }
    /// 직접 정한 값이 없으면 녹화의 싱크 값을 따른다.
    pub fn face_offset(&self, c: &Clip) -> f64 { c.offset.unwrap_or_else(|| self.sync_offset()) }
    /// n번 카메라의 파일과 싱크(카메라 시간 − 화면 시간)
    pub fn cam<'a>(&self, c: &'a Clip, n: usize) -> Option<(&'a str, f64)> { Some((c.cam_path(n)?, if n == 0 { self.face_offset(c) } else { c.cams[n - 1].offset })) }
    pub fn name(&self) -> String {
        if let Some(t) = self.title.as_ref().filter(|t| !t.is_empty()) { return t.clone(); }
        if self.standalone() { return "새 프로젝트".into(); }
        self.screen_path.rsplit(['/', '\\']).next().unwrap_or("").chars().take(19).collect()
    }
}

/// 빈 화면 파일 하나의 길이(초).
pub const BLANK_LENGTH: f64 = 600.0;

/// 복사해 둔 것. 영상이 있으면 끼워 넣고, 없으면 레이어만 붙인다.
/// 맥의 파일 시스템은 한글을 풀어 쓴 모양(NFD)으로 돌려줄 때가 있어 두 모양을 다 본다.
const BLANKS: [&str; 2] = ["빈 화면 ", "\u{1107}\u{1175}\u{11AB} \u{1112}\u{116A}\u{1106}\u{1167}\u{11AB} "];
/// 빈 화면 파일이면 그 색("#RRGGBB"). blank 폴더의 "빈 화면 RRGGBB"라는 이름만 보고 안다.
/// 예전 버전은 다른 곳에 만들었고, 파일이 지워졌어도 색만 알면 그릴 수 있다. 그래서 어디의 blank 폴더인지, 파일이 있는지는 따지지 않는다.
pub fn blank_hex(path: &str) -> Option<String> {
    let mut parts = path.rsplit(['/', '\\']);
    let file = parts.next()?;
    if parts.next()? != "blank" { return None; }
    let stem = file.rsplit_once('.').map_or(file, |x| x.0);
    let h = BLANKS.iter().find_map(|b| stem.strip_prefix(b))?;
    (h.len() == 6 && h.bytes().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{h}"))
}

#[derive(Clone, Debug, Default)]
pub struct Clipboard { pub clips: Vec<Clip>, pub items: Vec<Proposal>, pub length: f64, /// 복사한 편집과 그때의 싱크. 다른 편집에 붙이면 거기의 싱크를 따르지 않게 값을 적어 준다.
    pub from: String, pub sync: f64 }

/// 새 프로젝트의 모양. 짧은 변이 1080이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape { Wide, Square, Tall }
impl Shape {
    pub fn parse(s: &str) -> Option<Shape> { match s { "wide" => Some(Shape::Wide), "square" => Some(Shape::Square), "tall" => Some(Shape::Tall), _ => None } }
    pub fn size(self) -> (i64, i64) { match self { Shape::Wide => (1920, 1080), Shape::Square => (1080, 1080), Shape::Tall => (1080, 1920) } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 빠르게_돌린_구간은_결과에서_짧아진다() {
        let mut p = Project::new("/a/s.mp4", None, 20.0, 0.0);
        p.proposals.push(Proposal::manual(Kind::Cut, 0.0, 2.0));
        let id = p.set_speed(4.0, 12.0, 4.0, true).unwrap();
        let segs = p.segments();
        assert_eq!(segs.iter().map(|s| (s.start, s.end, s.out_start, s.speed, s.mute)).collect::<Vec<_>>(), [(2.0, 4.0, 0.0, 1.0, false), (4.0, 12.0, 2.0, 4.0, true), (12.0, 20.0, 4.0, 1.0, false)]);
        assert!(segs.iter().skip(1).all(|s| !s.after_cut && s.run == segs[0].run), "빠르기가 바뀌는 곳은 자른 곳이 아니다");
        for (t, o) in [(3.0, 1.0), (4.0, 2.0), (8.0, 3.0), (12.0, 4.0), (20.0, 12.0)] { assert_eq!(Project::out_time(&segs, t), o); assert_eq!(Project::edit_time(&segs, o), t); }
        assert_eq!(Project::edit_time(&segs, 13.0), 21.0);
        // 겹쳐 정하면 새 것이 이기고, 1배로 정하면 그 부분만 원래대로 돌아온다.
        p.set_speed(6.0, 8.0, 0.5, false);
        assert_eq!(p.segments().iter().map(|s| s.speed).collect::<Vec<_>>(), [1.0, 4.0, 0.5, 4.0, 1.0]);
        assert!(p.proposals.iter().any(|q| q.id == id && q.end == 6.0));
        assert!(p.set_speed(0.0, 20.0, 1.0, false).is_none());
        assert!(p.proposals.iter().all(|q| q.kind != Kind::Speed) && p.segments().len() == 1);
        // 너무 큰 값은 쓸 수 있는 데까지만 쓰고, 영상을 옮기면 함께 따라간다.
        p.set_speed(4.0, 6.0, 99.0, false);
        assert_eq!(p.segments()[1].speed, 8.0);
        p.move_range(4.0, 6.0, 20.0);
        let s = p.segments(); let l = s.last().unwrap();
        assert_eq!((l.start, l.end, l.speed), (18.0, 20.0, 8.0));
        assert!(p.spoken_layers().is_empty(), "그리는 레이어가 아니다");
    }

    #[test]
    fn 빈_프로젝트는_놓는_만큼_늘어난다() {
        let mut p = Project::new("project-a", None, 0.0, 0.0);
        p.clips = Some(vec![]);
        p.grow(5.0, "b.mp4");
        assert_eq!((p.duration, p.track().len()), (5.0, 1));
        p.grow(700.0, "b.mp4");
        assert_eq!((p.duration, p.track().len(), p.track()[0].end), (700.0, 2, 600.0));
        p.grow(100.0, "b.mp4");
        assert_eq!(p.duration, 700.0);
        let id = p.track()[0].id.clone();
        p.trim(&id, 0.0, 10.0);
        assert_eq!(p.duration, 110.0);
        let board = p.copy_range(0.0, 10.0);
        assert_eq!(board.length, 10.0);
        p.paste(&board, 110.0);
        assert_eq!(p.duration, 120.0);
        assert!(!Project::new("/a/b.mov", None, 3.0, 0.0).name().is_empty());
    }

    /// 앱에서 고를 수 있는 값의 양 끝을 모두 넣은 편집.
    fn full(lo: bool) -> Project {
        let v = |a: f64, b: f64| if lo { a } else { b };
        let mut p = Project::new("/a/화면.mov", Some("/a/얼굴.mov"), 0.0, 3600.5);
        p.clips = Some(vec![
            Clip { id: "a".into(), path: "/a/화면.mov".into(), face: Some("/a/얼굴.mov".into()), start: 0.0, end: 1800.25, offset: None, volume: None, voice: None, cams: vec![] },
            Clip { id: "b".into(), path: "/a/둘.mp4".into(), face: None, start: 12.5, end: 12.7, offset: Some(v(-10.0, 10.0)), volume: Some(v(0.0, 2.0)), voice: None, cams: vec![] }]);
        p.duration = p.track().iter().map(Clip::length).sum();
        for (i, k) in [Kind::Cut, Kind::Layout, Kind::Caption, Kind::Text, Kind::Effect, Kind::Image, Kind::Sound, Kind::Speed].into_iter().enumerate() {
            let mut q = Proposal::manual(k, i as f64, i as f64 + 0.05).note("메모");
            (q.scale, q.x, q.y, q.volume, q.trim, q.fade, q.text, q.path) = (Some(v(0.05, 5.0)), Some(v(0.02, 0.98)), Some(v(0.02, 0.98)), Some(v(0.0, 2.0)), Some(v(0.0, 7200.0)), Some(v(0.0, 3.0)), Some("글".into()), Some("/a/b.png".into()));
            p.proposals.push(q);
        }
        let mut q = Proposal::new(Kind::Sync, 0.0, 0.0);
        q.offset = Some(v(-10.0, 10.0));
        p.proposals.push(q);
        let s = &mut p.settings;
        (s.silence_min, s.silence_pad, s.silence_threshold_db, s.pip_scale, s.pip_x, s.pip_y) = (v(0.3, 10.0), v(0.0, 1.0), Some(v(-100.0, 0.0)), v(0.1, 0.9), Some(v(0.0, 1.0)), Some(v(0.0, 1.0)));
        (s.layout_transition, s.caption_size, s.music_volume, s.mic_volume, s.system_volume, s.swap_audio) = (v(0.0, 1.5), v(0.5, 2.5), v(0.0, 1.0), v(0.0, 2.0), v(0.0, 2.0), !lo);
        let voice = Voiced { path: "/a/목소리.wav".into(), track: 1, denoise: true, clear: lo, even: true, effect: Some("robot".into()) };
        (p.clips.as_mut().unwrap()[0].voice, p.proposals[6].voice, p.settings.music_duck) = (Some(voice.clone()), Some(voice), lo);
        p.speech = Some([("/a/화면.mov".to_string(), vec![(0.0, 1.5), (2.0, 3600.0)])].into());
        p.post = Some([("shorts".to_string(), Post { title: "제목".into(), text: "글".into(), tags: "#가 #나".into() })].into());
        (p.canvas, p.quality) = (Some(vec![1080, 1920]), Some(if lo { 1080 } else { 2160 }));
        p.settings.fill = v(0.0, 1.0);
        p.rank = Some(crate::rank::Rank { title: "제목".into(), items: vec![crate::rank::Ranked { path: "/a/둘.mp4".into(), name: "둘".into(), start: Some(1.5), ..Default::default() }], ..Default::default() });
        p.screen_duration = Some(3600.25);
        (p.clips.as_mut().unwrap()[0].cams, p.proposals[1].cam) = (vec![Cam { path: "/a/옆.mov".into(), offset: v(-10.0, 10.0), name: lo.then(|| "옆".into()) }], Some(1));
        p.words = Some([("/a/화면.mov".to_string(), vec![Spoken { s: -0.02, e: 0.4, t: "안녕".into() }, Spoken { s: 0.4, e: 0.4, t: "네".into() }])].into());
        p
    }
    #[test]
    fn 말하는_동안_음악을_줄인다() {
        let mut p = Project::new("/a/b.mov", None, 20.0, 0.0);
        p.speech = Some([("/a/b.mov".to_string(), vec![(2.0, 4.0), (4.5, 6.0), (12.0, 13.0)])].into());
        assert!(p.duck_curve().is_empty(), "켜지 않았으면 그대로다");
        (p.settings.music_duck, p.settings.music_path) = (true, Some("/a/m.mp3".into()));
        p.proposals.push(Proposal::manual(Kind::Cut, 8.0, 10.0));
        let c = p.duck_curve();
        assert_eq!(c.len(), 8, "가까운 말은 하나로 본다: {c:?}");
        let at = |t| Project::duck_at(&c, t);
        assert!(at(1.0) == 1.0 && at(4.2) == 0.3 && at(8.0) == 1.0 && (at(10.5) - 0.3).abs() < 1e-9, "자른 만큼 당겨진 자리에서 줄인다: {c:?}");
        assert!(at(1.9) < 1.0 && at(1.9) > 0.3 && at(99.0) == 1.0);
        let mut q = Proposal::manual(Kind::Sound, 16.0, 18.0); q.path = Some("/a/음성_안녕_12345678.wav".into());
        p.proposals.push(q);
        assert_eq!(Project::duck_at(&p.duck_curve(), 15.0), 0.3, "만든 음성에도 줄인다");
        p.settings.mic_volume = 0.0;
        assert_eq!(p.duck_curve().len(), 4, "꺼 둔 마이크에는 줄이지 않는다");
    }
    #[test]
    fn 정상_파일은_그대로_읽는다() {
        for p in [full(true), full(false), Project::new("/a/b.mov", None, 3.25, 0.0), Project::new("project-a", None, 0.0, 0.0)] {
            assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p));
        }
    }

    /// 손으로 고친 파일의 터무니없는 숫자. 고치지 않으면 뒤의 계산이 메모리를 다 쓰거나 음수 자리를 읽는다.
    #[test]
    fn 말이_안_되는_숫자는_바로잡는다() {
        let mut v = serde_json::to_value(full(false)).unwrap();
        v["duration"] = (1e300).into();
        v["faceDuration"] = (-5).into();
        for (k, x) in [("silenceMin", -1.0), ("silencePad", 1e9), ("silenceThresholdDB", -1e9), ("pipScale", 1e12), ("pipX", 1e9), ("layoutTransition", -4.0), ("captionSize", 1e6), ("musicVolume", -3.0), ("micVolume", 1e9), ("systemVolume", 1e9)] { v["settings"][k] = x.into(); }
        let clip = |a: f64, b: f64| serde_json::json!({ "id": "c", "path": "/a/화면.mov", "start": a, "end": b, "offset": 1e200, "volume": -7 });
        v["clips"] = serde_json::json!([clip(-50.0, 10.0), clip(5.0, 5.0), clip(9.0, 3.0), clip(1e300, 1e301), clip(3.0, 1e300), clip(0.0, 7.0), { "id": "글자", "path": 3, "start": 0, "end": 1 }]);
        let item = |kind: &str, a: f64, b: f64| { let mut q = serde_json::to_value(Proposal::manual(Kind::Image, a, b)).unwrap(); q["kind"] = kind.into(); q["scale"] = (1e30).into(); q["x"] = (-1e30).into(); q["volume"] = (99).into(); q["trim"] = (-9).into(); q };
        v["proposals"] = serde_json::json!([item("image", -1e9, 1e300), item("cut", 5.0, 5.0), item("sound", 9.0, 2.0), item("sync", 0.0, 0.0), item("모르는 것", 0.0, 1.0)]);
        v["words"]["/a/화면.mov"].as_array_mut().unwrap().push(serde_json::json!({ "s": 1e200, "e": 1e201, "t": "끝" }));
        let p = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        let t = p.track();
        assert_eq!(t.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>(), [(0.0, 10.0), (3.0, DAY - 7.0)], "남은 영상");
        assert_eq!((p.duration, p.face_duration), (DAY, 0.0));
        assert_eq!((t[0].offset, t[0].volume), (Some(DAY), Some(0.0)));
        assert_eq!(p.proposals.iter().map(|q| (q.kind, q.start, q.end)).collect::<Vec<_>>(), [(Kind::Image, 0.0, DAY), (Kind::Sync, 0.0, 0.0)]);
        let q = &p.proposals[0];
        assert_eq!((q.scale, q.x, q.volume, q.trim), (Some(10.0), Some(-1.0), Some(2.0), Some(0.0)));
        let s = &p.settings;
        assert_eq!((s.silence_min, s.silence_pad, s.silence_threshold_db, s.pip_scale, s.pip_x), (0.05, 60.0, Some(-200.0), 2.0, Some(2.0)));
        assert_eq!((s.layout_transition, s.caption_size, s.music_volume, s.mic_volume, s.system_volume), (0.0, 10.0, 0.0, 2.0, 2.0));
        assert_eq!(p.words.as_ref().unwrap()["/a/화면.mov"].len(), 2);
        assert!(!p.broken() && !p.segments().is_empty() && !p.tokens().is_empty());
        assert_eq!(crate::analysis::Files::default().timeline_db(&p, 0).len(), (DAY / crate::analysis::WINDOW) as usize);
        // 고친 파일을 다시 저장하고 읽어도 그대로다.
        assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p));
    }
    #[test]
    fn 구성마다_카메라를_고른다() {
        let cam = |n: usize| Cam { path: format!("/a/카메라{n}.mov"), offset: n as f64 / 10.0, name: None };
        let clip = |id: &str, face: Option<&str>, cams: Vec<Cam>| Clip { id: id.into(), path: format!("/a/{id}.mp4"), face: face.map(Into::into), start: 0.0, end: 10.0, offset: None, volume: None, voice: None, cams };
        let mut p = Project::new("/a/a.mp4", Some("/a/f.mp4"), 30.0, 30.0);
        p.clips = Some(vec![clip("a", Some("/a/f.mp4"), vec![cam(1), cam(2)]), clip("b", None, vec![cam(3)]), clip("c", None, vec![])]);
        p.set_layout(2.0, 4.0, Layout::Pip, Some(2));        // 구성은 그대로고 카메라만 바뀌어도 조각이 나뉜다
        p.set_layout(4.0, 6.0, Layout::FaceFull, Some(1));
        p.set_layout(8.0, 12.0, Layout::Pip, Some(5));       // 없는 카메라: 얼굴 영상을, 얼굴 영상도 없으면 첫 카메라를 쓴다
        p.set_layout(14.0, 16.0, Layout::Pip, Some(0));
        assert_eq!(p.proposals.iter().map(|q| q.cam).collect::<Vec<_>>(), [Some(2), Some(1), Some(5), None], "0번은 적지 않는다");
        let cams = |p: &Project| p.segments().iter().map(|s| (s.start, s.end, s.layout, s.cam)).collect::<Vec<_>>();
        assert_eq!(cams(&p), [(0.0, 2.0, Layout::Pip, 0), (2.0, 4.0, Layout::Pip, 2), (4.0, 6.0, Layout::FaceFull, 1), (6.0, 10.0, Layout::Pip, 0), (10.0, 20.0, Layout::Pip, 1), (20.0, 30.0, Layout::ScreenOnly, 0)]);
        let t = p.track();
        assert_eq!((p.cam(&t[0], 0), p.cam(&t[0], 2), p.cam(&t[1], 1), p.cam(&t[1], 0), p.cam(&t[2], 1)), (Some(("/a/f.mp4", 0.0)), Some(("/a/카메라2.mov", 0.2)), Some(("/a/카메라3.mov", 0.3)), None, None));
        assert!(p.has_face() && Project { clips: Some(vec![t[1].clone()]), ..p.clone() }.has_face() && !Project { clips: Some(vec![t[2].clone()]), ..p.clone() }.has_face());
        // 영상을 나누고 옮기고 복사해도 카메라는 영상을 따라간다.
        let board = p.copy_range(1.0, 5.0);
        assert_eq!((board.clips[0].cams.len(), board.items.iter().filter_map(|q| q.cam).collect::<Vec<_>>()), (2, vec![2, 1]));
        p.move_range(2.0, 4.0, 30.0);
        assert_eq!((cams(&p).last().copied(), p.track().iter().filter(|k| k.id != "b" && k.id != "c").map(|k| k.cams.len()).collect::<Vec<_>>()), (Some((28.0, 30.0, Layout::Pip, 2)), vec![2, 2, 2]));
        p.paste(&board, 0.0);
        assert_eq!(cams(&p)[..3], [(0.0, 1.0, Layout::Pip, 0), (1.0, 3.0, Layout::Pip, 2), (3.0, 4.0, Layout::FaceFull, 1)]);
    }
    #[test]
    fn 카메라가_없는_예전_파일은_그대로다() {
        let old = r#"{"screenPath":"/a/s.mp4","facePath":"/a/f.mp4","duration":10.0,"faceDuration":10.0,"clips":[{"id":"a","path":"/a/s.mp4","face":"/a/f.mp4","start":0.0,"end":10.0}],"proposals":[{"id":"q","kind":"layout","status":"accepted","origin":"manual","start":1.0,"end":2.0,"layout":"faceFull","note":""}]}"#;
        let (was, p): (Value, _) = (serde_json::from_str(old).unwrap(), Project::load(old.as_bytes()).unwrap());
        let now = serde_json::to_value(&p).unwrap();
        assert_eq!((&now["clips"], &now["proposals"]), (&was["clips"], &was["proposals"]));
        assert_eq!(p.segments().iter().map(|s| (s.layout, s.cam)).collect::<Vec<_>>(), [(Layout::Pip, 0), (Layout::FaceFull, 0), (Layout::Pip, 0)]);
        assert!(!serde_json::to_string(&Project::new("/a/b.mov", Some("/a/f.mov"), 3.0, 3.0).track()).unwrap().contains("cams"));
        // 손으로 고친 파일: 카메라는 여덟 개까지, 싱크와 번호는 범위 안으로.
        let mut v = was.clone();
        v["clips"][0]["cams"] = (0..12).map(|i| serde_json::json!({ "path": format!("/a/{i}.mov"), "offset": -1e200 })).collect();
        v["proposals"][0]["cam"] = 999.into();
        let p = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((p.track()[0].cams.len(), p.track()[0].cams[7].offset, p.proposals[0].cam), (CAMS, -DAY, Some(CAMS)));
        assert!(!p.broken() && Project::load(&serde_json::to_vec(&p).unwrap()) == Some(p));
    }
    #[test]
    fn 길이를_모르면_영상에서_다시_센다() {
        let whole = full(true);
        let mut v = serde_json::to_value(&whole).unwrap();
        v["duration"] = Value::Null;
        assert_eq!(Project::load(&serde_json::to_vec(&v).unwrap()), Some(whole));
        v["clips"] = Value::Null;
        assert_eq!(Project::load(&serde_json::to_vec(&v).unwrap()), None);
        // 영상이 하나도 없는 새 프로젝트에 길이만 적혀 있으면 없는 영상을 찾게 된다.
        let p = Project::load(br#"{"screenPath":"project-a","duration":30,"faceDuration":0}"#).unwrap();
        assert!(p.duration == 0.0 && p.segments().is_empty());
    }
}
