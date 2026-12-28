//! 목소리 다루기: 다듬기와 효과, 녹음, 자막 읽기, 소리 꺼내기, 말할 때 음악 줄이기. 계산은 core의 voice.rs가 한다.
use crate::{asks::Who, clips, connect::Temp, make::{self, Made, Request}, social, state::*, talk};
use duocut_core::{analysis, voice::{self, How}, Kind, Project, Proposal, Voiced};
use duocut_engine::Engine;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::Arc};

/// 자막을 읽어 만든 소리라는 표시. 다시 만들 때 이것만 바꾼다.
const READ: &str = "자막 읽기";
/// 대본을 읽은 소리라는 표시
const SAID: &str = "나레이션";
/// 한 번에 읽는 마디의 수, 한 마디의 글자 수, 대본 전체의 글자 수
const MANY: usize = 300;
const LONG: usize = 1500;
const ALL: usize = 60_000;

fn dir(c: &Core) -> PathBuf { c.data.join("voices") }
fn hash(text: &str) -> u64 { text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)) }
/// 파일, 트랙, 방법이 같으면 같은 이름. 한 번 만든 것은 다시 만들지 않는다.
fn made(c: &Core, path: &str, track: usize, how: &How) -> PathBuf {
    dir(c).join(format!("voice-{:016x}.wav", hash(&format!("1 {} {:?} {track} {how:?}", key_of(path), stamp_of(Path::new(path))))))
}
fn render(c: &Core, path: &str, track: usize, how: &How, step: &dyn Fn(f64)) -> Res<String> {
    let to = made(c, path, track, how);
    if !to.is_file() {
        std::fs::create_dir_all(dir(c)).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
        let raw = Temp::new(".pcm");
        let ch = c.engine.pcm(path, track, &raw.0.to_string_lossy())?;
        talk::going()?;
        // 다 만든 다음에 제 이름을 붙인다. 도중에 꺼지면 반쪽짜리가 다 된 것처럼 남는다.
        let half = dir(c).join(format!("{}.tmp", duocut_core::new_id()));
        voice::render(&raw.0, ch, how, &half, &|v| { step(v); talk::going() })?;
        std::fs::rename(&half, &to).map_err(|e| { let _ = std::fs::remove_file(&half); format!("저장하지 못했습니다: {e}") })?;
    }
    Ok(to.to_string_lossy().into())
}
/// 다듬기나 효과를 건다. id는 영상이나 소리 레이어, 없으면 이어 붙인 영상 전부와 말하는 소리 레이어. 아무것도 켜지 않으면 원래 목소리로 돌아간다.
pub fn apply(c: &Core, id: Option<&str>, how: &How) -> Res<String> {
    let p = c.need()?;
    if let Some(e) = &how.effect { if !voice::EFFECTS.iter().any(|x| x.0 == e) { return Err(format!("그런 효과는 없습니다: {e} (쓸 수 있는 이름: {})", voice::EFFECTS.map(|x| x.0).join(", "))); } }
    let mut jobs: Vec<(String, String, usize)> = vec![];   // (id, 파일, 트랙)
    for k in p.track().iter().filter(|k| id.is_none_or(|i| i == k.id) && blank_color(&k.path).is_none()) {
        let n = c.probe(&k.path)?.audio;
        if n > 0 { jobs.push((k.id.clone(), k.path.clone(), p.settings.voice_track(n))); } else if id.is_some() { return Err("소리가 없는 영상입니다".into()); }
    }
    for q in p.proposals.iter().filter(|q| q.kind == Kind::Sound && id.map_or(q.speaks(), |i| i == q.id)) { if let Some(f) = &q.path { jobs.push((q.id.clone(), f.clone(), 0)); } }
    if jobs.is_empty() { return Err(if id.is_some() { "목소리를 바꿀 수 있는 영상이나 소리가 아닙니다" } else { "목소리가 든 영상이 없습니다" }.into()); }
    let mut done: Vec<(String, Option<Voiced>)> = vec![];
    for (i, (id, path, track)) in jobs.iter().enumerate() {
        if *how == How::default() { done.push((id.clone(), None)); continue; }
        let last = std::cell::Cell::new(-1);
        let step = |v: f64| { let k = ((i as f64 + v) / jobs.len() as f64 * 100.0) as i32; if last.replace(k) != k { c.step(&format!("목소리 바꾸는 중… {k}%")); } };
        let file = render(c, path, *track, how, &step)?;
        done.push((id.clone(), Some(Voiced { path: file, track: *track, denoise: how.denoise, clear: how.clear, even: how.even, effect: how.effect.clone() })));
    }
    let on = c.edit_same(&p, |p| {
        let mut row = p.track();
        for k in &mut row { if let Some(d) = done.iter().find(|d| d.0 == k.id) { k.voice = d.1.clone(); } }
        if row != p.track() { p.clips = Some(row); }
        for q in &mut p.proposals { if let Some(d) = done.iter().find(|d| d.0 == q.id) { q.voice = d.1.clone(); } }
    })?;
    Ok(match (on, *how == How::default()) { (false, _) => "이미 그렇게 되어 있습니다".into(), (_, true) => "원래 목소리로 돌렸습니다".into(), _ => format!("목소리 {}개를 바꿨습니다. 원래 파일은 그대로 있습니다", done.len()) })
}
/// 바꿔 둔 목소리가 지금 나오지 않는가: 만들어 둔 파일이 없거나, 그 뒤에 말소리 트랙을 바꿨다.
pub fn off(p: &Project, v: Option<&Voiced>, audio: Option<usize>) -> bool { v.is_some_and(|v| !Path::new(&v.path).is_file() || audio.is_some_and(|n| v.track != p.settings.voice_track(n))) }
/// 어느 편집에도 쓰이지 않는 목소리 파일을 치운다. 앱을 켤 때 한 번 한다. 읽지 못하는 편집도 글로는 남아 있으므로 이름만 찾아본다.
/// 이틀 안에 만든 것은 되돌리기로 살아날 수 있어서 둔다.
pub fn sweep(data: &Path) {
    let old = |f: &Path| f.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 2 * 86_400);
    let mut files: Vec<PathBuf> = entries(&data.join("voices")).1.iter().map(|f| f.path()).filter(|f| f.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("voice-") && n.ends_with(".wav") || n.starts_with("read-") || n.ends_with(".tmp") || n.ends_with(".part") }) && old(f)).collect();
    if files.is_empty() { return; }
    for f in entries(&data.join("projects")).1 {
        let p = f.path();
        if p.extension().is_none_or(|e| e == "jpg") { continue; }
        let Ok(d) = std::fs::read(&p) else { return };   // 하나라도 읽지 못하면 무엇이 쓰이는지 알 수 없다
        let text = String::from_utf8_lossy(&d);
        files.retain(|f| !f.file_name().is_some_and(|n| text.contains(&*n.to_string_lossy())));
    }
    for f in files { let _ = std::fs::remove_file(f); }
}

