//! 앱의 상태. 화면, MCP, 앱 안의 AI가 모두 여기 하나를 함께 쓴다.
use crate::{mcp::Door, prefs::Prefs, projects::{self, Card}};
use duocut_ai::Config;
use duocut_core::{analysis::{self, Files}, transcript::Token, Clipboard, History, Kind, Project, Segment};
use duocut_engine::{Engine, Native, Probe};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, fs::DirEntry, path::{Path, PathBuf}, sync::{Arc, Mutex, MutexGuard, OnceLock}, time::SystemTime};
use unicode_normalization::UnicodeNormalization;

pub use crate::log::add as log;

pub type Res<T> = Result<T, String>;

#[derive(Default)]
/// part: 쓰고 있는 파일. 도중에 앱을 끄면 지운다.
/// label: 촬영 뒤에 만들어 두는 영상이면 그 이름
pub struct Export { pub progress: Option<f64>, pub part: Option<String>, pub last: Option<String>, pub error: Option<String>, pub seconds: f64, pub to: Option<crate::remote::Room>, pub label: Option<String> }

/// 파일이 그대로인지 보는 표시: 바뀐 때와 크기. 없는 파일이면 None.
pub type Stamp = Option<(SystemTime, u64)>;
pub fn stamp_of(f: &Path) -> Stamp { f.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len()))) }

/// 편집을 저장하는 폴더에 대해 기억하는 것
pub struct Saves {
    /// 편집마다 저장한 파일의 자리. 같은 이름의 녹화가 둘 이상이면 이름이 달라서 한 번 찾은 것을 기억한다.
    pub at: HashMap<String, PathBuf>,
    /// 파일마다 추려 둔 내용(읽지 못했으면 None). 파일이 그대로면 다시 읽지 않는다.
    pub cards: HashMap<PathBuf, (Stamp, Option<Arc<Card>>)>,
    /// 이 앱이 쓴 그대로인 파일들(쓴 다음의 표시). 그 밖의 것은 덮어쓰기 전에 무엇이 들었는지 본다.
    pub kept: HashMap<PathBuf, Stamp>,
    /// 열린 편집을 저장하지 못했으면 그 까닭. 고친 내용이 앱 안에만 있다는 뜻이다.
    failed: Option<String>,
    /// 공개하기 전에 있던 맥 전용 앱(DuoCut 1)의 편집 폴더. 읽기만 한다.
    pub old: PathBuf,
}
impl Default for Saves { fn default() -> Self { Saves { at: HashMap::new(), cards: HashMap::new(), kept: HashMap::new(), failed: None, old: projects::old_dir() } } }

/// 파일에서 읽은 정보. 그 파일이 바뀌면 다시 읽게, 마지막으로 본 표시를 함께 둔다.
#[derive(Default)]
struct Probes { seen: HashMap<String, Stamp>, known: HashMap<String, Probe> }

pub struct Core {
    pub engine: Native,
    hist: Mutex<History>,
    files: Mutex<Files>,
    strips: Mutex<HashMap<String, Vec<String>>>,
    drawing: Mutex<()>,   // 그림 띠와 소리 크기는 한 번에 한 파일씩 읽는다
    thumbs: Mutex<HashMap<String, String>>,
    probes: Mutex<Probes>,
    pub board: Mutex<Clipboard>,
    pub jobs: Mutex<Vec<crate::make::Job>>,
    pub asks: crate::asks::Asks,
    /// AI가 바꾸기 직전의 편집. "AI가 한 일 되돌리기"에 쓴다.
    pub before_ai: Mutex<Option<Project>>,
    pub export: Mutex<Export>,
    pub ai: Mutex<Config>,
    /// 바깥 AI가 마지막으로 본 편집(열린 것이 없었으면 안쪽이 None). 아직 아무것도 보지 않았으면 None.
    pub seen: Mutex<Option<Option<String>>>,
    /// 지금 보고 있는 시간(타임라인 초)과 화면에서 고른 것
    pub at: Mutex<(f64, Value)>,
    busy: Mutex<Option<String>>,
    /// 저장한 파일들
    pub files_of: Mutex<Saves>,
    pub data: PathBuf,
    /// 폴더와 스위치(설정 > 일반)
    pub prefs: Mutex<Prefs>,
    /// 명령줄 AI와 바깥 AI가 들어오는 문
    pub door: Door,
    /// 앱 안의 AI와 나누는 대화. 화면과 메신저가 함께 쓴다.
    pub talk: crate::talk::Talk,
    /// 메신저(텔레그램, 디스코드) 연결
    pub remote: crate::remote::Remote,
    pub tube: crate::youtube::Tube,
    pub insta: crate::insta::Insta,
    /// 녹음하고 있는 파일과, 시작할 때 열려 있던 편집
    pub taking: Mutex<Option<(PathBuf, String)>>,
    /// 앱 안에서 하는 촬영
    pub capture: Mutex<crate::capture::Live>,
    /// 바뀐 것을 알린다: ("state" | "seek" | "ai" | …, 내용)
    pub emit: Box<dyn Fn(&str, Value) + Send + Sync>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn file_name(p: &str) -> String { Path::new(p).file_name().map(|n| n.to_string_lossy().nfc().collect()).unwrap_or_default() }
/// 편집 파일의 이름에 쓸 녹화 이름. 파일 이름은 255자까지라서, 뒤에 붙는 표시와 확장자의 자리를 남긴다.
pub fn short_name(p: &str) -> String { let mut n = 0; file_name(p).chars().take_while(|c| { n += c.len_utf16(); n <= 200 }).collect() }

/// "분석 중" 표시. 끝나면 저절로 지워지고, 이미 하는 일이 있으면 새로 시작하지 않는다.
pub struct Busy<'a>(&'a Core);
impl Drop for Busy<'_> { fn drop(&mut self) { *lock(&self.0.busy) = None; self.0.changed(); } }

