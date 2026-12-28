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
    /// 화면 구성에서 화면을 꽉 채울 소스(카메라와 같은 번호). 없으면 그 영상 자신이다.
    /// 화면 구성에서는 place·scale·x·y가 작은 화면의 자리와 크기고(없으면 전체 설정), fade는 이 구간으로 바뀌는 데 걸리는 초다(없으면 전체 설정, 0이면 바로).
    #[serde(default, skip_serializing_if = "Option::is_none")] pub main: Option<usize>,
    /// 화면 구성에서 이 구간으로 바뀌는 모습(TURNS의 이름). 바뀌는 시간이 0이 아닐 때만 쓴다. 없으면 소스가 바뀌는 곳은 겹치며 바뀌고, 자리만 바뀌는 곳은 움직인다.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub transition: Option<String>,
    /// 화면 구성에서 함께 띄울 작은 화면들. cam(작은 화면 하나)이 먼저고 이것들이 그 위에 차례로 놓인다.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub windows: Vec<Window>,
}
impl Proposal {
    pub fn new(kind: Kind, start: f64, end: f64) -> Self {
        Proposal { id: new_id(), kind, status: Status::Pending, origin: "auto".into(), start, end, layout: None, offset: None, note: String::new(),
            text: None, effect: None, path: None, place: None, scale: None, style: None, x: None, y: None, volume: None, trim: None, fade: None, voice: None, cam: None, main: None, transition: None, windows: vec![] }
    }
    pub fn manual(kind: Kind, start: f64, end: f64) -> Self {
        Proposal { status: Status::Accepted, origin: "manual".into(), ..Self::new(kind, start, end) }
    }
    pub fn note(mut self, n: impl Into<String>) -> Self { self.note = n.into(); self }
    /// 소리 레이어에서 실제로 낼 파일
    pub fn sound(&self) -> Option<&String> { self.voice.as_ref().map(|v| &v.path).filter(|f| std::path::Path::new(f).is_file()).or(self.path.as_ref()) }
    /// 말하는 소리인가. 앱이 만들거나 녹음한 음성은 이름으로 안다.
    pub fn speaks(&self) -> bool { self.kind == Kind::Sound && (self.voice.is_some() || self.path.as_deref().and_then(|p| p.rsplit(['/', '\\']).next()).is_some_and(|n| ["음성_", "녹음_", "Voice_", "Recording_"].iter().any(|k| n.starts_with(k)))) }
    /// 거절된 것만 결과에서 빠진다. 촬영 중에 바꾼 장면(LIVE)은 거꾸로, 승인해야 들어간다.
    pub fn active(&self) -> bool { self.status == Status::Accepted || self.status == Status::Pending && self.origin != LIVE }
    /// 사람이 정한 화면 구성인가(직접 넣은 것과, 촬영한 장면을 승인한 것)
    pub fn placed(&self) -> bool { self.kind == Kind::Layout && self.active() && (self.origin == "manual" || self.origin == LIVE) }
    /// 장면의 값들을 가진 화면 구성
    pub fn scene(s: &Scene, origin: &str, status: Status, a: f64, b: f64) -> Self {
        Proposal { origin: origin.into(), status, layout: Some(s.layout), main: s.main, cam: s.cam, place: s.place, scale: s.scale, x: s.x, y: s.y, fade: s.fade, transition: s.transition.clone(), windows: s.windows.clone(), ..Self::new(Kind::Layout, a, b) }
    }
}

/// 촬영에서 온 화면 구성의 origin: 처음 장면(승인된 채 전체에 깔린다)과, 찍으면서 바꾼 장면들(대기로 들어와 승인하면 쓰인다)
pub const LIVE: &str = "live";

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
/// 화면 구성이 바뀌는 모습: 겹치기, 검게 닫았다 열기, 옆에서 밀기, 끊기
pub const TURNS: [&str; 4] = ["cross", "dip", "slide", "cut"];
/// 아는 이름만 남긴다
pub fn turn_of(v: Option<String>) -> Option<String> { v.filter(|x| TURNS.contains(&x.as_str())) }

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
    /// n번 소스가 화면을 찍은 영상인가
    pub fn screen_like(&self, n: usize) -> bool { n > 0 && self.cams.get(n - 1).is_some_and(|c| c.screen) }
    /// 있는 소스의 번호들
    pub fn sources(&self) -> Vec<usize> { (0..=self.cams.len()).filter(|&n| self.cam_path(n).is_some()).collect() }
}

/// 함께 찍은 소스 하나(카메라나 다른 모니터). offset은 카메라 시간 − 화면 시간(얼굴의 싱크와 같은 뜻)이고, name은 화면에 보이는 이름이다.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cam { pub path: String, #[serde(default)] pub offset: f64, #[serde(default, skip_serializing_if = "Option::is_none")] pub name: Option<String>,
    /// 카메라가 아니라 화면을 찍은 영상(둘째 모니터)인가. 이름과 기본 장면을 정할 때 보고, 배경 지우기와 좌우 반전은 걸지 않는다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub screen: bool }
impl Cam { pub fn new(path: impl Into<String>, offset: f64, name: Option<String>) -> Cam { Cam { path: path.into(), offset, name, screen: false } } }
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
    /// 화면을 꽉 채울 소스. 없으면 그 영상 자신이다
    #[serde(skip_serializing_if = "Option::is_none")] pub main: Option<usize>,
    /// 작은 화면의 자리와 크기. 없는 값은 전체 설정을 따른다
    #[serde(flatten)] pub inset: Inset,
    /// 앞 조각에서 이 조각의 구성으로 바뀌는 데 걸리는 초. 없으면 전체 설정을 따른다
    #[serde(skip_serializing_if = "Option::is_none")] pub fade: Option<f64>,
    /// 바뀌는 모습(TURNS의 이름). 없으면 소스가 바뀌는 곳은 겹치며 바뀌고, 자리만 바뀌는 곳은 움직인다
    #[serde(skip_serializing_if = "Option::is_none")] pub transition: Option<String>,
    /// cam 말고 더 띄울 작은 화면들(그 영상에 있는 소스만). 그릴 때는 windows_at으로 모두를 한 목록으로 읽는다
    #[serde(skip_serializing_if = "Vec::is_empty")] pub windows: Vec<Window>,
}
/// 작은 화면(얼굴)의 자리와 크기: 구석, 높이(화면 높이에 대한 비율), 가운데 자리(0~1). x, y가 place보다 먼저다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Inset {
    #[serde(skip_serializing_if = "Option::is_none")] pub place: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")] pub scale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub y: Option<f64>,
}
/// 작은 화면의 높이와 구성이 바뀌는 시간으로 쓸 수 있는 범위. 맥 엔진(Model.swift)과 같다.
pub const INSET: (f64, f64) = (0.1, 0.9);
pub const TURN: f64 = 2.0;
impl Inset {
    /// 쓸 수 있는 범위로 맞춘 값
    pub fn of(place: Option<Place>, scale: Option<f64>, x: Option<f64>, y: Option<f64>) -> Inset { Inset { place, scale: scale.map(|v| v.clamp(INSET.0, INSET.1)), x: x.map(|v| v.clamp(0.0, 1.0)), y: y.map(|v| v.clamp(0.0, 1.0)) } }
}