/// 배경 음악을 줄일 수 있게, 말하는 구간을 아직 모르는 파일을 듣는다. 되돌리기 단계는 만들지 않는다.
pub fn listen(c: &Core) {
    let Some(p) = c.project().filter(|p| p.settings.music_duck && p.settings.music_path.is_some()) else { return };
    let track = p.track();
    let new: Vec<&String> = track.iter().map(|k| &k.path).filter(|f| blank_color(f).is_none() && !p.speech.as_ref().is_some_and(|m| m.contains_key(*f))).collect();
    if new.is_empty() { return; }
    let _ = c.db(&p);
    let mut found = vec![];
    for f in new {
        let Some(d) = c.loud(f) else { found.push((f.clone(), vec![])); continue };   // 읽지 못하는 파일을 손댈 때마다 다시 읽지 않는다. 음악은 그대로 난다
        let Some(db) = d.get(p.settings.voice_track(d.len())) else { found.push((f.clone(), vec![])); continue };   // 소리가 없는 영상
        let len = db.len() as f64 * analysis::WINDOW;
        // 잰 소리에 쉬는 곳이 없으면 내내 말하는 것이 아니라 가릴 수 없는 것이다(음악, 소음). 그때는 줄이지 않는다.
        found.push((f.clone(), if analysis::silences(db, &duocut_core::Settings { silence_min: 0.6, silence_pad: 0.1, silence_threshold_db: None, ..p.settings.clone() }, len).is_some() { analysis::speech_regions(db, &p.settings, len) } else { vec![] }));
    }
    c.amend(&p, |p| p.speech.get_or_insert_default().extend(found));
}

