//! 목소리 다루기: 다듬기와 효과, 녹음, 자막 읽기, 소리 꺼내기, 말할 때 음악 줄이기. 계산은 core의 voice.rs가 한다.
use crate::{clips, connect::Temp, state::*, talk};
use duocut_core::{analysis, voice::{self, How}, Kind, Project, Proposal, Voiced};
use duocut_engine::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// 자막을 읽어 만든 소리라는 표시. 다시 만들 때 이것만 바꾼다.
const READ: &str = "자막 읽기";
/// 한 번에 읽는 자막의 수
const MANY: usize = 300;

fn dir(c: &Core) -> PathBuf { c.data.join("voices") }
/// 파일, 트랙, 방법이 같으면 같은 이름. 한 번 만든 것은 다시 만들지 않는다.
fn made(c: &Core, path: &str, track: usize, how: &How) -> PathBuf {
    let text = format!("1 {} {:?} {track} {how:?}", key_of(path), stamp_of(Path::new(path)));
    dir(c).join(format!("voice-{:016x}.wav", text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))))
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
    let mut files: Vec<PathBuf> = entries(&data.join("voices")).1.iter().map(|f| f.path()).filter(|f| f.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("voice-") && n.ends_with(".wav") || n.ends_with(".tmp") || n.ends_with(".part") }) && old(f)).collect();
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

/// 자막을 이 컴퓨터의 목소리로 읽어, 자막마다 그 자리에 놓는다. 다음 자막보다 길어지면 조금 빨리 읽는다. mute면 원래 말소리를 끈다.
pub fn captions(c: &Core, want: &str, speed: f64, mute: bool) -> Res<String> {
    let p = c.need()?;
    let segs = p.segments();
    let mut all: Vec<Proposal> = p.spoken_layers().into_iter().filter(|q| q.kind == Kind::Caption && segs.iter().any(|s| s.start < q.end && q.start < s.end)).collect();
    all.retain(|q| q.text.as_ref().is_some_and(|t| t.chars().any(char::is_alphanumeric)));
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    if all.is_empty() { return Err("읽을 자막이 없습니다. 자막을 먼저 만들어 주세요".into()); }
    if all.len() > MANY { return Err(format!("자막이 {}개라 너무 많습니다. 한 번에 {MANY}개까지 읽을 수 있습니다", all.len())); }
    let v = c.engine.voices();
    let v = v.iter().find(|x| *x == want).or(v.first()).ok_or("이 컴퓨터에 한국어 목소리가 없습니다. 만들기 > 음성의 안내를 봐 주세요")?;
    let (speed, mut out, mut fast) = (speed.clamp(0.5, 2.0), vec![], 0);
    let clear = |out: &[Proposal]| for q in out { if let Some(f) = &q.path { let _ = std::fs::remove_file(f); } };
    let r = (|| {
        for (i, q) in all.iter().enumerate() {
            talk::going()?;
            c.step(&format!("자막 읽는 중… {}/{}", i + 1, all.len()));
            let text = q.text.as_deref().unwrap_or("").replace(['*', '\n'], " ");
            let at = |t: f64| Project::out_time(&segs, t);
            let room = all.get(i + 1).map_or(f64::MAX, |n| at(n.start) - at(q.start)).max(0.3);
            let to = Temp::new(".wav");
            let say = |k: f64| { c.engine.speak(&text, v, k, &to.0.to_string_lossy())?; c.probe(&to.0.to_string_lossy()).map(|x| x.duration) };
            let mut len = say(speed)?;
            if len > room { fast += 1; len = say(speed * (len / room * 1.05).min(1.5))?; }
            let words: String = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-").chars().take(20).collect();
            let file = clips::asset_path(c, &format!("음성_{words}_{}.wav", duocut_core::new_id()))?;
            std::fs::copy(&to.0, &file).map_err(|e| format!("보관함에 저장하지 못했습니다: {e}"))?;
            let end = q.start + len.max(0.1);
            let mut s = Proposal::manual(Kind::Sound, q.start, if p.standalone() { end } else { end.min(p.duration) }).note(READ);
            s.path = Some(file.to_string_lossy().into());
            out.push(s);
        }
        let n = out.len();
        c.edit_grow(out.last().map_or(0.0, |q| q.end), |p| {
            p.proposals.retain(|q| !(q.kind == Kind::Sound && q.note == READ));
            p.proposals.extend(out.iter().cloned());
            if mute { p.settings.mic_volume = 0.0; }
        })?;
        Ok(format!("자막 {n}개를 목소리로 읽어 넣었습니다{}{}", if fast > 0 { format!(". {fast}개는 자막 사이가 짧아 조금 빨리 읽었습니다") } else { String::new() }, if mute { ". 원래 말소리는 꺼 두었습니다(오디오 탭의 마이크)" } else { "" }))
    })();
    if r.is_err() { clear(&out); }
    r
}

/// 녹음을 시작한다. 다 될 때까지는 앱의 폴더에 둔다.
pub fn record(c: &Core) -> Res<()> {
    c.need()?;
    if c.engine.recording().is_some() { return Err("이미 녹음하고 있습니다".into()); }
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
    let to = clips::asset_path(c, &format!("녹음_{}.wav", stamp_name())).and_then(|to| std::fs::rename(&f, &to).or_else(|_| std::fs::copy(&f, &to).map(|_| { let _ = std::fs::remove_file(&f); })).map(|_| to).map_err(|e| e.to_string())).map_err(|e| format!("녹음을 보관함에 넣지 못했습니다({e}). 녹음한 파일은 여기에 있습니다: {}", f.display()))?;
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
    let to = clips::asset_path(c, &format!("소리_{}.wav", name.rsplit_once('.').map_or(name.as_str(), |x| x.0)))?;
    voice::copy(&raw.0, ch, &to)?;
    c.changed();
    Ok(format!("소리를 보관함에 넣었습니다: {}", to.display()))
}
/// 화면이 고를 것들
pub fn options(c: &Core) -> Value { json!({ "effects": voice::EFFECTS, "voices": c.engine.voices() }) }