/// 작은 화면 하나. src는 소스 번호고(없으면 그 영상 자신), 없는 값은 windows_of가 채운다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub src: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub y: Option<f64>,
}
/// 한 구간에 띄울 수 있는 작은 화면의 수(cam의 것까지)
pub const WINDOWS: usize = 4;
impl Window {
    pub fn of(src: Option<usize>, i: Inset) -> Window { Window { src, place: i.place, scale: i.scale, x: i.x, y: i.y } }
    pub fn inset(&self) -> Inset { Inset::of(self.place, self.scale, self.x, self.y) }
    /// 숫자를 쓸 수 있는 범위로 맞추고, 같은 소스가 둘이면 앞의 것만 남긴다.
    pub fn tidy(l: &mut Vec<Window>) {
        let mut seen: Vec<Option<usize>> = vec![];
        l.retain_mut(|w| { *w = Window::of(w.src.map(|n| n.min(CAMS)), w.inset()); let new = !seen.contains(&w.src); seen.push(w.src); new });
        l.truncate(WINDOWS);
    }
}
/// 화면 구성에서 작은 화면으로 보이는 것 모두: 예전부터 있던 하나(cam)가 먼저고 그 뒤가 windows다. 뒤의 것이 위에 놓인다. 두 엔진이 이 목록대로 그린다(맥은 Model.swift의 windowsOf).
/// cam의 것은 값을 그대로 둔다(없는 값은 전체 설정을 따른다). 나머지는 빈 구석(오른쪽 아래, 왼쪽 아래, 오른쪽 위, 왼쪽 위의 차례)과 첫 작은 화면의 크기로 채운다. 화면을 채운 소스는 작게 또 띄우지 않는다.
pub fn windows_of(layout: Layout, cam: usize, main: Option<usize>, inset: &Inset, more: &[Window], st: &Settings) -> Vec<Window> {
    let full = if layout == Layout::FaceFull { Some(cam) } else { main };
    let mut l: Vec<Window> = (layout == Layout::Pip && full != Some(cam)).then(|| Window::of(Some(cam), *inset)).into_iter().collect();
    let old = l.len();
    for w in more { if l.len() < WINDOWS && w.src != full && l.iter().all(|x| x.src != w.src) { l.push(*w); } }
    // 이 작은 화면이 차지한 구석. 끌어 놓은 자리면 가까운 구석이고, 가운데 줄에 놓은 것은 구석을 차지하지 않는다.
    let corner = |i: usize, w: &Window| -> Option<Place> {
        let (x, y) = if i < old && w.place.is_none() { (w.x.or(st.pip_x), w.y.or(st.pip_y)) } else { (w.x, w.y) };
        let (left, top) = match w.place { Some(Place::TopLeft) => (true, true), Some(Place::TopRight) => (false, true), Some(Place::BottomLeft) => (true, false), Some(Place::BottomRight) => (false, false),
            _ if x.is_some() && y.is_some() => (false, false), Some(_) => return None, None if i < old => (st.pip_left, false), None => return None };
        Some(match (x.map_or(left, |x| x < 0.5), y.map_or(top, |y| y < 0.5)) { (false, false) => Place::BottomRight, (true, false) => Place::BottomLeft, (false, true) => Place::TopRight, (true, true) => Place::TopLeft })
    };
    let mut used: Vec<Place> = l.iter().enumerate().filter_map(|(i, w)| corner(i, w)).collect();
    let size = l.first().and_then(|w| w.scale).unwrap_or(st.pip_scale);
    for w in l.iter_mut().skip(old) {
        w.scale = w.scale.or(Some(size));
        if w.place.is_none() && (w.x.is_none() || w.y.is_none()) {
            let p = [Place::BottomRight, Place::BottomLeft, Place::TopRight, Place::TopLeft].into_iter().find(|p| !used.contains(p)).unwrap_or(Place::BottomRight);
            used.push(p); w.place = Some(p);
        }
    }
    l
}

/// 소스 하나를 어떻게 보일지: 화면을 채우거나, 작은 화면으로 띄우거나, 숨긴다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Show { Full, Window, Hidden }

/// 이름을 붙여 둔 화면 구성. 구간에 그대로 적용한다(화면 구성 제안의 값들과 같다).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub layout: Layout,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub main: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cam: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub place: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub fade: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub transition: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub windows: Vec<Window>,
}
impl Scene {
    pub fn new(name: impl Into<String>, layout: Layout, main: Option<usize>, cam: Option<usize>) -> Scene { Scene { id: new_id(), name: name.into(), layout, main, cam, place: None, scale: None, x: None, y: None, fade: None, transition: None, windows: vec![] } }
    /// 숫자를 쓸 수 있는 범위로 맞춘다. 0번 카메라는 적지 않는다(없는 것과 같다).
    pub fn tidy(&mut self) {
        let i = Inset::of(self.place, self.scale, self.x, self.y);
        (self.scale, self.x, self.y, self.fade) = (i.scale, i.x, i.y, self.fade.map(|v| v.clamp(0.0, TURN)));
        (self.main, self.cam) = (self.main.map(|n| n.min(CAMS)), self.cam.map(|n| n.min(CAMS)).filter(|&n| n > 0));
        self.name = self.name.trim().chars().take(40).collect();
        self.transition = turn_of(self.transition.take());
        Window::tidy(&mut self.windows);
    }
    /// 화면을 채운 소스. 없으면 그 영상 자신이다
    fn full(&self) -> Option<usize> { if self.layout == Layout::FaceFull { Some(self.cam.unwrap_or(0)) } else { self.main } }
    /// 이 소스가 어떻게 보이는가
    fn seen(&self, src: Option<usize>, st: &Settings) -> Show {
        if self.full() == src { Show::Full } else if windows_of(self.layout, self.cam.unwrap_or(0), self.main, &Inset::default(), &self.windows, st).iter().any(|w| w.src == src) { Show::Window } else { Show::Hidden }
    }
    /// 소스 하나의 모습만 바꾼 구성. 화면을 채우는 소스는 늘 꼭 하나다: 채우던 것을 숨기거나 작게 하면 영상 자신이, 영상 자신을 그렇게 하면 처음 보이는 작은 화면(없으면 첫 소스)이 대신 채운다.
    /// self의 cam은 그 영상에 있는 번호로 정해져 있어야 한다(Project::looks).
    fn with(&self, k: &Clip, src: Option<usize>, show: Show, at: &Inset, st: &Settings) -> Result<Scene, String> {
        let (full, cam) = (self.full(), self.cam.unwrap_or(0));
        let mut l = windows_of(self.layout, cam, self.main, &Inset::of(self.place, self.scale, self.x, self.y), &self.windows, st);
        let instead = |l: &[Window]| if src.is_some() { None } else { l.first().and_then(|w| w.src).or(k.first_cam()) };
        let next = match show { Show::Full => src, _ if full == src => instead(&l), _ => full };
        l.retain(|w| w.src != next && (w.src != src || show == Show::Window));
        if show == Show::Window {
            let i = l.iter().position(|w| w.src == src).unwrap_or(l.len());
            if i >= WINDOWS { return Err(format!("작은 화면은 한 번에 {WINDOWS}개까지 띄울 수 있습니다")); }
            if i == l.len() { l.push(Window { src, ..Window::default() }); }
            let w = &mut l[i];
            if let Some(p) = at.place { (w.place, w.x, w.y) = (Some(p), None, None); }
            (w.scale, w.x, w.y) = (at.scale.or(w.scale), at.x.or(w.x), at.y.or(w.y));
        }
        // 카메라로 채울 때는 "얼굴 크게"로, 화면을 찍은 것으로 채울 때는 main으로 적는다. 채우던 것이 그대로면 적던 방식도 그대로 둔다.
        let face = next.is_some() && if next == full { self.layout == Layout::FaceFull } else { !next.is_some_and(|n| k.screen_like(n)) };
        // 다른 것이 바뀌어도 제자리에 있게, 비어 있던 자리와 크기를 적어 둔다. 전체 설정을 따르던 첫 작은 화면은 그대로 첫째일 때만 계속 따르게 둔다.
        let mut l = if !face && self.layout == Layout::Pip && l.first().is_some_and(|w| w.src == Some(cam)) { windows_of(Layout::Pip, cam, next, &l[0].inset(), &l[1..], st) } else {
            for w in l.iter_mut().filter(|w| self.layout == Layout::Pip && w.src == Some(cam) && w.place.is_none()) {
                (w.x, w.y, w.scale) = (w.x.or(st.pip_x), w.y.or(st.pip_y), w.scale.or(Some(st.pip_scale)));
                if w.x.is_none() || w.y.is_none() { w.place = Some(if st.pip_left { Place::BottomLeft } else { Place::BottomRight }); }
            }
            windows_of(Layout::ScreenOnly, cam, next, &Inset::default(), &l, st)
        };
        let mut s = Scene { layout: Layout::ScreenOnly, main: next, place: None, scale: None, x: None, y: None, windows: vec![], ..self.clone() };
        if face { (s.layout, s.cam, s.main) = (Layout::FaceFull, next, self.main.filter(|m| Some(*m) != next)); }
        else if let Some(n) = l.first().and_then(|w| w.src) { let w = l.remove(0); (s.layout, s.cam, s.place, s.scale, s.x, s.y) = (Layout::Pip, Some(n), w.place, w.scale, w.x, w.y); }
        s.windows = l;
        Ok(s)
    }
}
/// 프로젝트 하나에 둘 수 있는 장면의 수. 숫자 글쇠로는 앞의 아홉 개를 고른다.
pub const SCENES: usize = 30;
impl Segment {
    /// 결과 영상에서의 길이와 끝나는 자리
    pub fn out_len(&self) -> f64 { (self.end - self.start) / self.speed }
    /// 화면 구성과 바뀌는 모습까지 모두 같은가. 그러면 빠르기 때문에 나뉘었을 뿐 한 구간이라 사이에 전환을 두지 않는다. 맥 엔진(Segment.sameLook)과 같다.
    pub fn same_look(&self, o: &Segment) -> bool { self.layout == o.layout && self.cam == o.cam && self.main == o.main && self.inset == o.inset && self.windows == o.windows && self.fade == o.fade && self.transition == o.transition }
    /// 보여 주는 소스가 모두 같은가(자리와 크기, 구성은 보지 않는다). 같으면 작은 화면들이 움직이고, 다르면 그림째로 넘어간다. 맥 엔진(sameSources)과 같다.
    pub fn same_sources(&self, o: &Segment) -> bool { self.main == o.main && self.cam == o.cam && self.windows.len() == o.windows.len() && self.windows.iter().all(|w| o.windows.iter().any(|x| x.src == w.src)) }
    /// 이 조각에 띄울 작은 화면 모두(windows_of)
    pub fn windows_at(&self, st: &Settings) -> Vec<Window> { windows_of(self.layout, self.cam, self.main, &self.inset, &self.windows, st) }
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
    /// 이름을 붙여 둔 화면 구성들. 숫자 글쇠로 바꿔 가며 쓴다
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub scenes: Vec<Scene>,
}