/// 나레이션의 한 마디: 완성 영상에서 읽기 시작할 시간(정했으면), 다음 것까지의 자리(정해져 있으면), 앞에서 쉬는 시간, 읽을 글
struct Line { at: Option<f64>, end: Option<f64>, rest: f64, text: String }

/// "1:02", "01:02:03,456" → 초
fn clock(t: &str) -> Option<f64> {
    let l: Vec<&str> = t.trim().split(':').collect();
    if !(2..=3).contains(&l.len()) { return None; }
    l.iter().enumerate().try_fold(0.0, |s, (i, x)| { let v: f64 = x.replace(',', ".").parse().ok()?; (x.starts_with(|c: char| c.is_ascii_digit()) && v >= 0.0 && (i == 0 || v < 60.0)).then_some(s * 60.0 + v) })
}
/// 대본을 마디로 나눈다. 자막 파일(SRT, VTT)이면 적힌 시간에, 아니면 줄마다 하나씩. 줄 앞의 [0:12]는 그 시간에 읽으라는 뜻이다.
fn lines(script: &str) -> Vec<Line> {
    let script = script.replace("\r\n", "\n");
    let mut out: Vec<Line> = vec![];
    if script.contains("-->") {
        for block in script.split("\n\n") {
            let l: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let Some(i) = l.iter().position(|l| l.contains("-->")) else { continue };
            let Some((a, _)) = l[i].split_once("-->") else { continue };
            let text = l[i + 1..].join(" ");
            // <i> 같은 꾸밈은 읽지 않는다.
            let mut tag = false;
            let text: String = text.chars().filter(|c| { let was = tag; if *c == '<' { tag = true; } else if *c == '>' { tag = false; } !(was || tag) }).collect();
            if let Some(a) = clock(a) { out.push(Line { at: Some(a), end: None, rest: 0.4, text }); }
        }
    } else {
        let mut gap = false;
        for l in script.lines() {
            let l = l.trim();
            if l.is_empty() { gap = true; continue; }
            let (at, text) = l.strip_prefix('[').and_then(|r| r.split_once(']')).and_then(|(t, r)| Some((Some(clock(t)?), r.trim()))).unwrap_or((None, l));
            out.push(Line { at, end: None, rest: if gap { 1.0 } else { 0.4 }, text: text.into() });
            gap = false;
        }
    }
    out.retain(|l| l.text.chars().any(char::is_alphanumeric));
    for i in 1..out.len() { out[i - 1].end = out[i].at; }
    out
}
pub fn write(c: &Core, text: &str) -> Res<()> {
    if text.chars().count() > ALL { return Err(format!("대본이 너무 깁니다. {ALL}자까지 적을 수 있습니다")); }
    c.edit(|p| p.script = Some(text.to_string()).filter(|t| !t.trim().is_empty()))?;
    Ok(())
}