impl Core {
    pub fn new(data: PathBuf, emit: Box<dyn Fn(&str, Value) + Send + Sync>) -> Self {
        let _ = std::fs::create_dir_all(data.join("projects"));
        let _ = std::fs::create_dir_all(data.join("ai"));
        let (mut ai, prefs, engine) = (Config::load(&data.join("ai.json")), Prefs::load(&data), Native::default());
        if !cfg!(test) { ai.settle(|n| duocut_ai::find_program(n).is_some()); }
        // 엔진이 만드는 파일의 자리는 프로그램에 하나뿐이다. 시험은 저마다 폴더를 만들고 지우므로, 함께 쓰는 곳을 따로 준다.
        engine.home(&if cfg!(test) { std::env::temp_dir().join("duocut-test-home") } else { data.clone() }.to_string_lossy());
        let _ = PICTURES.set(engine.pictures());
        let door = Door::default();
        // DUOCUT_MCP=1은 이번에만 켠다(자동 시험용). 설정은 바꾸지 않는다.
        if prefs.outside || std::env::var_os("DUOCUT_MCP").is_some_and(|v| v == "1") { if let Err(e) = door.open(&data, true, false) { log(&format!("바깥 연결: {e}")); } }
        let (remote, tube, insta) = (crate::remote::Remote::load(&data), crate::youtube::Tube::load(&data), crate::insta::Insta::load(&data));
        Core { engine, hist: Default::default(), files: Default::default(), strips: Default::default(), drawing: Default::default(), thumbs: Default::default(), probes: Default::default(),
            board: Default::default(), jobs: Default::default(), asks: Default::default(), before_ai: Default::default(), export: Default::default(), ai: Mutex::new(ai), seen: Default::default(), at: Mutex::new((0.0, Value::Null)), busy: Default::default(),
            files_of: Default::default(), prefs: Mutex::new(prefs), door, talk: Default::default(), remote, tube, insta, taking: Default::default(), capture: Default::default(), data, emit }
    }
    pub fn busy(&self, what: &str) -> Res<Busy<'_>> {
        let mut b = lock(&self.busy);
        if let Some(x) = &*b { return Err(format!("지금 다른 일을 하고 있습니다: {x}")); }
        *b = Some(what.into());
        drop(b);
        (self.emit)("busy", json!(what));
        Ok(Busy(self))
    }
    pub fn step(&self, what: &str) { if let Some(b) = lock(&self.busy).as_mut() { *b = what.into(); } (self.emit)("busy", json!(what)); }

    pub fn project(&self) -> Option<Project> { lock(&self.hist).project.clone() }
    pub fn need(&self) -> Res<Project> { self.project().ok_or("열린 영상이 없습니다".into()) }

    /// 이 녹화(또는 프로젝트)의 편집을 저장하는 파일. 보통은 "녹화 이름.json"이고,
    /// 이름이 같은 다른 녹화(카메라 파일은 폴더마다 이름이 겹친다)의 편집이 그 자리에 있으면 경로로 만든 표시를 붙인다.
    /// 녹화를 옮겨도 파일 이름의 표시는 예전 경로의 것으로 남으므로, 저장된 것은 이름이 아니라 그 안에 적힌 녹화의 자리로 찾는다.
    pub fn file(&self, screen: &str) -> PathBuf {
        let k = key_of(screen);
        if let Some(f) = lock(&self.files_of).at.get(&k) { return f.clone(); }
        if let Some(c) = projects::saved(self).remove(&k) { lock(&self.files_of).at.insert(k, c.file.clone()); return c.file.clone(); }
        // 아직 저장하지 않은 자리는 기억하지 않는다. 그 사이에 이름이 같은 다른 녹화가 먼저 차지할 수 있다.
        // 이미 있는 파일은 다른 녹화의 편집이거나 읽지 못한 것이다. 어느 쪽이든 덮어쓰지 않게 빈 이름을 찾는다.
        let (dir, name, m) = (self.data.join("projects"), short_name(screen), mark(&k));
        (0..).map(|n| dir.join(match n { 0 => format!("{name}.json"), 1 => format!("{name}-{m:08x}.json"), _ => format!("{name}-{m:08x}-{n}.json") })).find(|f| !f.exists()).unwrap()
    }
    pub fn forget(&self, screen: &str) { lock(&self.files_of).at.remove(&key_of(screen)); }
    pub fn save(&self, p: &Project) -> Res<()> { self.save_to(&self.file(&p.screen_path), p) }
    /// 정해 준 파일에 저장한다. 녹화가 옮겨졌으면 하던 파일에 새 자리를 적는 것이고, 그 파일은 이제 새 자리의 것이 된다.
    pub fn save_to(&self, f: &Path, p: &Project) -> Res<()> {
        let no = |e: String| format!("편집을 저장하지 못했습니다: {e}");
        let d = serde_json::to_vec(p).map_err(|e| no(e.to_string()))?;
        projects::spare(self, f).map_err(no)?;
        crate::prefs::write(f, &d).map_err(|e| no(crate::prefs::why(&e)))?;
        let mut s = lock(&self.files_of);
        s.kept.insert(f.into(), stamp_of(f));
        s.cards.remove(f);
        s.at.retain(|_, x| x != f);
        s.at.insert(key_of(&p.screen_path), f.into());
        Ok(())
    }
    /// 열린 편집을 저장한다. 못 했으면 기억해 두고, 다음에 바꿀 때와 닫을 때와 끌 때 다시 해 본다.
    fn hold(&self, p: &Project) -> Res<()> {
        let r = self.save(p);
        let was = std::mem::replace(&mut lock(&self.files_of).failed, r.clone().err());
        if let (Err(e), None) = (&r, was) { log(e); (self.emit)("error", json!(format!("{e}\n고친 내용은 아직 이 창에만 있습니다. 창을 닫지 말고, 까닭을 푼 다음 위쪽의 '다시 저장'을 눌러 주세요."))); }
        r
    }
    /// 열린 편집을 저장하지 못한 까닭
    fn failed(&self) -> Option<String> { lock(&self.files_of).failed.clone() }
    /// 저장하지 못한 편집이 있으면 다시 저장해 본다.
    pub fn flush(&self) -> Res<()> {
        let h = lock(&self.hist);
        if self.failed().is_none() { return Ok(()); }
        h.project.as_ref().map_or(Ok(()), |p| self.hold(p))
    }
    pub fn changed(&self) { (self.emit)("state", Value::Null); }

    /// 편집을 바꾸는 유일한 통로. 바뀌었으면 저장하고 알린다.
    pub fn edit(&self, f: impl FnOnce(&mut Project)) -> Res<bool> {
        let mut h = lock(&self.hist);
        let f = crate::talk::minding(&h, f)?;   // 멈춘 도구의 늦은 결과는 넣지 않는다
        let done = h.mutate(f)?;
        if done { let _ = self.hold(h.project.as_ref().unwrap()); }
        drop(h);
        if done { self.talk.also(); self.changed(); }
        Ok(done)
    }
    /// 편집에서 셈해 낸 것을 적어 넣는다. 사람이 바꾼 것이 아니라서 되돌리기 단계는 만들지 않는다. 그 사이에 다른 편집을 열었으면 하지 않는다.
    pub fn amend(&self, was: &Project, f: impl FnOnce(&mut Project)) {
        let mut h = lock(&self.hist);
        let Some(p) = h.project.as_mut().filter(|p| p.screen_path == was.screen_path) else { return };
        f(p);
        let _ = self.hold(p);
        drop(h);
        self.changed();
    }
    /// 읽어 둔 소리 크기(트랙마다)
    pub fn loud(&self, path: &str) -> Option<Vec<Vec<f32>>> { lock(&self.files).db.get(path).cloned() }
    /// 오래 걸린 일을 마치고 바꿀 때. 그 사이에 다른 영상을 열었거나 순서를 바꿨으면 그만둔다.
    pub fn edit_same(&self, was: &Project, f: impl FnOnce(&mut Project)) -> Res<bool> {
        if self.project().is_none_or(|p| p.screen_path != was.screen_path || p.track() != was.track()) { return Err("그 사이에 영상이 바뀌어서 적용하지 않았습니다".into()); }
        self.edit(f)
    }
    /// 직접 만든 프로젝트라면 `to`초까지 빈 화면을 늘린 뒤 바꾼다.
    pub fn edit_grow(&self, to: f64, f: impl FnOnce(&mut Project)) -> Res<bool> {
        let p = self.need()?;
        if !p.standalone() || to <= p.duration + 0.01 { return self.edit(f); }
        let blank = self.engine.blank(&color(&p))?;
        self.edit(|p| { p.grow(to, &blank); f(p) })
    }
    /// 파일마다 기억해 둔 것(길이, 소리 크기, 그림)은 그 파일이 그대로일 때만 맞다. 바뀌었거나, 없던 파일이 생겼으면 잊고 다시 읽게 한다.
    fn fresh(&self, path: &str) {
        let now = stamp_of(Path::new(path));
        let mut p = lock(&self.probes);
        if p.seen.insert(path.into(), now).is_none_or(|was| was.is_some() && was == now) { return; }
        p.known.remove(path);
        drop(p);
        lock(&self.thumbs).remove(path);
        lock(&self.strips).remove(path);
        let mut f = lock(&self.files);
        f.db.remove(path); f.activity.remove(path);
    }
    /// 파일 정보. 한 번 읽은 것은 그 파일이 바뀔 때까지 기억한다.
    pub fn probe(&self, path: &str) -> Res<Probe> { self.fresh(path); self.known(path) }
    /// 기억해 둔 파일 정보. 화면을 그릴 때마다 디스크를 보지 않으려고, 파일이 바뀌었는지는 묻지 않는다.
    fn known(&self, path: &str) -> Res<Probe> {
        if let Some(p) = lock(&self.probes).known.get(path) { return Ok(p.clone()); }
        let (now, x) = (stamp_of(Path::new(path)), self.engine.probe(path)?);
        let mut p = lock(&self.probes);
        p.seen.entry(path.into()).or_insert(now);
        p.known.insert(path.into(), x.clone());
        Ok(x)
    }
    /// 소스 하나의 t초 그림. 소스 띠가 재생 위치의 모습을 보여 줄 때 쓴다(화면 쪽에서 기억해 둔다).
    pub fn thumb_at(&self, path: &str, t: f64) -> Res<String> { self.engine.thumb(path, t.max(0.0), 200.0) }
    pub fn thumb(&self, path: &str) -> Res<String> {
        self.fresh(path);
        if let Some(t) = lock(&self.thumbs).get(path) { return Ok(t.clone()); }
        let t = self.engine.thumb(path, 2.0, 240.0)?;
        lock(&self.thumbs).insert(path.into(), t.clone());
        Ok(t)
    }
    /// AI가 일을 시작하기 전의 편집으로 돌아간다. 되돌리기로 취소할 수 있다.
    pub fn undo_ai(&self) -> Res<()> {
        let was = lock(&self.before_ai).take().ok_or("되돌릴 AI 작업이 없습니다")?;
        if self.project().is_none_or(|p| p.screen_path != was.screen_path) { return Err("그 사이에 다른 영상을 열었습니다".into()); }
        self.edit(|p| *p = was)?;
        Ok(())
    }
    pub fn undo(&self, back: bool) -> Res<()> {
        let mut h = lock(&self.hist);
        if !(if back { h.undo() } else { h.redo() }) { return Err(if back { "되돌릴 것이 없습니다" } else { "다시 할 것이 없습니다" }.into()); }
        let _ = self.hold(h.project.as_ref().unwrap());
        drop(h);
        self.talk.also();
        self.changed();
        Ok(())
    }

    /// 녹화 폴더와 바로 아래 폴더의 영상을 새것부터 300개까지 준다. 이름에 얼굴이라는 표시가 있고 찍은 시각이 3초 안으로 같으면 짝으로 묶는다.
    /// more: 오래되어 뺀 영상의 수, folders: 오래되어 열어 보지 않은 폴더의 수, folderMissing: 폴더가 없거나 열 수 없는지, leftOut: 이 컴퓨터에서 열 수 없는 형식(mkv 등)이라 뺀 영상의 수
    pub fn recorded(&self) -> Value {
        let (root, (files, folders)) = (self.recordings(), self.look());
        let of = |e: &DirEntry| e.file_name().to_string_lossy().to_string();
        let left = files.iter().map(of).filter(|n| !is_video(n) && ext(n, FOREIGN)).count();
        let files: Vec<DirEntry> = files.into_iter().filter(|e| is_video(&of(e))).collect();
        let all: Vec<Shot> = files.iter().map(|e| Shot::new(e.path())).collect();
        let (pair, saved, own) = (pairs(&all), projects::saved(self), owners(&all));
        // 얼굴 영상과, 앱에서 함께 찍은 다른 카메라 영상(카메라2…)은 제 녹화에 딸려 보인다.
        let faces: HashSet<usize> = pair.iter().flatten().copied().chain(own.iter().enumerate().filter(|x| x.1.is_some()).map(|x| x.0)).collect();
        let more = |i: usize| own.iter().filter(|o| **o == Some(i)).count();
        let mut show: Vec<(SystemTime, usize)> = files.iter().enumerate().filter(|(i, _)| !faces.contains(i)).filter_map(|(i, e)| Some((made(e)?, i))).collect();
        show.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| all[b.1].name.cmp(&all[a.1].name)));
        let list: Vec<Value> = show.iter().take(300).map(|&(_, i)| { let s = &all[i];
            json!({ "screen": s.path, "face": pair[i].map(|f| &all[f].path), "cameras": more(i), "name": s.name, "folder": s.path.parent().filter(|d| *d != root).map(|d| file_name(&d.to_string_lossy())), "edited": saved.contains_key(&key_of(&s.path.to_string_lossy())) })
        }).collect();
        json!({ "more": show.len() - list.len(), "recordings": list, "folder": root, "folderMissing": std::fs::read_dir(&root).is_err(), "folders": folders, "leftOut": left })
    }
    pub fn scan(&self) -> Vec<Value> { self.recorded()["recordings"].as_array().cloned().unwrap_or_default() }

    /// 녹화 폴더에서 이 화면 영상들과 함께 찍은 얼굴 영상을 찾는다. 영상이 여럿이어도 폴더는 한 번만 훑는다.
    pub fn partners(&self, screens: &[String]) -> Vec<Option<String>> {
        let root = key_of(&self.recordings().to_string_lossy());
        if !screens.iter().any(|s| key_of(s).starts_with(&root)) { return vec![None; screens.len()]; }
        let all: Vec<Shot> = self.look().0.iter().map(|e| e.path()).filter(|p| is_video(&p.to_string_lossy())).map(Shot::new).collect();
        let (pair, at) = (pairs(&all), all.iter().enumerate().map(|(i, s)| (key_of(&s.path.to_string_lossy()), i)).collect::<HashMap<_, _>>());
        screens.iter().map(|s| { let f = pair[*at.get(&key_of(s))?]?; Some(all[f].path.to_string_lossy().to_string()).filter(|f| Path::new(f).is_file()) }).collect()
    }
    pub fn partner(&self, screen: &str) -> Option<String> { self.partners(&[screen.into()]).remove(0) }
    /// 녹화 폴더에서 이 영상과 함께 찍은 다른 카메라 영상들(카메라2, 카메라3…)을 번호 차례로 찾는다. 앱에서 찍은 녹화에만 있다.
    /// 다른 모니터를 찍은 영상(화면2, 화면3…)이 먼저고 카메라가 그 뒤다. 촬영을 마치고 바로 열 때(capture.rs)와 같은 차례다. (파일, 화면을 찍은 것인가, 이름의 번호)
    pub fn cameras(&self, screen: &str) -> Vec<(String, bool, usize)> {
        if !key_of(screen).starts_with(&key_of(&self.recordings().to_string_lossy())) { return vec![]; }
        let all: Vec<Shot> = self.look().0.iter().map(|e| e.path()).filter(|p| is_video(&p.to_string_lossy())).map(Shot::new).collect();
        let Some(me) = all.iter().position(|s| key_of(&s.path.to_string_lossy()) == key_of(screen)) else { return vec![] };
        let mut found: Vec<(bool, usize, String)> = owners(&all).iter().enumerate().filter(|x| *x.1 == Some(me)).map(|(i, _)| (!all[i].second, all[i].cam.unwrap_or(0), all[i].path.to_string_lossy().to_string())).filter(|f| Path::new(&f.2).is_file()).collect();
        found.sort();
        found.into_iter().map(|f| (f.2, !f.0, f.1)).take(duocut_core::CAMS).collect()
    }

    /// 녹화 폴더와 바로 아래 폴더를 한 번 훑는다. 아래 폴더가 많으면 최근에 바뀐 40개만 연다. (파일들, 열지 않은 폴더의 수)
    fn look(&self) -> (Vec<DirEntry>, usize) {
        // 앱이 만든 것을 모으는 폴더와 다른 편집기의 보관함 묶음은 녹화가 아니다. 내보낼 폴더를 바꿨어도 처음 폴더에는 예전에 내보낸 것이 남아 있다.
        let (root, ours) = (self.recordings(), [self.exports(), self.assets(), crate::prefs::movies("DuoCut")]);
        let (mut below, mut files) = entries(&root);
        // 맥의 동영상 폴더에 있는 TV는 애플 TV 앱의 보관함이다. 열어 보면 맥이 허락을 묻는다.
        let tv = root.join("TV");
        below.retain(|e| { let p = e.path(); p != tv && !ours.contains(&p) && !ext(&p.to_string_lossy(), &["fcpbundle", "imovielibrary", "photoslibrary", "tvlibrary", "theater", "app"]) });
        below.sort_by_cached_key(|e| std::cmp::Reverse(e.path().metadata().and_then(|m| m.modified()).ok()));
        files.extend(below.iter().take(40).flat_map(|e| entries(&e.path()).1));
        (files, below.len().saturating_sub(40))
    }

    /// 녹화나 프로젝트를 연다. 저장된 편집이 있으면 이어서 연다. 사용자가 알아야 할 일은 답에도 적고 화면에도 띄운다.
    pub fn open(&self, screen: &str, face: Option<&str>) -> Res<String> {
        let own = screen.starts_with("project-");
        if let Some(f) = face.filter(|f| !f.is_empty() && !Path::new(f).is_file()) { return Err(format!("파일이 없습니다: {f}")); }
        self.flush().map_err(|e| format!("{e}. 고친 내용을 잃지 않게 다른 것을 열지 않았습니다"))?;
        let mut said: Vec<String> = vec![];
        let here = self.project().filter(|p| key_of(&p.screen_path) == key_of(screen));
        let open = here.is_some();   // 이미 열려 있으면 다시 열지 않는다. 다시 열면 되돌리기 기록이 사라진다
        let mut fresh = false;   // 이번에 처음 만든 편집인가. 소스가 여럿이면 기본 장면을 한 번 만들어 둔다
        let (mut p, mut note) = match here { Some(p) => { crate::talk::opening(&p)?; (p, "이미 열려 있습니다".to_string()) } None => { let (p, note, new) = self.find(screen, &mut said)?; fresh = new; (p, note) } };
        // 얼굴: 고른 것이 있으면 그것을, 말하지 않았으면 얼굴 없이 열었던 녹화에 한해 녹화 폴더의 짝을 붙인다. 빈 글자는 하던 대로 열라는 뜻이다.
        let bare = !own && p.clips.is_none() && p.face_path.is_none();
        let mut wear = match face { Some(f) => Some(f.to_string()).filter(|f| !own && !f.is_empty() && p.face_path.as_ref().is_none_or(|x| key_of(x) != key_of(f))), None if bare => self.partner(screen), None => None };
        let mut length = 0.0;
        if let Some(f) = wear.clone() {
            match self.face(&f) {
                Ok(n) => length = n,
                Err(e) if face.is_some() => return Err(e),
                // 저절로 찾은 얼굴 영상이 깨졌다고 멀쩡한 녹화까지 못 열게 하지 않는다.
                Err(_) => { wear = None; if !open { said.push(format!("얼굴 영상을 읽지 못해 빼고 열었습니다: {}", file_name(&f))); } }
            }
        }
        if !open {
            if let Some(f) = wear.take_if(|_| bare) { put_face(&mut p, &f, length); }
            if let Some(d) = Some(screen).filter(|_| !own).and_then(|s| self.probe(s).ok()).map(|x| x.duration).filter(|d| *d > 0.1) {
                // 녹화가 끝나기 전에 열었거나, 같은 자리에 다른 파일이 들어온 것이다(카메라는 메모리 카드를 비우면 같은 이름을 다시 쓴다). 자르지 않은 편집은 파일의 길이를 따른다.
                let was = if p.clips.is_none() { p.duration } else { p.screen_duration.unwrap_or(d) };
                if (was - d).abs() > 0.1 { said.push(format!("녹화 파일의 길이가 {was:.1}초에서 {d:.1}초로 바뀌었습니다. {}", if p.clips.is_none() && p.proposals.is_empty() { "새 길이에 맞췄습니다" } else { "다른 녹화로 바뀐 것이 아닌지, 자른 곳과 자막이 맞는지 확인해 주세요" })); }
                if p.clips.is_none() { p.duration = d; }
                p.screen_duration = Some(d);
            }
            // 지워진 빈 화면 파일은 다시 만들고 새 자리를 적는다.
            for c in p.clips.iter_mut().flatten() { if let Some(h) = blank_color(&c.path).filter(|_| !Path::new(&c.path).is_file()) { if let Ok(f) = self.engine.blank(&h) { c.path = f; } } }
            said.extend(projects::lost(&p));
            if fresh && p.scenes.is_empty() { p.scenes = crate::clips::starter_scenes(&p); }
            self.show(p)?;
            // 앱에서 찍은 녹화를 처음 열면 함께 찍은 다른 카메라들도 붙인다. 싱크는 얼굴처럼 소리로 맞춘다(방금 찍고 여는 길은 정확한 값을 안다: capture.rs).
            if bare && face.is_none() { for (f, second, n) in self.cameras(screen) { match crate::clips::add_source(self, None, &f, second.then(|| crate::lang::told(&format!("화면 {n}"))).as_deref(), None, second) {
                Ok((_, _, lost)) => if lost { said.push(format!("카메라 영상의 싱크를 소리로 맞추지 못해 0으로 두었습니다: {}", file_name(&f))); },
                Err(e) => said.push(format!("카메라 영상을 붙이지 못했습니다: {} ({e})", file_name(&f))),
            } } if fresh { self.reseed(); } }
        }
        // 하던 편집에 고른 얼굴을 붙인다. 바라던 것이 아니면 되돌릴 수 있게 연 다음에 바꾼다.
        if let Some(f) = wear {
            self.edit(|p| put_face(p, &f, length))?;
            let t = format!("하던 편집에 얼굴 영상을 붙였습니다: {}. 되돌리기로 뺄 수 있습니다", file_name(&f));
            if open { note = t; } else { said.push(t); }
        }
        if !said.is_empty() { let t = said.join("\n"); (self.emit)("error", json!(t)); note = format!("{note}\n{t}"); }
        Ok(note)
    }
    /// 이 녹화(또는 프로젝트)의 편집을 찾는다: 저장된 것, 예전 앱의 것, 옮기기 전에 하던 것의 차례로 보고, 없으면 새로 만든다.
    /// 저장된 편집을 읽지 못한 것을 없는 것으로 보면 안 된다. 다른 프로그램이 잠깐 쥐고 있었을 뿐인데 빈 편집으로 덮게 된다.
    /// 방금 만든 편집에 소스를 더 붙였으면 기본 장면을 그 소스들로 다시 만든다.
    pub fn reseed(&self) { if let Some(d) = self.project().map(|p| crate::clips::starter_scenes(&p)).filter(|d| !d.is_empty()) { let _ = self.edit(|p| if p.scenes.len() < d.len() { p.scenes = d }); } }
    fn find(&self, screen: &str, said: &mut Vec<String>) -> Res<(Project, String, bool)> {
        let mine = |p: &Project| key_of(&p.screen_path) == key_of(screen);
        let read = || match std::fs::read(self.file(screen)) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(projects::unread(screen, &e)), r => Ok(r.ok().and_then(|d| Project::load(&d)).filter(mine).map(|p| (p, "저장된 편집을 불러왔습니다"))) };
        let mut found = read()?;
        // 기억해 둔 파일이 깨졌거나 사라졌으면 잊고 다시 찾는다. 믿고 있으면 깨진 파일을 덮어쓰거나, 사용자가 되살려 둔 편집을 못 본다.
        if found.is_none() { self.forget(screen); found = read()?; }
        let bad = if found.is_none() { projects::damaged(self, screen)? } else { None };
        // 공개 전의 맥용 앱(DuoCut 1)에서 하던 편집이 있으면 읽어서 이어 간다. 그 파일은 건드리지 않는다.
        let found = found.or_else(|| std::fs::read(projects::old_file(self, screen)?).ok().and_then(|d| Project::load(&d)).filter(mine).map(|p| (p, "예전 DuoCut의 편집을 이어서 열었습니다. 예전 편집 파일은 그대로 있습니다")));
        let here = Path::new(screen).is_file();
        if let Some((p, note)) = found {
            // 처음 연 녹화가 없어졌어도 타임라인에서 이미 뺀 것이면 열 수 있다.
            return if here || p.standalone() || !p.track().iter().any(|k| k.path == p.screen_path) { Ok((p, note.into(), false)) } else { Err(format!("파일이 없습니다: {screen}")) };
        }
        if screen.starts_with("project-") { return Err("그런 프로젝트가 없습니다".into()); }
        if !here { return Err(format!("파일이 없습니다: {screen}")); }
        let d = self.probe(screen)?;
        if d.width < 1.0 { return Err("영상이 들어 있지 않은 파일입니다".into()); }
        if let Some(p) = projects::moved_here(self, screen, d.duration, said) { return Ok((p, "저장된 편집을 불러왔습니다".into(), false)); }
        if let Some(f) = bad { said.push(format!("이 녹화의 편집으로 보이는 파일이 깨져 있어 새로 시작합니다. 깨진 파일은 그대로 두었습니다: {f}")); }
        let mut p = Project::new(screen, None, d.duration, 0.0);
        self.begin(&mut p);
        Ok((p, "열었습니다".into(), true))
    }
    /// 얼굴 영상으로 쓸 수 있는 파일인지 보고 그 길이를 준다.
    pub fn face(&self, path: &str) -> Res<f64> {
        self.probe(path).ok().filter(|x| x.duration > 0.1 && x.width >= 1.0).map(|x| x.duration).ok_or_else(|| format!("얼굴 영상을 읽지 못했습니다: {}", file_name(path)))
    }
    /// 이 편집을 연다. 열려 있던 편집을 저장하지 못했으면 열지 않는다.
    pub fn show(&self, p: Project) -> Res<()> {
        self.flush().map_err(|e| format!("{e}. 고친 내용을 잃지 않게 닫지 않았습니다"))?;   // AI에게 새것을 맡기기 전에 본다
        crate::talk::opening(&p)?;   // 멈춘 도구가 늦게 여는 것은 막고, AI가 여는 것이면 그 뒤로는 그것을 맡긴다
        self.close(false)?;
        let _ = self.hold(&p);
        lock(&self.hist).open(p);
        self.changed();
        (self.emit)("seek", json!(0.0));
        Ok(())
    }
    /// 닫고 시작 화면으로 돌아간다. 목록에 보일 그림도 남긴다.
    /// 저장하지 못한 편집이 있으면 한 번 더 해 보고, 그래도 안 되면 닫지 않는다. discard면 저장하지 않고 닫는다(사용자가 버리겠다고 했을 때).
    pub fn close(&self, discard: bool) -> Res<()> {
        let mut h = lock(&self.hist);
        if let Some(p) = h.project.as_ref().filter(|_| !discard && self.failed().is_some()) { self.hold(p).map_err(|e| format!("{e}. 고친 내용을 잃지 않게 닫지 않았습니다"))?; }
        let Some(p) = h.project.take() else { return Ok(()) };
        *h = History::default();
        lock(&self.files_of).failed = None;   // 푼 다음에 지우면, 그 사이에 열린 편집을 저장하지 못한 것까지 지운다
        drop(h);
        *lock(&self.at) = (0.0, Value::Null);
        *lock(&self.before_ai) = None;
        if !discard && !p.segments().is_empty() {
            let f = self.file(&p.screen_path).with_extension("jpg");
            let _ = self.engine.snapshot(&p, (p.duration * 0.3).min(8.0), Some(270.0), &f.to_string_lossy());
        }
        self.changed();
        Ok(())
    }

    /// 타임라인에 있는 파일들의 소리 크기를 이어 붙인 것. 끝까지 읽지 못한 파일이 있으면 주지 않는다. 못 읽은 곳은 조용한 곳과 똑같아 보여서, 말하는 데를 자르거나 대본에서 빠뜨리게 된다.
    pub fn db(&self, p: &Project) -> Res<Vec<f32>> { self.track_db(p)?; Ok(lock(&self.files).timeline_db(p, 0)) }
    /// 타임라인에 있는 파일들의 소리 크기를 읽어 둔다. 파일마다 한 번만 읽고, 못 읽은 것은 적어 두지 않고 다음에 다시 읽는다. 하나를 못 읽어도 나머지는 읽어 두고, 처음 못 읽은 것을 알린다.
    fn track_db(&self, p: &Project) -> Res<()> {
        let (mut seen, mut done) = (HashSet::new(), Ok(()));
        for c in p.track() {
            if !seen.insert(c.path.clone()) { continue; }   // 여러 조각으로 자른 녹화를 조각 수만큼 다시 읽지 않는다
            self.fresh(&c.path);
            if lock(&self.files).db.contains_key(&c.path) { continue; }
            let _turn = lock(&self.drawing);
            if lock(&self.files).db.contains_key(&c.path) { continue; }   // 기다리는 사이 다른 쪽이 읽었다
            let read = self.engine.envelopes(&c.path).and_then(|d| if d.is_empty() && self.known(&c.path)?.audio > 0 { Err("소리가 있는데 풀지 못했습니다".into()) } else { Ok(d) });
            match read {
                Ok(d) => { lock(&self.files).db.insert(c.path, d); }
                Err(e) => {
                    let (name, e) = (file_name(&c.path), if Path::new(&c.path).is_file() { e } else { "파일이 없습니다".into() });
                    let why = if e.contains(&name) { e } else { format!("소리를 끝까지 읽지 못해 그만두었습니다: {name} ({e})") };   // 맥은 까닭에 파일 이름까지 적어 준다
                    done = done.and(Err(format!("{why}. 파일이 끝까지 재생되는지 확인하고 다시 해 주세요")));
                }
            }
        }
        done
    }
    /// 파일 하나의 말소리 트랙 크기(dB). 소리가 없거나 못 읽으면 빈 목록.
    pub fn loudness(&self, path: &str) -> Vec<f32> { let _ = self.track_db(&Project::new(path, None, 1.0, 0.0)); lock(&self.files).db.get(path).and_then(|d| d.first().cloned()).unwrap_or_default() }
    pub fn activity(&self, p: &Project) -> Res<analysis::Activity> {
        for c in p.track() {
            let len = self.probe(&c.path)?.duration;
            if lock(&self.files).activity.contains_key(&c.path) { continue; }
            let a = self.engine.activity(&c.path, len)?;
            lock(&self.files).activity.insert(c.path, a);
        }
        Ok(lock(&self.files).timeline_activity(p))
    }

    /// 타임라인에 까는 그림 띠. 영상을 넣거나 자를 때마다 부르므로, 앞의 일이 끝나기 전에 또 불리면 기다렸다가 그 결과를 쓴다.
    /// 겹쳐 뽑으면 컴퓨터의 영상 해독기가 바닥나 미리보기와 저장한 장면까지 검게 나온다. 못 뽑은 것은 적어 두지 않고 다음에 다시 한다.
    fn strip(&self, path: &str) -> Vec<String> {
        if let Some(s) = lock(&self.strips).get(path) { return s.clone(); }
        let _turn = lock(&self.drawing);
        if let Some(s) = lock(&self.strips).get(path) { return s.clone(); }
        let s = self.engine.strip(path, 48).unwrap_or_default();
        if s.iter().any(|x| !x.is_empty()) { lock(&self.strips).insert(path.into(), s.clone()); }
        s
    }

    /// 타임라인에 그릴 소리 크기(0~1, 최대 4000칸)와 장면 그림.
    pub fn media(&self) -> Res<Value> {
        let p = self.need()?;
        let _ = self.track_db(&p);   // 못 읽은 파일의 자리는 비워 두고 나머지를 그린다
        let wave = |n: usize| {
            let db = lock(&self.files).timeline_db(&p, n);
            let step = (db.len() / 4000).max(1);
            (db.chunks(step).map(|c| ((c.iter().copied().fold(-120.0, f32::max) + 60.0) / 50.0).clamp(0.0, 1.0)).collect::<Vec<f32>>(), step as f64 * analysis::WINDOW)
        };
        let ((a, step), (mut b, step2)) = (wave(0), wave(1));
        if !p.track().iter().any(|c| lock(&self.files).db.get(&c.path).is_some_and(|d| d.len() > 1)) { b.clear(); }   // 소리 트랙이 하나뿐이면 둘째 줄은 없다
        let mut pics = serde_json::Map::new();
        for c in p.track() {
            if pics.contains_key(&c.path) || blank_color(&c.path).is_some() { continue; }
            let s = self.strip(&c.path);
            pics.insert(c.path, json!(s));
        }
        Ok(json!({ "wave": a, "waveStep": step, "wave2": b, "wave2Step": step2, "pics": pics }))
    }

    /// 지금 앱을 끄면 사라지는 일.
    pub fn doing(&self) -> Option<String> {
        if self.flush().is_err() { return Some("저장하지 못한 편집이 있는 상태".into()); }
        if lock(&self.export).progress.is_some() { return Some("영상을 내보내는 중".into()); }
        if self.tube.sending() { return Some("유튜브에 올리는 중".into()); }
        if self.insta.sending() { return Some("인스타그램에 올리는 중".into()); }
        if let Some(b) = lock(&self.busy).as_ref() { return Some(b.split('…').next().unwrap_or_default().trim().into()); }
        if lock(&self.jobs).iter().any(|j| j.state == "running") { return Some("그림이나 소리를 만드는 중".into()); }
        self.talk.busy().then(|| "AI가 편집하는 중".into()).or_else(|| self.remote.doing())
    }

    /// 화면(UI)이 그릴 모든 것.
    pub fn view(&self) -> Value {
        let h = lock(&self.hist);
        let (undo, redo) = (h.can_undo(), h.can_redo());
        let p = h.project.clone();
        drop(h);
        // 자물쇠는 값만 베끼고 푼다. 아래에서 느린 디스크의 파일을 읽는 동안 쥐고 있으면, 끌 때 물어보는 doing()이 화면을 멈춘다.
        let e = { let e = lock(&self.export); json!({ "progress": e.progress, "last": e.last, "error": e.error, "seconds": e.seconds, "label": e.label }) };
        let mut o = json!({ "open": p.is_some(), "canUndo": undo, "canRedo": redo, "busy": *lock(&self.busy), "engine": self.engine.name(), "lacks": self.engine.lacks(), "language": self.language(), "export": e });
        if let Some(e) = self.failed() { o["unsaved"] = json!(e); }
        if let Some(p) = p {
            let segs = p.segments();
            o["tokens"] = json!(p.tokens());
            let said = p.spoken_layers();
            o["layers"] = json!(said);
            o["hasWords"] = json!(p.words.as_ref().is_some_and(|w| w.values().any(|x| !x.is_empty())));
            o["outputDuration"] = json!(out_len(&segs));
            o["segments"] = json!(segs);
            o["name"] = json!(name(&p));
            o["standalone"] = json!(p.standalone());
            o["background"] = json!(color(&p));
            let size = self.canvas(&p);
            o["canvas"] = json!([size.0, size.1]);
            o["clips"] = json!(p.track().iter().zip(p.clip_starts()).enumerate().map(|(i, (c, a))| json!({ "index": i, "id": c.id, "path": c.path, "name": if blank_color(&c.path).is_some() { "빈 화면".into() } else { file_name(&c.path) },
                "blank": blank_color(&c.path), "face": c.face, "start": a, "end": a + c.length(), "fileStart": c.start, "fileEnd": c.end, "fileLength": self.known(&c.path).map_or(c.end, |x| x.duration.max(c.end)), "volume": c.volume.unwrap_or(1.0), "voice": c.voice, "voiceOff": crate::voices::off(&p, c.voice.as_ref(), self.known(&c.path).ok().map(|x| x.audio)), "faceOffset": p.face_offset(c),
                // 소스들: 0번은 얼굴 영상이고 그 뒤가 함께 찍은 카메라와 다른 모니터(screen)다. 이름을 붙이지 않았으면 name이 없고, label은 화면에 보이는 이름이다.
                "cameras": (0..=c.cams.len()).filter_map(|n| p.cam(c, n).map(|(f, off)| json!({ "number": n, "name": n.checked_sub(1).and_then(|i| c.cams[i].name.clone()), "label": Project::source_name(c, Some(n)), "screen": c.screen_like(n), "path": f, "offset": off }))).collect::<Vec<_>>() })).collect::<Vec<_>>());
            o["syncOffset"] = json!(p.sync_offset());
            o["playhead"] = json!(lock(&self.at).0);
            let mut v = json!(p);
            for k in ["words", "speech"] { v.as_object_mut().unwrap().remove(k); }
            // 대본에서 지운 말은 자막 목록에도 안 보인다(영상에 나오는 그대로). 통째로 지워진 자막은 글을 두고 표시만 한다.
            for q in v["proposals"].as_array_mut().into_iter().flatten().filter(|q| q["kind"] == "caption") {
                match said.iter().find(|x| q["id"] == x.id.as_str()) { Some(x) => q["text"] = json!(x.text), None => q["gone"] = json!(true) }
            }
            o["project"] = v;
        }
        o["jobs"] = json!(*lock(&self.jobs));
        o["asks"] = self.asks.view();
        o["canUndoAI"] = json!(lock(&self.before_ai).is_some());
        o["aiEdited"] = json!(lock(&self.before_ai).is_some() && self.talk.touched(self.project().as_ref()));
        o["thinking"] = json!(self.talk.busy());
        o["clipboard"] = json!({ "clips": lock(&self.board).clips.len(), "items": lock(&self.board).items.len() });
        o
    }

    /// 결과 영상의 크기. 엔진이 내보낼 때와 같은 식으로 구한다: 정해 둔 모양이 없으면 따르는 영상(leading)의 크기고, 해상도를 골랐으면 짧은 쪽을 거기에 맞추고, 4K보다 크면 줄인다.
    pub fn canvas(&self, p: &Project) -> (i64, i64) {
        let own = p.canvas.as_ref().filter(|c| c.len() == 2).map(|c| (c[0] as f64, c[1] as f64));
        let film = || duocut_engine::leading(p).and_then(|f| self.known(&f).ok()).filter(|x| x.width > 1.0).map(|x| (x.width, x.height));
        let (w, h) = duocut_engine::frame_size(duocut_engine::sharp(own.or_else(film).unwrap_or((1920.0, 1080.0)), p.quality), None);
        (w as i64, h as i64)
    }
    pub fn seek(&self, t: f64) { lock(&self.at).0 = t; (self.emit)("seek", json!(t)); }
}