/// 고를 수 있는 해상도(짧은 쪽)
pub const QUALITY: [i64; 2] = [1080, 2160];
const STANDALONE: &str = "project-";
/// 다룰 수 있는 가장 긴 시간(초). 하루보다 긴 영상은 없다고 본다.
pub const DAY: f64 = 86400.0;

impl Project {
    pub fn new(screen: &str, face: Option<&str>, duration: f64, face_duration: f64) -> Self {
        Project { screen_path: screen.into(), face_path: face.map(Into::into), duration, face_duration, settings: Settings::default(), proposals: vec![],
            clips: None, title: None, canvas: None, quality: None, background: None, words: None, screen_duration: None, speech: None, script: None, post: None, rank: None, scenes: vec![] }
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
            rank: o.get("rank").and_then(|x| serde_json::from_value(x.clone()).ok()), scenes: each(o.remove("scenes")),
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
            if let Some(n) = &mut p.main { *n = (*n).min(CAMS); }
            p.transition = turn_of(p.transition.take());
            Window::tidy(&mut p.windows);
            p.kind == Kind::Sync || p.start < p.end   // 싱크는 시간이 없는 제안이다
        });
        self.scenes.truncate(SCENES);
        for s in &mut self.scenes { s.tidy(); }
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
            .chain(self.proposals.iter().flat_map(|p| [Some(p.start), Some(p.end), p.offset, p.scale, p.x, p.y, p.volume, p.trim, p.fade])).chain(self.scenes.iter().flat_map(|s| [s.scale, s.x, s.y, s.fade]))
            .chain(self.proposals.iter().flat_map(|p| &p.windows).chain(self.scenes.iter().flat_map(|s| &s.windows)).flat_map(|w| [w.scale, w.x, w.y])).flatten();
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
        let looks = Looks::new(self);
        let paces: Vec<&Proposal> = self.proposals.iter().filter(|p| p.kind == Kind::Speed && p.active()).collect();
        // 겹치면 나중에 넣은 것을 따른다.
        let pace_at = |t: f64| paces.iter().rev().find(|p| t >= p.start && t < p.end).map_or((1.0, false), |p| (p.scale.unwrap_or(1.0).clamp(SPEED.0, SPEED.1), p.volume.is_some_and(|v| v <= 0.0)));
        let marks: Vec<f64> = looks.layouts.iter().chain(&paces).flat_map(|p| [p.start, p.end]).chain(starts.iter().copied()).collect();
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
                let (q, c, (speed, mute)) = (looks.at((a + b) / 2.0), looks.clip((a + b) / 2.0), pace_at((a + b) / 2.0));
                let mut seg = Segment { start: a, end: b, layout: q.layout, out_start: out_cursor, after_cut: false, before_cut: false, clip: c, run, speed, mute, cam: q.cam.unwrap_or(0), main: q.main, inset: Inset::of(q.place, q.scale, q.x, q.y), fade: q.fade, transition: q.transition, windows: q.windows };
                match out.last_mut() {
                    Some(last) if last.same_look(&seg) && last.clip == c && last.speed == speed && last.mute == mute && (last.end - a).abs() < 0.0005 => last.end = b,
                    _ => {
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

    /// 이 조각에 띄울 작은 화면 모두: 예전부터 있던 하나가 먼저고 나머지가 그 위에 차례로 놓인다.
    pub fn windows_at(&self, s: &Segment) -> Vec<Window> { s.windows_at(&self.settings) }
    /// 구간에서 소스 하나를 어떻게 보일지 정한다. 나머지 소스는 그대로 둔다. 구성이 여러 번 바뀌는 구간이면 저마다의 구성 위에서 바꾼다. 그 소스가 없는 영상은 건너뛴다.
    /// 바뀐 곳에는 직접 지시를 넣고, 이미 그런 곳은 건드리지 않는다. 바꾼 곳이 있는지를 준다.
    pub fn set_source(&mut self, a: f64, b: f64, src: Option<usize>, show: Show, at: &Inset) -> Result<bool, String> {
        let mut new: Vec<(f64, f64, Scene)> = vec![];
        {
            let looks = Looks::new(self);
            let mut pts: Vec<f64> = [a, b].into_iter().chain(looks.layouts.iter().flat_map(|p| [p.start, p.end]).chain(looks.starts.iter().copied()).filter(|&t| t > a && t < b)).collect();
            pts.sort_by(f64::total_cmp);
            for w in pts.windows(2).filter(|w| w[1] - w[0] > 0.0005) {
                let t = (w[0] + w[1]) / 2.0;
                let (Some(k), was) = (looks.track.get(looks.clip(t)), looks.at(t)) else { continue };
                if k.first_cam().is_none() || src.is_some_and(|n| k.cam_path(n).is_none()) { continue; }
                if show != Show::Window && was.seen(src, &self.settings) == show { continue; }
                let s = was.with(k, src, show, at, &self.settings)?;
                match new.last_mut() { Some(l) if (l.1 - w[0]).abs() < 0.0005 && l.2 == s => l.1 = w[1], _ => new.push((w[0], w[1], s)) }
            }
        }
        new.retain(|x| x.1 - x.0 >= 0.05);
        for (a, b, s) in &new { self.apply_scene(s, *a, *b); }
        Ok(!new.is_empty())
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
    pub fn set_layout(&mut self, a: f64, b: f64, l: Layout, cam: Option<usize>) { self.apply_scene(&Scene::new("", l, None, cam), a, b); }
    /// 장면을 구간에 적용한다: 그 값들을 가진 직접 지시를 넣는다. 넣은 것의 id를 준다.
    pub fn apply_scene(&mut self, s: &Scene, a: f64, b: f64) -> String {
        let mut s = s.clone();
        s.tidy();
        let mut out = vec![];
        for q in self.proposals.drain(..) {
            if q.kind != Kind::Layout || q.origin != "manual" || q.end <= a || q.start >= b { out.push(q); continue; }
            if a - q.start >= 0.05 { let mut x = q.clone(); x.end = a; out.push(x); }
            if q.end - b >= 0.05 { let mut x = q.clone(); x.id = new_id(); x.start = b; out.push(x); }
        }
        let p = Proposal::scene(&s, "manual", Status::Accepted, a, b).note("직접 지정");
        let id = p.id.clone();
        out.push(p);
        self.proposals = out;
        id
    }
    /// 촬영 중에 바꾼 장면들 가운데 아직 고르지 않은 것을 모두 넣는다. 그 수를 준다.
    pub fn take_live(&mut self) -> usize {
        let ids: Vec<String> = self.proposals.iter().filter(|q| q.origin == LIVE && q.status == Status::Pending).map(|q| q.id.clone()).collect();
        self.review(Status::Accepted, |q| ids.contains(&q.id))
    }
    /// 고른 제안들의 상태를 바꾼다. 승인한 촬영의 장면은 맨 뒤로 옮겨, 그 전에 있던 자동 제안을 덮게 한다. 바꾼 수를 준다.
    pub fn review(&mut self, status: Status, pick: impl Fn(&Proposal) -> bool) -> usize {
        let (mut n, mut rest, mut last) = (0, vec![], vec![]);
        for mut q in self.proposals.drain(..) {
            let hit = pick(&q);
            if hit { n += 1; }
            let up = hit && status == Status::Accepted && q.origin == LIVE && q.status != Status::Accepted;
            if hit { q.status = status; }
            if up { last.push(q) } else { rest.push(q) }
        }
        rest.extend(last);
        self.proposals = rest;
        n
    }
    /// "여기부터" 적용할 구간: t부터, 그 뒤에 처음 나오는 직접 지시 앞까지. 없으면 그 영상의 끝까지다.
    pub fn scene_span(&self, t: f64) -> (f64, f64) {
        let (t, starts) = (t.clamp(0.0, self.duration), self.clip_starts());
        let i = starts.iter().rposition(|&a| a <= t + 0.0005).unwrap_or(0);
        let end = self.track().get(i).map_or(self.duration, |c| starts[i] + c.length());
        (t, self.proposals.iter().filter(|p| p.placed() && p.start > t + 0.05).map(|p| p.start).fold(end, f64::min))
    }
    /// 소스의 이름: 붙여 둔 이름, 없으면 "화면 N"(영상 자신이 1)이나 "카메라 N"(얼굴 영상이 1). n이 None이면 영상 자신이다.
    pub fn source_name(c: &Clip, n: Option<usize>) -> String {
        let Some(n) = n else { return "화면 1".into() };
        if let Some(name) = n.checked_sub(1).and_then(|i| c.cams.get(i)).and_then(|k| k.name.clone()) { return name; }
        if c.screen_like(n) { format!("화면 {}", 2 + c.cams[..n - 1].iter().filter(|k| k.screen).count()) } else { format!("카메라 {}", n + 1 - c.cams[..n.saturating_sub(1).min(c.cams.len())].iter().filter(|k| k.screen).count()) }
    }
    /// 소스가 둘 이상인 영상에서 만드는 기본 장면: 첫 "화면 + 카메라", 화면마다 "화면만", 나머지 "화면 + 카메라", 카메라마다 "카메라 크게". 아홉 개까지.
    /// 화면과 얼굴을 함께 찍은 녹화는 화면 + 얼굴로 여는 것이 보통이라, 그 장면이 맨 앞(1번)이다.
    pub fn default_scenes(&self) -> Vec<Scene> {
        let track = self.track();
        let Some(c) = track.iter().find(|c| c.first_cam().is_some()) else { return vec![] };
        let (name, all) = (|n| Self::source_name(c, n), c.sources());
        let screens: Vec<Option<usize>> = std::iter::once(None).chain(all.iter().copied().filter(|&n| c.screen_like(n)).map(Some)).collect();
        let cams: Vec<usize> = all.iter().copied().filter(|&n| !c.screen_like(n)).collect();
        let mut both = vec![];
        for &m in &screens { for &k in &cams { both.push(Scene::new(format!("{} + {}", name(m), name(Some(k))), Layout::Pip, m, Some(k).filter(|&k| k > 0))); } }
        let mut rest = both.split_off(both.len().min(1));
        let mut out = both;
        out.extend(screens.iter().map(|&m| Scene::new(name(m), Layout::ScreenOnly, m, None)));
        out.append(&mut rest);
        out.extend(cams.iter().map(|&k| Scene::new(format!("{} 크게", name(Some(k))), Layout::FaceFull, None, Some(k).filter(|&k| k > 0))));
        out.truncate(9);
        out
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

/// 타임라인의 시간마다 어떤 구성인지 찾는 것. 영상과 제안을 한 번만 모아 둔다.
struct Looks<'a> { track: Vec<Clip>, starts: Vec<f64>, layouts: Vec<&'a Proposal>, base: Layout }
impl<'a> Looks<'a> {
    fn new(p: &'a Project) -> Looks<'a> { Looks { track: p.track(), starts: p.clip_starts(), layouts: p.proposals.iter().filter(|q| q.kind == Kind::Layout && q.active()).collect(), base: p.settings.default_layout } }
    fn clip(&self, t: f64) -> usize { self.starts.iter().rposition(|&a| a <= t + 0.0005).unwrap_or(0) }
    /// 구성과 카메라는 같은 제안이 정한다. 그 영상에 없는 카메라면 얼굴 영상을, 얼굴 영상도 없으면 첫 카메라를 쓴다(cam은 늘 채워 준다).
    /// 화면을 채울 소스도 그 영상에 없으면 영상 자신을 쓴다. 채운 소스를 작게 또 얹으라고 하면 그 소스만 보여 준다. 없는 소스의 작은 화면은 뺀다.
    fn at(&self, t: f64) -> Scene {
        let none = Scene { id: String::new(), name: String::new(), layout: Layout::ScreenOnly, main: None, cam: None, place: None, scale: None, x: None, y: None, fade: None, transition: None, windows: vec![] };
        let Some((c, first)) = self.track.get(self.clip(t)).and_then(|c| Some((c, c.first_cam()?))) else { return none };
        // 자동 제안 위에 직접 지시가 덮어쓴다.
        let hit = |manual: bool| self.layouts.iter().rev().find(|p| (p.origin == "manual") == manual && t >= p.start && t < p.end && p.layout.is_some());
        let Some(p) = hit(true).or_else(|| hit(false)) else { return Scene { layout: self.base, cam: Some(first), ..none } };
        let (l, cam, main) = (p.layout.unwrap_or(self.base), p.cam.filter(|&n| c.cam_path(n).is_some()).unwrap_or(first), p.main.filter(|&n| c.cam_path(n).is_some()));
        let i = Inset::of(p.place, p.scale, p.x, p.y);
        let layout = if l == Layout::Pip && main == Some(cam) { Layout::ScreenOnly } else { l };
        let full = if layout == Layout::FaceFull { Some(cam) } else { main };
        let mut windows = p.windows.clone();
        Window::tidy(&mut windows);
        windows.retain(|w| w.src != full && !(layout == Layout::Pip && w.src == Some(cam)) && w.src.is_none_or(|n| c.cam_path(n).is_some()));
        windows.truncate(WINDOWS - (layout == Layout::Pip) as usize);
        Scene { layout, main, cam: Some(cam), place: i.place, scale: i.scale, x: i.x, y: i.y, fade: p.fade.map(|v| v.clamp(0.0, TURN)), transition: turn_of(p.transition.clone()), windows, ..none }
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
        (p.clips.as_mut().unwrap()[0].cams, p.proposals[1].cam) = (vec![Cam { path: "/a/옆.mov".into(), offset: v(-10.0, 10.0), name: lo.then(|| "옆".into()), screen: !lo }], Some(1));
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
        let cam = |n: usize| Cam::new(format!("/a/카메라{n}.mov"), n as f64 / 10.0, None);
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
        assert!(!now.as_object().unwrap().contains_key("scenes") && p.segments().iter().all(|s| s.main.is_none() && s.inset == Inset::default() && s.fade.is_none()));
        assert_eq!(serde_json::to_string(&p.segments()[0]).unwrap(), r#"{"start":0.0,"end":1.0,"layout":"pip","outStart":0.0,"afterCut":false,"beforeCut":false,"clip":0,"run":0,"speed":1.0,"mute":false,"cam":0}"#, "조각도 예전 그대로 적힌다");
        // 손으로 고친 파일: 카메라는 여덟 개까지, 싱크와 번호는 범위 안으로.
        let mut v = was.clone();
        v["clips"][0]["cams"] = (0..12).map(|i| serde_json::json!({ "path": format!("/a/{i}.mov"), "offset": -1e200 })).collect();
        v["proposals"][0]["cam"] = 999.into();
        let p = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((p.track()[0].cams.len(), p.track()[0].cams[7].offset, p.proposals[0].cam), (CAMS, -DAY, Some(CAMS)));
        assert!(!p.broken() && Project::load(&serde_json::to_vec(&p).unwrap()) == Some(p));
    }
    fn many() -> Project {
        let mut p = Project::new("/a/a.mp4", Some("/a/f.mp4"), 30.0, 30.0);
        let clip = |id: &str, face: Option<&str>, cams: Vec<Cam>| Clip { id: id.into(), path: format!("/a/{id}.mp4"), face: face.map(Into::into), start: 0.0, end: 10.0, offset: None, volume: None, voice: None, cams };
        // a: 얼굴, 둘째 모니터(1번), 휴대폰(2번). b: 카메라 하나(1번). c: 아무것도 없다.
        p.clips = Some(vec![clip("a", Some("/a/f.mp4"), vec![Cam { screen: true, ..Cam::new("/a/모니터.mov", 0.25, None) }, Cam::new("/a/폰.mov", -0.5, Some("휴대폰".into()))]), clip("b", None, vec![Cam::new("/a/옆.mov", 0.0, None)]), clip("c", None, vec![])]);
        p
    }
    #[test]
    fn 화면을_채울_소스와_작은_화면의_자리를_구간마다_정한다() {
        let mut p = many();
        let scene = |l, main, cam| Scene::new("", l, main, cam);
        p.apply_scene(&scene(Layout::Pip, Some(1), Some(2)), 1.0, 2.0);
        p.apply_scene(&Scene { place: Some(Place::TopLeft), scale: Some(5.0), x: Some(-3.0), fade: Some(9.0), ..scene(Layout::Pip, Some(1), Some(2)) }, 2.0, 3.0);   // 소스는 같고 자리만 다르다
        p.apply_scene(&scene(Layout::Pip, Some(2), Some(2)), 3.0, 4.0);        // 채운 소스를 작게 또 얹으면 그 소스만 보여 준다
        p.apply_scene(&scene(Layout::ScreenOnly, Some(7), Some(0)), 4.0, 5.0);   // 없는 소스: 영상 자신
        p.apply_scene(&scene(Layout::FaceFull, Some(0), Some(1)), 5.0, 6.0);
        p.apply_scene(&scene(Layout::ScreenOnly, Some(1), None), 8.0, 22.0);   // 둘째 영상의 1번은 카메라고, 셋째 영상에는 없다
        let got: Vec<_> = p.segments().iter().map(|s| (s.start, s.end, s.layout, s.cam, s.main)).collect();
        assert_eq!(got, [(0.0, 1.0, Layout::Pip, 0, None), (1.0, 2.0, Layout::Pip, 2, Some(1)), (2.0, 3.0, Layout::Pip, 2, Some(1)), (3.0, 4.0, Layout::ScreenOnly, 2, Some(2)), (4.0, 5.0, Layout::ScreenOnly, 0, None),
            (5.0, 6.0, Layout::FaceFull, 1, Some(0)), (6.0, 8.0, Layout::Pip, 0, None), (8.0, 10.0, Layout::ScreenOnly, 0, Some(1)), (10.0, 20.0, Layout::ScreenOnly, 1, Some(1)), (20.0, 30.0, Layout::ScreenOnly, 0, None)]);
        let s = p.segments();
        assert_eq!((s[1].inset, s[1].fade), (Inset::default(), None));
        assert_eq!((s[2].inset, s[2].fade), (Inset { place: Some(Place::TopLeft), scale: Some(0.9), x: Some(0.0), y: None }, Some(2.0)), "쓸 수 있는 범위로 맞춘다");
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!((v[0].get("main"), v[0].get("place"), v[0].get("fade"), &v[2]["main"], &v[2]["place"], &v[2]["scale"], &v[2]["fade"]), (None, None, None, &serde_json::json!(1), &serde_json::json!("topLeft"), &serde_json::json!(0.9), &serde_json::json!(2.0)));
        // 0번 카메라는 적지 않고, 나머지 값은 그대로 제안에 적힌다. 영상을 옮기고 복사해도 따라간다.
        let q = p.proposals.iter().find(|q| q.start == 5.0).unwrap();
        assert_eq!((q.main, q.cam, q.origin.as_str(), q.status), (Some(0), Some(1), "manual", Status::Accepted));
        let board = p.copy_range(1.0, 3.0);
        assert_eq!(board.items.iter().map(|q| (q.main, q.cam, q.place)).collect::<Vec<_>>(), [(Some(1), Some(2), None), (Some(1), Some(2), Some(Place::TopLeft))]);
        // 자동 제안의 값도 쓰이고, 직접 지시가 그 위를 덮는다.
        let mut auto = Proposal::new(Kind::Layout, 6.0, 8.0); (auto.layout, auto.main) = (Some(Layout::ScreenOnly), Some(2));
        p.proposals.push(auto);
        assert_eq!(p.segments().iter().find(|s| s.start == 6.0).map(|s| (s.layout, s.main)), Some((Layout::ScreenOnly, Some(2))));
    }
    #[test]
    fn 장면을_여기부터_적용한다() {
        let mut p = many();
        assert_eq!((p.scene_span(3.0), p.scene_span(12.0), p.scene_span(-5.0), p.scene_span(99.0)), ((3.0, 10.0), (12.0, 20.0), (0.0, 10.0), (30.0, 30.0)), "그 영상의 끝까지");
        p.set_layout(6.0, 8.0, Layout::FaceFull, None);
        let mut auto = Proposal::new(Kind::Layout, 4.0, 5.0); auto.layout = Some(Layout::ScreenOnly);
        let mut no = Proposal::manual(Kind::Layout, 4.5, 5.0); (no.layout, no.status) = (Some(Layout::ScreenOnly), Status::Rejected);
        p.proposals.extend([auto, no]);
        assert_eq!((p.scene_span(3.0), p.scene_span(6.0), p.scene_span(7.0), p.scene_span(5.97)), ((3.0, 6.0), (6.0, 10.0), (7.0, 10.0), (5.97, 10.0)), "다음 직접 지시 앞까지. 자동 제안과 거절한 것은 세지 않는다");
        // 구간 안에서 적용하면 그 구간의 앞은 남고 뒤는 새 장면이 된다(재생하면서 바꾸기).
        let scene = Scene { fade: Some(0.0), ..Scene::new("폰 크게", Layout::FaceFull, None, Some(2)) };
        let (a, b) = p.scene_span(7.0);
        let id = p.apply_scene(&scene, a, b);
        let manual: Vec<_> = p.proposals.iter().filter(|q| q.origin == "manual" && q.active()).map(|q| (q.start, q.end, q.cam, q.fade)).collect();
        assert_eq!(manual, [(6.0, 7.0, None, None), (7.0, 10.0, Some(2), Some(0.0))]);
        assert!(p.proposals.iter().any(|q| q.id == id && q.note == "직접 지정"));
        // 한가운데에 넣으면 앞뒤가 나뉜다.
        p.apply_scene(&Scene::new("", Layout::Pip, Some(1), None), 8.0, 9.0);
        assert_eq!(p.segments().iter().filter(|s| s.start >= 6.0 && s.end <= 10.0).map(|s| (s.start, s.layout, s.cam, s.main, s.fade)).collect::<Vec<_>>(), [(6.0, Layout::FaceFull, 0, None, None), (7.0, Layout::FaceFull, 2, None, Some(0.0)), (8.0, Layout::Pip, 0, Some(1), None), (9.0, Layout::FaceFull, 2, None, Some(0.0))]);
    }
    #[test]
    fn 소스가_여럿이면_기본_장면을_만든다() {
        let p = many();
        let got: Vec<_> = p.default_scenes().iter().map(|s| (s.name.clone(), s.layout, s.main, s.cam)).collect();
        assert_eq!(got, [("화면 1 + 카메라 1".to_string(), Layout::Pip, None, None), ("화면 1".into(), Layout::ScreenOnly, None, None), ("화면 2".into(), Layout::ScreenOnly, Some(1), None), ("화면 1 + 휴대폰".into(), Layout::Pip, None, Some(2)),
            ("화면 2 + 카메라 1".into(), Layout::Pip, Some(1), None), ("화면 2 + 휴대폰".into(), Layout::Pip, Some(1), Some(2)), ("카메라 1 크게".into(), Layout::FaceFull, None, None), ("휴대폰 크게".into(), Layout::FaceFull, None, Some(2))]);
        assert!(p.default_scenes().iter().all(|s| s.id.len() == 8 && s.place.is_none() && s.fade.is_none()));
        // 화면과 카메라를 함께 보여 주는 첫 장면이 맨 앞이다. 얼굴만 있는 녹화는 셋, 소스가 하나뿐이면 없다. 많으면 아홉 개까지만 만든다.
        assert_eq!(Project::new("/a/s.mp4", Some("/a/f.mp4"), 5.0, 5.0).default_scenes().iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["화면 1 + 카메라 1", "화면 1", "카메라 1 크게"]);
        assert!(Project::new("/a/s.mp4", None, 5.0, 0.0).default_scenes().is_empty() && Project::new("project-a", None, 0.0, 0.0).default_scenes().is_empty());
        let mut big = many();
        big.clips.as_mut().unwrap()[0].cams = (0..8).map(|i| Cam { screen: i < 3, ..Cam::new(format!("/a/{i}.mov"), 0.0, None) }).collect();
        let names: Vec<_> = big.default_scenes().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["화면 1 + 카메라 1", "화면 1", "화면 2", "화면 3", "화면 4", "화면 1 + 카메라 2", "화면 1 + 카메라 3", "화면 1 + 카메라 4", "화면 1 + 카메라 5"]);
        assert_eq!(Project::source_name(&big.track()[0], Some(8)), "카메라 6");
    }
    #[test]
    fn 장면은_저장되고_없으면_적지_않는다() {
        let mut p = full(true);
        assert!(!serde_json::to_string(&p).unwrap().contains("scenes"));
        p.scenes = vec![Scene::new("화면만", Layout::ScreenOnly, Some(1), None), Scene { place: Some(Place::TopLeft), scale: Some(0.3), x: Some(0.2), y: Some(0.8), fade: Some(0.5), ..Scene::new("둘", Layout::Pip, None, Some(1)) }];
        (p.proposals[1].main, p.proposals[1].place, p.proposals[1].fade) = (Some(1), Some(Place::TopLeft), Some(0.0));
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!((v["scenes"][0].as_object().unwrap().len(), v["scenes"][1].as_object().unwrap().len(), &v["clips"][0]["cams"][0]["screen"], &v["proposals"][1]["main"]), (4, 9, &Value::Null, &serde_json::json!(1)));
        assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p.clone()));
        // 손으로 고친 파일: 범위 밖의 숫자와 너무 많은 장면, 깨진 장면.
        let mut v = v;
        v["scenes"] = (0..40).map(|i| serde_json::json!({ "id": format!("s{i}"), "name": format!(" {} ", "가".repeat(60)), "layout": "pip", "main": 99, "cam": if i == 0 { 0 } else { 99 }, "scale": 1e9, "x": -4, "y": 7, "fade": 1e9 })).chain([serde_json::json!({ "id": 3 })]).collect();
        v["proposals"][1]["main"] = 999.into();
        let q = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        let s = &q.scenes[0];
        assert_eq!((q.scenes.len(), s.name.chars().count(), s.main, s.cam, q.scenes[1].cam, s.scale, s.x, s.y, s.fade, q.proposals[1].main), (SCENES, 40, Some(CAMS), None, Some(CAMS), Some(0.9), Some(0.0), Some(1.0), Some(TURN), Some(CAMS)));
        assert!(!q.broken() && Project::load(&serde_json::to_vec(&q).unwrap()) == Some(q));
        p.scenes[0].scale = Some(f64::NAN);
        assert!(p.broken());
    }
    #[test]
    fn 바뀌는_모습은_아는_이름만_받는다() {
        let mut p = many();
        assert!(!serde_json::to_string(&p).unwrap().contains("transition") && !serde_json::to_string(&p.segments()).unwrap().contains("transition"), "정하지 않으면 적지 않는다");
        for (i, name) in TURNS.iter().enumerate() { p.apply_scene(&Scene { fade: Some(0.5), transition: Some(name.to_string()), ..Scene::new("", Layout::ScreenOnly, None, None) }, i as f64, i as f64 + 1.0); }
        p.scenes = vec![Scene { transition: Some("dip".into()), ..Scene::new("검게", Layout::Pip, None, None) }];
        let s = p.segments();
        assert_eq!(s[..4].iter().map(|s| s.transition.as_deref()).collect::<Vec<_>>(), [Some("cross"), Some("dip"), Some("slide"), Some("cut")], "구성이 같아도 바뀌는 모습이 다르면 조각이 나뉜다");
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!((&v["proposals"][1]["transition"], &v["scenes"][0]["transition"], &serde_json::to_value(&s).unwrap()[2]["transition"]), (&serde_json::json!("dip"), &serde_json::json!("dip"), &serde_json::json!("slide")));
        assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p.clone()));
        // 손으로 고친 파일의 모르는 이름은 없는 것으로 읽는다. 그 구간과 장면은 그대로 남는다.
        let mut v = v;
        (v["proposals"][0]["transition"], v["scenes"][0]["transition"]) = ("wipe".into(), "".into());
        let q = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((q.proposals.len(), q.proposals[0].transition.clone(), q.proposals[1].transition.as_deref(), q.scenes[0].transition.clone()), (p.proposals.len(), None, Some("dip"), None));
        // 저장하지 않고 넣은 값도 조각에는 아는 이름만 나온다.
        p.proposals[0].transition = Some("wipe".into());
        assert_eq!(p.segments()[0].transition, None);
    }
    fn win(src: Option<usize>, place: Option<Place>) -> Window { Window { src, place, ..Window::default() } }
    #[test]
    fn 작은_화면_여럿을_한_목록으로_읽는다() {
        let mut p = many();
        // 예전의 작은 화면 하나는 값을 채우지 않고 그대로다. 조각도 예전처럼 적힌다.
        assert_eq!(p.windows_at(&p.segments()[0]), [win(Some(0), None)]);
        assert!(!serde_json::to_string(&(&p, p.segments())).unwrap().contains("windows"));
        let more = vec![win(Some(2), None), win(None, None), win(Some(0), None), win(Some(2), Some(Place::Top)), win(Some(9), None)];
        p.apply_scene(&Scene { windows: more.clone(), ..Scene::new("", Layout::Pip, Some(1), None) }, 1.0, 2.0);
        p.apply_scene(&Scene { windows: more[..1].to_vec(), ..Scene::new("", Layout::Pip, Some(1), None) }, 2.0, 3.0);
        p.apply_scene(&Scene { windows: vec![win(Some(1), None), win(Some(2), None)], ..Scene::new("", Layout::FaceFull, None, Some(2)) }, 3.0, 4.0);
        p.apply_scene(&Scene { windows: vec![win(Some(1), None)], ..Scene::new("", Layout::ScreenOnly, None, None) }, 9.0, 22.0);
        let s = p.segments();
        assert_eq!(s.iter().map(|g| (g.start, g.windows.iter().map(|w| w.src).collect::<Vec<_>>())).collect::<Vec<_>>(), [(0.0, vec![]), (1.0, vec![Some(2), None]), (2.0, vec![Some(2)]), (3.0, vec![Some(1)]), (4.0, vec![]), (9.0, vec![Some(1)]), (10.0, vec![Some(1)]), (20.0, vec![])],
            "겹치는 것, 그 영상에 없는 것, 화면을 채운 것은 빠지고, 작은 화면이 바뀌는 곳에서 조각이 나뉜다");
        // 없는 값은 빈 구석과 첫째의 크기로 채운다.
        let sized = |src, place| Window { scale: Some(0.36), ..win(src, Some(place)) };
        assert_eq!(p.windows_at(&s[1]), [win(Some(0), None), sized(Some(2), Place::BottomLeft), sized(None, Place::TopRight)]);
        assert_eq!(p.windows_at(&s[3]), [sized(Some(1), Place::BottomRight)]);
        // 첫째가 왼쪽 위에 끌려 가 있으면 오른쪽 아래부터, 정해 둔 구석은 비켜서 놓는다.
        (p.settings.pip_x, p.settings.pip_y) = (Some(0.2), Some(0.2));
        assert_eq!(p.windows_at(&s[1])[1..].iter().map(|w| w.place).collect::<Vec<_>>(), [Some(Place::BottomRight), Some(Place::BottomLeft)]);
        let l = windows_of(Layout::Pip, 0, None, &Inset { scale: Some(0.2), ..Inset::default() }, &[win(Some(1), None), win(Some(2), Some(Place::BottomRight)), Window { x: Some(0.9), y: Some(0.1), ..win(Some(3), None) }, win(Some(4), None)], &Settings::default());
        assert_eq!(l.iter().map(|w| (w.src, w.place, w.scale)).collect::<Vec<_>>(), [(Some(0), None, Some(0.2)), (Some(1), Some(Place::BottomLeft), Some(0.2)), (Some(2), Some(Place::BottomRight), Some(0.2)), (Some(3), None, Some(0.2))], "네 개까지");
        // 저장하고 읽어도 같다. 너무 많거나 범위 밖이면 다듬고, 숫자가 아닌 값은 저장하지 않는다.
        p.scenes = vec![Scene { windows: more[..2].to_vec(), ..Scene::new("여럿", Layout::Pip, None, None) }];
        assert_eq!(Project::load(&serde_json::to_vec(&p).unwrap()), Some(p.clone()).map(|mut p| { for q in &mut p.proposals { Window::tidy(&mut q.windows); } p }));
        let mut v = serde_json::to_value(&p).unwrap();
        v["scenes"][0]["windows"] = (0..9).map(|i| serde_json::json!({ "src": i, "scale": 99, "x": -4 })).collect();
        let q = Project::load(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!((q.scenes[0].windows.len(), q.scenes[0].windows[0]), (WINDOWS, Window { src: Some(0), scale: Some(0.9), x: Some(0.0), ..Window::default() }));
        p.scenes[0].windows[0].x = Some(f64::NAN);
        assert!(p.broken());
        // 영상을 옮기고 복사해도 따라간다.
        assert_eq!(q.copy_range(1.0, 2.0).items[0].windows.len(), q.proposals[0].windows.len());
    }
    #[test]
    fn 작은_화면이_없는_예전_파일은_한_글자도_바뀌지_않는다() {
        let mut p = full(true);
        p.scenes = vec![Scene { place: Some(Place::TopLeft), ..Scene::new("둘", Layout::Pip, None, Some(1)) }];
        let text = serde_json::to_string(&p).unwrap();
        assert!(!text.contains("windows"));
        assert_eq!(serde_json::to_string(&Project::load(text.as_bytes()).unwrap()).unwrap(), text);
    }
    #[test]
    fn 소스마다_가득과_작은_창과_숨김을_고른다() {
        let shown = |p: &Project, t: f64| { let s = p.segments(); let g = s.iter().find(|g| t >= g.start && t < g.end).unwrap().clone(); (if g.layout == Layout::FaceFull { Some(g.cam) } else { g.main }, p.windows_at(&g).iter().map(|w| w.src).collect::<Vec<_>>()) };
        let none = Inset::default();
        let mut p = many();
        let set = |p: &mut Project, src, show| p.set_source(1.0, 5.0, src, show, &none).unwrap();
        assert_eq!(shown(&p, 2.0), (None, vec![Some(0)]));
        // 이미 그런 곳은 건드리지 않는다.
        assert!(!set(&mut p, None, Show::Full) && !set(&mut p, Some(1), Show::Hidden) && p.proposals.is_empty());
        // 둘째 모니터를 가득: 영상 자신은 숨고 얼굴은 그대로다. 구간 밖은 바뀌지 않는다.
        assert!(set(&mut p, Some(1), Show::Full));
        assert_eq!((shown(&p, 2.0), shown(&p, 6.0)), ((Some(1), vec![Some(0)]), (None, vec![Some(0)])));
        assert_eq!((p.proposals.len(), p.proposals[0].place, p.proposals[0].scale), (1, None, None), "얼굴은 계속 전체 설정을 따른다");
        // 창을 더한다. 영상 자신도 창이 될 수 있다.
        set(&mut p, Some(2), Show::Window); set(&mut p, None, Show::Window);
        assert_eq!(shown(&p, 2.0), (Some(1), vec![Some(0), Some(2), None]));
        let at = |p: &Project| p.windows_at(&p.segments()[1]).iter().map(|w| (w.src, w.place)).collect::<Vec<_>>();
        assert_eq!(at(&p), [(Some(0), None), (Some(2), Some(Place::BottomLeft)), (None, Some(Place::TopRight))]);
        // 첫째를 숨겨도 나머지는 제자리다.
        set(&mut p, Some(0), Show::Hidden);
        assert_eq!(at(&p), [(Some(2), Some(Place::BottomLeft)), (None, Some(Place::TopRight))]);
        // 가득인 것을 숨기면 영상 자신이 채운다. 영상 자신을 숨기면 보이던 작은 화면이, 그것도 없으면 첫 소스가 채운다.
        set(&mut p, Some(1), Show::Hidden);
        assert_eq!(shown(&p, 2.0), (None, vec![Some(2)]));
        set(&mut p, None, Show::Hidden);
        assert_eq!((shown(&p, 2.0), p.segments()[1].layout), ((Some(2), vec![]), Layout::FaceFull), "카메라가 채우면 얼굴 크게다");
        set(&mut p, Some(2), Show::Hidden); set(&mut p, None, Show::Hidden);
        assert_eq!(shown(&p, 2.0), (Some(0), vec![]));
        // 가득인 것을 작은 창으로 바꾸면 영상 자신이 채운다.
        set(&mut p, Some(0), Show::Window);
        assert_eq!(shown(&p, 2.0), (None, vec![Some(0)]));
        // 자리와 크기를 함께 정한다. 이미 창이면 그 값만 바뀐다.
        p.set_source(1.0, 5.0, Some(0), Show::Window, &Inset { place: Some(Place::TopLeft), scale: Some(0.5), x: None, y: None }).unwrap();
        p.set_source(1.0, 5.0, Some(0), Show::Window, &Inset { x: Some(0.3), ..none }).unwrap();
        assert_eq!(p.windows_at(&p.segments()[1]), [Window { src: Some(0), place: Some(Place::TopLeft), scale: Some(0.5), x: Some(0.3), y: None }]);
        // 얼굴 설정을 따르던 창이 다른 창 뒤로 가도 자리를 잃지 않는다.
        let mut q = many();
        (q.settings.pip_x, q.settings.pip_y) = (Some(0.3), Some(0.4));
        q.set_source(0.0, 5.0, Some(2), Show::Full, &none).unwrap();
        assert_eq!(q.windows_at(&q.segments()[0]), [Window { src: Some(0), place: None, scale: Some(0.36), x: Some(0.3), y: Some(0.4) }]);
        // 구성이 바뀌는 구간이면 저마다의 구성 위에서 바꾸고, 그 소스가 없는 영상은 건너뛴다.
        let mut q = many();
        q.apply_scene(&Scene { fade: Some(1.0), ..Scene::new("", Layout::ScreenOnly, None, None) }, 2.0, 4.0);
        q.set_source(1.0, 15.0, Some(2), Show::Window, &none).unwrap();
        assert_eq!([1.5, 3.0, 5.0, 12.0].map(|t| shown(&q, t)), [(None, vec![Some(0), Some(2)]), (None, vec![Some(2)]), (None, vec![Some(0), Some(2)]), (None, vec![Some(1)])]);
        assert_eq!(q.segments().iter().find(|s| s.start == 2.0).unwrap().fade, Some(1.0), "바뀌는 시간은 남는다");
        assert!(q.proposals.iter().all(|x| x.end <= 10.0));
        // 네 개까지 띄운다. 넘치면 아무것도 바꾸지 않는다.
        let mut q = many();
        q.clips.as_mut().unwrap()[0].cams = (0..6).map(|i| Cam::new(format!("/a/{i}.mov"), 0.0, None)).collect();
        for n in 1..4 { q.set_source(0.0, 5.0, Some(n), Show::Window, &none).unwrap(); }
        let was = q.clone();
        assert!(q.set_source(0.0, 5.0, Some(4), Show::Window, &none).unwrap_err().contains("4개까지") && q == was);
        assert!(q.set_source(0.0, 5.0, Some(4), Show::Full, &none).unwrap() && shown(&q, 1.0) == (Some(4), vec![Some(0), Some(1), Some(2), Some(3)]));
        // 아무렇게나 눌러도 가득은 늘 하나고, 빈 화면이 되지 않는다.
        let mut r = 7u64;
        for _ in 0..500 {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let n = |k: u64, m: u64| ((r >> k) % m) as usize;
            let (a, src, show) = (n(20, 80) as f64 / 10.0, [None, Some(0), Some(1), Some(2)][n(30, 4)], [Show::Full, Show::Window, Show::Hidden][n(40, 3)]);
            p.set_source(a, a + 2.0, src, show, &none).unwrap();
            let (full, wins) = shown(&p, a + 1.0);
            let state = if full == src { Show::Full } else if wins.contains(&src) { Show::Window } else { Show::Hidden };
            assert!(state == show && !wins.contains(&full), "{src:?} {show:?} {full:?} {wins:?}");
        }
    }
    #[test]
    fn 촬영_중에_바꾼_장면은_승인해야_들어간다() {
        let mut p = many();
        let scene = |l, cam| Scene::new("", l, None, cam);
        p.proposals.push(Proposal::scene(&scene(Layout::ScreenOnly, None), LIVE, Status::Accepted, 0.0, 30.0));
        p.proposals.push(Proposal::scene(&scene(Layout::FaceFull, Some(2)), LIVE, Status::Pending, 3.0, 6.0));
        let mut auto = Proposal::new(Kind::Layout, 5.0, 8.0); auto.layout = Some(Layout::Pip);
        p.proposals.push(auto);
        let look = |p: &Project| p.segments().iter().take_while(|s| s.start < 10.0).map(|s| (s.start, s.layout)).collect::<Vec<_>>();
        assert_eq!(look(&p), [(0.0, Layout::ScreenOnly), (5.0, Layout::Pip), (8.0, Layout::ScreenOnly)]);
        assert_eq!((p.scene_span(1.0), p.take_live(), p.take_live(), p.scene_span(1.0)), ((1.0, 10.0), 1, 0, (1.0, 3.0)));
        assert_eq!(look(&p), [(0.0, Layout::ScreenOnly), (3.0, Layout::FaceFull), (6.0, Layout::Pip), (8.0, Layout::ScreenOnly)]);
        p.review(Status::Pending, |q| q.start == 3.0);
        assert_eq!(look(&p).len(), 3, "다시 대기로 돌리면 빠진다");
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