/// 만들어 둔 한 마디. 같은 글을 같은 목소리로 읽은 것이 있으면 다시 만들지 않는다. 돈을 두 번 내지 않게, 놓지 못한 것도 며칠은 남겨 둔다(sweep).
fn read_name(r: &Request, text: &str) -> String { format!("read-{:016x}", hash(&format!("1 {:?} {:?} {:?} {:?} {:?} {text}", r.provider, r.engine, r.voice, r.speed, r.tone))) }
fn had(c: &Core, name: &str) -> Option<PathBuf> { ["wav", "mp3", "m4a", "flac", "ogg"].iter().map(|e| dir(c).join(format!("{name}.{e}"))).find(|f| f.is_file()) }
fn read(c: &Arc<Core>, r: &Request, text: &str) -> Res<PathBuf> {
    let name = read_name(r, text);
    if let Some(f) = had(c, &name) { return Ok(f); }
    std::fs::create_dir_all(dir(c)).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    let (ext, made) = make::speak(c, &Request { prompt: text.into(), ..r.clone() })?;
    let (half, to) = (dir(c).join(format!("{}.tmp", duocut_core::new_id())), dir(c).join(format!("{name}.{ext}")));
    match &made { Made::Bytes(d) => std::fs::write(&half, d), Made::File(t) => std::fs::copy(&t.0, &half).map(|_| ()) }
        .and_then(|_| std::fs::rename(&half, &to)).map_err(|e| { let _ = std::fs::remove_file(&half); format!("저장하지 못했습니다: {e}") })?;
    Ok(to)
}
/// 고른 목소리로 읽은 한 마디를 들려준다. (형식, base64)
pub fn sample(c: &Arc<Core>, mut r: Request) -> Res<(String, String)> {
    use base64::{prelude::BASE64_STANDARD as B64, Engine as _};
    let text = lines(&r.prompt).into_iter().next().map_or("안녕하세요. 이 목소리로 읽어 드립니다.".into(), |l| l.text);
    if text.chars().count() > LONG { return Err(format!("첫 줄이 너무 깁니다. {LONG}자보다 짧게 나눠 주세요")); }
    make::ready(c, Who::User, &mut r, "")?;
    let _b = c.busy("목소리 들어 보는 중…")?;
    let f = read(c, &r, &text)?;
    Ok((f.extension().unwrap_or_default().to_string_lossy().into(), B64.encode(std::fs::read(&f).map_err(|e| e.to_string())?)))
}