pub fn out_len(s: &[Segment]) -> f64 { s.last().map_or(0.0, Segment::out_end) }
/// 빈 화면 파일이면 그 색(#RRGGBB)
pub fn blank_color(path: &str) -> Option<String> { duocut_engine::blank_hex(path) }
/// 이 프로젝트의 배경색.
pub fn color(p: &Project) -> String { p.background.clone().or_else(|| p.track().iter().find_map(|c| blank_color(&c.path))).unwrap_or("#101014".into()) }
/// 운영체제의 기능으로 열 수 있는 영상. 맥은 mkv와 webm을 열지 못한다.
pub const VIDEO: &[&str] = if cfg!(target_os = "macos") { &["mov", "mp4", "m4v"] } else { &["mov", "mp4", "m4v", "mkv", "webm"] };
const FOREIGN: &[&str] = &["mkv", "webm", "avi", "wmv", "flv", "ts"];
pub const SOUND: &[&str] = &["mp3", "wav", "m4a", "aac", "aif", "aiff", "caf", "flac"];
static PICTURES: OnceLock<&'static [&'static str]> = OnceLock::new();
/// 엔진이 열 수 있는 그림(운영체제마다 다르다)
pub fn pictures() -> &'static [&'static str] { PICTURES.get().copied().unwrap_or(&["png", "jpg", "jpeg", "gif", "webp", "bmp"]) }
pub fn is_video(p: &str) -> bool { ext(p, VIDEO) }
pub fn is_image(p: &str) -> bool { ext(p, pictures()) }
pub fn is_sound(p: &str) -> bool { ext(p, SOUND) }
/// 넣을 수 없는 파일이면 그 까닭과 할 일.
pub fn unusable(p: &str) -> String {
    let n = file_name(p);
    if ext(p, FOREIGN) && !is_video(p) { return format!("이 컴퓨터에서는 열 수 없는 영상 형식입니다: {n}. mp4나 mov로 바꿔 주세요. OBS로 녹화했다면 OBS의 리먹스(Remux) 기능으로 바꿀 수 있습니다"); }
    if ext(p, &["heic", "heif", "tif", "tiff", "avif", "svg", "psd"]) && !is_image(p) { return format!("이 컴퓨터에서는 열 수 없는 그림 형식입니다: {n}. png나 jpg로 바꿔 주세요"); }
    format!("넣을 수 없는 파일입니다: {n} (영상 {}, 그림 {}, 소리 {})", VIDEO.join("·"), pictures().join("·"), SOUND.join("·"))
}
fn ext(p: &str, of: &[&str]) -> bool { Path::new(p).extension().is_some_and(|e| of.contains(&e.to_string_lossy().to_lowercase().as_str())) }