/// 마디들을 읽어 완성 영상의 시간에 맞춰 놓는다. 자리가 정해진 것이 길면 1.5배까지 빨리 읽는다. 앞서 넣은 같은 표시(mark)의 것을 바꾼다.
fn narrate(c: &Arc<Core>, who: Who, mut r: Request, l: Vec<Line>, from: f64, mark: &str, mute: bool) -> Res<String> {
    let p = c.need()?;
    if l.len() > MANY { return Err(format!("{}마디라 너무 많습니다. 한 번에 {MANY}마디까지 읽을 수 있습니다", l.len())); }
    if let Some(x) = l.iter().find(|x| x.text.chars().count() > LONG) { return Err(format!("한 줄이 너무 깁니다. {LONG}자보다 짧게 나눠 주세요: {}…", x.text.chars().take(20).collect::<String>())); }
    make::ready(c, who, &mut r, "")?;   // 만드는 곳을 먼저 정해야 만들어 둔 것이 있는지 안다
    let fresh: Vec<&str> = l.iter().filter(|x| had(c, &read_name(&r, &x.text)).is_none()).map(|x| x.text.as_str()).collect();
    make::ready(c, who, &mut r, &fresh.join("\n"))?;
    let (segs, mut now, mut out, mut fast, mut over, mut past) = (p.segments(), from, Vec::<(Proposal, &str)>::new(), 0, 0, 0);
    let made = fresh.len();
    let why = |i: usize, e: String| if i > 0 { format!("{}번째 마디에서 멈췄습니다: {e}. 그 앞의 것은 만들어 두었으니, 다시 누르면 이어서 만듭니다", i + 1) } else { e };
    for (i, x) in l.iter().enumerate() {
        talk::going().map_err(|e| why(i, e))?;
        c.step(&format!("나레이션 만드는 중… {}/{}", i + 1, l.len()));
        let mut file = read(c, &r, &x.text).map_err(|e| why(i, e))?;
        let mut len = c.probe(&file.to_string_lossy())?.duration;
        let start = x.at.unwrap_or(if i == 0 { now } else { now + x.rest });
        if let Some(room) = x.end.map(|e| (e - start).max(0.3)).filter(|room| len > *room) {
            let k = (len / room * 1.02).min(1.5);
            let quick = file.with_file_name(format!("{}-{:.2}.wav", file.file_stem().unwrap_or_default().to_string_lossy(), k));
            if !quick.is_file() {
                let raw = Temp::new(".pcm");
                let ch = c.engine.pcm(&file.to_string_lossy(), 0, &raw.0.to_string_lossy())?;
                voice::faster(&raw.0, ch, k, &quick)?;
            }
            (file, fast) = (quick, fast + 1);
            len = c.probe(&file.to_string_lossy())?.duration;
            if len > room + 0.05 { over += 1; }
        }
        now = start + len;
        let a = Project::edit_time(&segs, start);
        if !p.standalone() && a > p.duration - 0.2 { past += 1; continue; }
        let mut q = Proposal::manual(Kind::Sound, a, if p.standalone() { a + len } else { p.duration.min(a + len) }).note(mark);
        q.path = Some(file.to_string_lossy().into());
        out.push((q, &x.text));
    }
    if out.is_empty() { return Err("영상의 끝을 넘어서 넣을 수 있는 것이 없습니다. 재생 막대를 앞으로 옮겨 주세요".into()); }
    // 다 만든 다음에 보관함에 옮긴다. 같은 소리가 이미 있으면 그것을 쓴다.
    for (q, text) in &mut out {
        let f = PathBuf::from(q.path.as_deref().unwrap_or_default());
        let words: String = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-").chars().take(20).collect();
        let name = format!("{}_{words}_{:08x}.{}", crate::lang::file("음성"), hash(&file_name(&f.to_string_lossy())) as u32, f.extension().unwrap_or_default().to_string_lossy());
        let mut to = c.assets().join(&name);
        if !to.is_file() { to = clips::asset_path(c, &name)?; std::fs::copy(&f, &to).map_err(|e| format!("보관함에 저장하지 못했습니다: {e}"))?; }
        q.path = Some(to.to_string_lossy().into());
    }
    talk::going()?;
    let n = out.len();
    c.edit_grow(out.iter().map(|x| x.0.end).fold(0.0, f64::max), |p| {
        p.proposals.retain(|q| !(q.kind == Kind::Sound && q.note == mark));
        p.proposals.extend(out.into_iter().map(|x| x.0));
        if mute { p.settings.mic_volume = 0.0; }
    })?;
    let mut say = format!("나레이션 {n}마디를 넣었습니다");
    if made < l.len() { say += &format!(". {}마디는 전에 만든 것을 다시 썼습니다", l.len() - made); }
    if fast > 0 { say += &format!(". {fast}마디는 자리가 짧아 조금 빨리 읽었습니다"); }
    if over > 0 { say += &format!(". 그래도 {over}마디는 다음 것과 겹칩니다. 글을 줄여 주세요"); }
    if past > 0 { say += &format!(". {past}마디는 영상의 끝을 넘어서 넣지 못했습니다"); }
    if mute { say += ". 원래 말소리는 꺼 두었습니다(오디오 탭의 마이크)"; }
    Ok(say)
}
/// 적어 둔 대본을 읽는다. at은 시간을 적지 않은 줄을 읽기 시작할 타임라인의 자리
pub fn script(c: &Arc<Core>, who: Who, r: Request, at: Option<f64>, mute: bool) -> Res<String> {
    let p = c.need()?;
    let mut l = lines(p.script.as_deref().unwrap_or(""));
    if l.is_empty() { return Err("읽을 대본이 없습니다. 대본을 적어 주세요".into()); }
    // 적힌 시간은 완성 영상의 시간이다. 앞에 붙는 인트로만큼 뺀다.
    let before = social::intro(c, &p);
    for t in l.iter_mut().flat_map(|x| [&mut x.at, &mut x.end]).flatten() { *t = (*t - before).max(0.0); }
    let from = Project::out_time(&p.segments(), at.unwrap_or_else(|| lock(&c.at).0));
    narrate(c, who, r, l, from, SAID, mute)
}
/// 자막을 읽어, 자막마다 그 자리에 놓는다.
pub fn captions(c: &Arc<Core>, who: Who, r: Request, mute: bool) -> Res<String> {
    let p = c.need()?;
    let segs = p.segments();
    let mut all: Vec<Proposal> = p.spoken_layers().into_iter().filter(|q| q.kind == Kind::Caption && segs.iter().any(|s| s.start < q.end && q.start < s.end)).collect();
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut l: Vec<Line> = all.iter().map(|q| Line { at: Some(Project::out_time(&segs, q.start)), end: None, rest: 0.0, text: q.text.as_deref().unwrap_or("").replace(['*', '\n'], " ") }).filter(|x| x.text.chars().any(char::is_alphanumeric)).collect();
    if l.is_empty() { return Err("읽을 자막이 없습니다. 자막을 먼저 만들어 주세요".into()); }
    for i in 1..l.len() { l[i - 1].end = l[i].at; }
    narrate(c, who, r, l, 0.0, READ, mute)
}