/// 처음 연 녹화의 얼굴 영상을 정한다. 그 녹화를 쓰는 조각마다 붙이고, 예전 얼굴에 맞춘 싱크는 버린다.
fn put_face(p: &mut Project, face: &str, length: f64) {
    for k in p.clips.iter_mut().flatten().filter(|k| k.path == p.screen_path) { k.face = Some(face.into()); k.offset = None; }
    p.proposals.retain(|q| q.kind != Kind::Sync);
    (p.face_path, p.face_duration) = (Some(face.into()), length);
}
pub fn name(p: &Project) -> String { if p.standalone() { return p.name(); } p.title.clone().unwrap_or_else(|| Path::new(&file_name(&p.screen_path)).file_stem().unwrap_or_default().to_string_lossy().into()) }

/// 저장 파일의 주인을 가릴 때 쓰는 경로 모양. 한글 자모 표기와, 윈도우의 대소문자·빗금 차이를 없앤다.
pub fn key_of(path: &str) -> String { let k: String = path.nfc().collect(); if cfg!(windows) { k.to_lowercase().replace('/', "\\") } else { k } }
/// 경로로 만드는 짧은 표시(FNV-1a). 켤 때마다 같아야 해서 표준 라이브러리의 해시는 쓰지 않는다.
fn mark(s: &str) -> u32 { s.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) }

/// 폴더 하나의 (아래 폴더들, 파일들). 숨긴 것은 뺀다. 폴더인지는 목록에 함께 적혀 있다. 네트워크 폴더에서 하나하나 다시 물으면 오래 걸린다.
pub fn entries(d: &Path) -> (Vec<DirEntry>, Vec<DirEntry>) {
    std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).partition(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink() && e.path().is_dir()))
}
/// 녹화 폴더에서 찾은 영상 하나. bare: 표시하는 말을 뺀 이름("소개 화면.mp4"와 "소개 얼굴.mp4"는 같아진다)
/// cam: 앱에서 함께 찍은 다른 카메라면 그 번호(2부터)
/// second: 그것이 카메라가 아니라 함께 찍은 다른 모니터인가("화면2")
struct Shot { path: PathBuf, name: String, bare: String, stamp: Option<i64>, face: bool, cam: Option<usize>, second: bool }
/// 영상 파일이 만들어진 때(마지막으로 쓴 때). 폴더나 읽을 수 없는 것이면 None.
fn made(e: &DirEntry) -> Option<SystemTime> { let m = if e.file_type().ok()?.is_symlink() { e.path().metadata() } else { e.metadata() }.ok()?; if m.is_file() { m.modified().ok() } else { None } }
/// 얼굴 영상, 화면 영상이라는 표시. 영어는 낱말이 통째로 같을 때만 본다("interface"에 든 face는 아니다).
const FACE: [&str; 6] = ["face", "facecam", "cam", "webcam", "camera", "selfie"];
const SCREEN: [&str; 5] = ["screen", "desktop", "display", "monitor", "capture"];
fn words(name: &str) -> Vec<String> { let n: String = name.nfc().collect::<String>().to_lowercase(); n.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(String::from).collect() }
/// 파일 이름에 얼굴 영상이라는 표시가 있는지. 폴더 이름은 보지 않는다.
pub fn is_face(path: &str) -> bool { let n = file_name(path); let stem = n.rsplit_once('.').map_or(n.as_str(), |x| x.0); extra_cam(path).is_none() && (stem.contains("얼굴") || words(stem).iter().any(|w| FACE.contains(&w.as_str()))) }
/// 앱에서 함께 찍은 다른 카메라 영상이면 그 번호: 이름이 "카메라2"나 "cam2"(2~99)로 끝난다. 얼굴 영상(카메라 1)과는 따로 본다.
pub fn extra_cam(path: &str) -> Option<usize> { numbered(path, ["카메라", "cam"]) }
/// 앱에서 함께 찍은 다른 모니터의 영상이면 그 번호: 이름이 "화면2"나 "screen2"(2~99)로 끝난다.
pub fn extra_screen(path: &str) -> Option<usize> { numbered(path, ["화면", "screen"]) }
fn numbered(path: &str, marks: [&str; 2]) -> Option<usize> {
    let n: String = file_name(path).nfc().collect::<String>().to_lowercase();
    let stem = n.rsplit_once('.').map_or(n.as_str(), |x| x.0);
    let word = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let k: usize = stem[word.len()..].parse().ok().filter(|k| (2..100).contains(k))?;
    let alone = |w: &str| word.strip_suffix(w).is_some_and(|b| !b.chars().next_back().is_some_and(char::is_alphabetic));
    marks.iter().any(|m| alone(m)).then_some(k)
}
impl Shot {
    fn new(path: PathBuf) -> Shot {
        let name = file_name(&path.to_string_lossy());
        let n = name.rsplit_once('.').map_or(name.as_str(), |x| x.0).to_lowercase().replace("화면", " ").replace("얼굴", " ");
        // 다른 모니터는 찍은 시각이 이름에 있을 때만 딸린 영상으로 본다. "강의 화면2"는 사람이 따로 찍은 둘째 녹화일 수 있다.
        let second = extra_screen(&name).filter(|_| stamp(&name).is_some());
        let cam = extra_cam(&name).or(second);
        let mut bare: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !FACE.contains(w) && !SCREEN.contains(w)).collect();
        if cam.is_some() { bare.pop(); }   // "카메라2", "화면2"라는 표시
        Shot { stamp: stamp(&name), face: is_face(&name), bare: bare.join(" "), name, path, cam, second: second.is_some() }
    }
}
/// 화면 영상마다 짝이 되는 얼굴 영상의 자리: 찍은 시각이 3초 안으로 가장 가까운 것(같으면 같은 폴더의 것), 없으면 같은 폴더에서 표시만 다른 것.
/// 영상이 수천 개여도 느려지지 않게 얼굴 영상을 시각과 이름으로 먼저 늘어놓는다.
fn pairs(all: &[Shot]) -> Vec<Option<usize>> {
    let faces = || all.iter().enumerate().filter(|x| x.1.face);
    let mut times: Vec<(i64, usize)> = faces().filter_map(|(i, f)| Some((f.stamp?, i))).collect();
    times.sort();
    let mut names: HashMap<(Option<&Path>, &str), usize> = HashMap::new();
    for (i, f) in faces() { names.entry((f.path.parent(), &f.bare)).or_insert(i); }
    all.iter().map(|s| {
        if s.face { return None; }
        let near = s.stamp.and_then(|a| times[times.partition_point(|x| x.0 < a - 3)..].iter().take_while(|x| x.0 <= a + 3).min_by_key(|x| ((x.0 - a).abs(), all[x.1].path.parent() != s.path.parent())).map(|x| x.1));
        near.or_else(|| names.get(&(s.path.parent(), s.bare.as_str())).copied())
    }).collect()
}
/// 다른 카메라 영상(카메라2…)과 다른 모니터의 영상(화면2…)마다 그것이 딸린 녹화의 자리: 같은 폴더에서 찍은 시각이 3초 안으로 가장 가까운 것, 없으면 표시만 다른 것(카메라만).
fn owners(all: &[Shot]) -> Vec<Option<usize>> {
    if !all.iter().any(|s| s.cam.is_some()) { return vec![None; all.len()]; }
    let mains = || all.iter().enumerate().filter(|x| !x.1.face && x.1.cam.is_none());
    let mut times: Vec<(i64, usize)> = mains().filter_map(|(i, m)| Some((m.stamp?, i))).collect();
    times.sort();
    let mut names: HashMap<(Option<&Path>, &str), usize> = HashMap::new();
    for (i, m) in mains() { names.entry((m.path.parent(), &m.bare)).or_insert(i); }
    all.iter().map(|s| {
        s.cam?;
        let near = s.stamp.and_then(|a| times[times.partition_point(|x| x.0 < a - 3)..].iter().take_while(|x| x.0 <= a + 3).filter(|x| all[x.1].path.parent() == s.path.parent()).min_by_key(|x| (x.0 - a).abs()).map(|x| x.1));
        near.or_else(|| names.get(&(s.path.parent(), s.bare.as_str())).copied().filter(|_| !s.second))
    }).collect()
}
/// 이름 속의 찍은 시각을 비교할 수 있는 초로 바꾼다: "2026-01-02 03-04-05"(OBS), "2026-01-02_03-04-05", "20260102_030405"(휴대폰).
/// 달이 바뀌는 자정의 짝까지는 맞추지 않아도 된다.
fn stamp(n: &str) -> Option<i64> {
    let b = n.as_bytes();
    let num = |i: usize, len: usize| b.get(i..i + len).filter(|s| s.iter().all(u8::is_ascii_digit)).map(|s| s.iter().fold(0i64, |n, d| n * 10 + (d - b'0') as i64));
    let gap = |i: usize| b.get(i).is_some_and(|c| b"-_ .:T".contains(c));
    let at = |i: usize, spots: [usize; 6], gaps: &[usize]| {
        if (i > 0 && b[i - 1].is_ascii_digit()) || !gaps.iter().all(|g| gap(i + g)) { return None; }
        let [y, m, d, h, mi, s] = [num(i, 4)?, num(i + spots[1], 2)?, num(i + spots[2], 2)?, num(i + spots[3], 2)?, num(i + spots[4], 2)?, num(i + spots[5], 2)?];
        ((1..=12).contains(&m) && (1..=31).contains(&d) && h < 24 && mi < 60 && s < 62).then_some(((y * 372 + m * 31 + d) * 24 + h) * 3600 + mi * 60 + s)
    };
    (0..b.len()).find_map(|i| at(i, [0, 5, 8, 11, 14, 17], &[4, 7, 10, 13, 16]).or_else(|| at(i, [0, 4, 6, 9, 11, 13], &[8])))
}