/// 녹음을 시작한다. 다 될 때까지는 앱의 폴더에 둔다.
pub fn record(c: &Core) -> Res<()> {
    c.need()?;
    if c.engine.recording().is_some() { return Err("이미 녹음하고 있습니다".into()); }
    if c.engine.capture_state().recording { return Err("촬영하고 있습니다. 촬영을 마친 뒤에 녹음해 주세요".into()); }
    std::fs::create_dir_all(dir(c)).map_err(|e| format!("폴더를 만들지 못했습니다: {e}"))?;
    let f = dir(c).join(format!("rec-{}.wav", duocut_core::new_id()));
    c.engine.record(&f.to_string_lossy()).inspect_err(|_| { let _ = std::fs::remove_file(&f); })?;
    *lock(&c.taking) = Some((f, c.need()?.screen_path));
    Ok(())
}
/// 녹음을 마친다. keep이 아니면 버린다. at이 있으면 보관함에 넣고 그 자리에 놓는다.
pub fn stop(c: &Core, at: Option<f64>, keep: bool) -> Res<String> {
    let (f, screen) = lock(&c.taking).take().ok_or("녹음하고 있지 않습니다")?;
    let len = c.engine.record_stop();
    if !keep || len.as_ref().is_ok_and(|l| *l < 0.2) { let _ = std::fs::remove_file(&f); return len.map(|_| if keep { "너무 짧아서 버렸습니다" } else { "녹음을 버렸습니다" }.into()); }
    let len = len?;
    // 보관함에 넣지 못해도 녹음은 버리지 않는다.
    let to = clips::asset_path(c, &format!("{}_{}.wav", crate::lang::file("녹음"), stamp_name())).and_then(|to| std::fs::rename(&f, &to).or_else(|_| std::fs::copy(&f, &to).map(|_| { let _ = std::fs::remove_file(&f); })).map(|_| to).map_err(|e| e.to_string())).map_err(|e| format!("녹음을 보관함에 넣지 못했습니다({e}). 녹음한 파일은 여기에 있습니다: {}", f.display()))?;
    let path = to.to_string_lossy().to_string();
    match at.filter(|_| c.project().is_some_and(|p| p.screen_path == screen)) {
        Some(t) => Ok(format!("{len:.1}초를 녹음해 넣었습니다 (id {})", clips::sound(c, &path, t, None)?)),
        None => Ok(format!("{len:.1}초를 녹음해 보관함에 넣었습니다")),
    }
}
/// 파일 이름에 쓸 지금 시각(세계 시각의 초). 같은 때에 둘이면 asset_path가 번호를 붙인다.
fn stamp_name() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// 영상에서 말소리 트랙(없으면 하나뿐인 소리)을 꺼내 보관함에 넣는다.
pub fn extract(c: &Core, id: &str) -> Res<String> {
    let p = c.need()?;
    let path = p.track().into_iter().find(|k| k.id == id).map(|k| k.path).or_else(|| p.proposals.iter().find(|q| q.id == id && q.kind == Kind::Image).and_then(|q| q.path.clone())).filter(|f| is_video(f) && blank_color(f).is_none()).ok_or("소리를 꺼낼 영상을 골라 주세요")?;
    let n = c.probe(&path)?.audio;
    if n == 0 { return Err("소리가 없는 영상입니다".into()); }
    let raw = Temp::new(".pcm");
    let ch = c.engine.pcm(&path, p.settings.voice_track(n), &raw.0.to_string_lossy())?;
    let name = file_name(&path);
    let to = clips::asset_path(c, &format!("{}_{}.wav", crate::lang::file("소리"), name.rsplit_once('.').map_or(name.as_str(), |x| x.0)))?;
    voice::copy(&raw.0, ch, &to)?;
    c.changed();
    Ok(format!("소리를 보관함에 넣었습니다: {}", to.display()))
}
/// 화면이 고를 것들
pub fn options(c: &Core) -> Value { json!({ "effects": voice::EFFECTS, "voices": c.engine.voices() }) }