/// AI와 화면에 보여 줄 대본. 지운 말은 ~번호:낱말~.
pub fn transcript_text(ts: &[Token], from: f64, to: f64) -> String {
    let (mut out, mut n) = (String::new(), 0);
    for (i, t) in ts.iter().enumerate().filter(|(_, t)| t.end > from && t.start < to) {
        if t.is_pause() { out += &format!(" ({} {:.1}초)", if t.text.is_empty() { "쉼" } else { &t.text }, t.end - t.start); n = 99; continue; }
        if n == 0 || n > 14 { out += &format!("{}[{:.1}]", if out.is_empty() { "" } else { "\n" }, t.start); n = 0; }
        n += 1;
        out += &if t.cut { format!(" ~{i}:{}~", t.text) } else { format!(" {i}:{}", t.text) };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 이름에서_시각과_얼굴을_안다() {
        let t = stamp("2026-01-02_03-04-05_화면.mov").unwrap();
        for (n, off) in [("2026-01-02 03-04-05.mkv", 0), ("얼굴 2026-01-02 03-04-07.mp4", 2), ("Replay 2026-01-02 03.04.05.mp4", 0), ("VID_20260102_030406.mp4", 1), ("2026-01-02T03:05:05", 60)] { assert_eq!(stamp(n).map(|x| x - t), Some(off), "{n}"); }
        for n in ["영상.mp4", "2026-01-02.mp4", "2026-13-02 03-04-05.mp4", "12026-01-02 03-04-05", "1234567890123456.mp4", ""] { assert_eq!(stamp(n), None, "{n}"); }
        for n in ["얼굴.mp4", "/a/2026 얼굴영상.mov", "demo-face.mp4", "FaceCam 2.mov", "내 webcam.mp4"] { assert!(is_face(n), "{n}"); }
        for n in ["interface-demo.mp4", "facebook.mp4", "camtasia.mp4", "/facecam/screen.mp4", "화면.mp4", "2026-01-02 03-04-05 카메라2.mov", "a cam3.mov"] { assert!(!is_face(n), "{n}"); }
        for (n, k) in [("2026-01-02 03-04-05 화면2.mov", Some(2)), ("t screen3.MOV", Some(3)), ("화면.mov", None), ("screen1.mov", None), ("2026-01-02 03-04-05 화면.mov", None), ("splitscreen2.mov", None), ("화면2 최종.mov", None), ("카메라2.mov", None)] { assert_eq!(extra_screen(n), k, "{n}"); }
        // 찍은 시각이 없는 "화면2"는 사람이 따로 찍은 녹화로 본다.
        assert!(Shot::new("/a/2026-01-02 03-04-05 화면2.mov".into()).second && !Shot::new("/a/강의 화면2.mov".into()).second && Shot::new("/a/강의 화면2.mov".into()).cam.is_none() && Shot::new("/a/2026-01-02 03-04-05 screen2.mov".into()).bare == Shot::new("/a/2026-01-02 03-04-05 screen.mov".into()).bare);
        for (n, k) in [("2026-01-02 03-04-05 카메라2.mov", Some(2)), ("a cam3.MOV", Some(3)), ("카메라12.mov", Some(12)), ("FaceCam 2.mov", None), ("facecam2.mov", None), ("webcam2.mp4", None), ("cam1.mov", None), ("카메라.mov", None), ("2026-01-02 03-04-05.mov", None), ("cam2 final.mov", None)] { assert_eq!(extra_cam(n), k, "{n}"); }
        // 한글 자모가 풀려 저장된 이름(맥의 옛 파일)도 같은 이름으로 본다.
        assert!(is_face(&"얼굴.mp4".nfd().collect::<String>()) && key_of(&"화면.mp4".nfd().collect::<String>()) == key_of("화면.mp4"));
    }
}
