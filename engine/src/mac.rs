use crate::*;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};

type Hook = extern "C" fn(*mut c_void, f64);
extern "C" {
    fn duo_call(op: *const c_char, json: *const c_char, f: Option<Hook>, ctx: *mut c_void) -> *mut c_char;
    fn duo_free(p: *mut c_char);
    fn duo_capture_frame(id: *const c_char, after: u64, n: *mut u64, len: *mut usize) -> *mut c_void;
    fn duo_stage_place(parent: *mut c_void, x: f64, y: f64, w: f64, h: f64, vx: f64, vy: f64, vw: f64, vh: f64);
    fn duo_stage_load(json: *const c_char, at: f64);
    fn duo_stage_play(on: bool);
    fn duo_stage_seek(t: f64);
    fn duo_stage_seek_out(t: f64);
    fn duo_stage_mark(json: *const c_char);
    fn duo_stage_state() -> *mut c_char;
}

fn take(p: *mut c_char) -> Value {
    if p.is_null() { return Value::Null; }
    // Swift가 strdup으로 만든 글자라 읽은 뒤 돌려준다.
    unsafe { let v = serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or(Value::Null); duo_free(p); v }
}
extern "C" fn hook(ctx: *mut c_void, v: f64) {
    // duo_call이 끝나기 전에만 불리므로 call()의 progress가 살아 있다.
    let f = unsafe { &*(ctx as *const Progress) };
    f(v)
}

/// 맥 엔진에 줄 편집. 음악을 줄이는 곡선은 여기서 셈해 함께 준다. 같은 셈을 Swift로 한 번 더 짜지 않으려는 것이다.
fn full(p: &Project) -> Value {
    let (mut v, duck) = (json!(p), p.duck_curve());
    if !duck.is_empty() { v["duck"] = json!(duck); }
    v
}
/// 맥 엔진에 일을 시키고 답을 기다린다.
pub fn call(op: &str, args: Value, progress: Option<Progress>) -> Res<Value> {
    let (op, args) = (CString::new(op).unwrap(), CString::new(args.to_string()).map_err(|e| e.to_string())?);
    let (f, ctx) = match &progress { Some(p) => (Some(hook as Hook), p as *const Progress as *mut c_void), None => (None, std::ptr::null_mut()) };
    let mut v = take(unsafe { duo_call(op.as_ptr(), args.as_ptr(), f, ctx) });
    if let Some(e) = v["error"].as_str() { return Err(e.to_string()); }
    Ok(v["ok"].take())
}
fn get<T: serde::de::DeserializeOwned>(op: &str, args: Value, progress: Option<Progress>) -> Res<T> {
    serde_json::from_value(call(op, args, progress)?).map_err(|e| format!("맥 엔진의 답을 읽지 못했습니다: {e}"))
}

#[derive(Default)]
pub struct MacEngine;
impl Engine for MacEngine {
    fn name(&self) -> &'static str { "맥 (AVFoundation · Vision · Core Image)" }
    fn pictures(&self) -> &'static [&'static str] { &["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "heif", "tiff", "tif"] }
    fn home(&self, dir: &str) { let _ = call("home", json!({ "dir": dir }), None); }
    fn probe(&self, path: &str) -> Res<Probe> { get("probe", json!({ "path": path }), None).map(Probe::sane) }
    fn envelopes(&self, path: &str) -> Res<Vec<Vec<f32>>> { get("envelopes", json!({ "path": path }), None) }
    fn sync(&self, screen: &str, track: usize, face: &str) -> Res<Option<(f64, f64)>> { get("sync", json!({ "screen": screen, "track": track, "face": face }), None) }
    fn activity(&self, path: &str, duration: f64) -> Res<Activity> { get("activity", json!({ "path": path, "duration": duration }), None) }
    fn transcribe(&self, p: &Project, regions: &[(f64, f64)], language: &str, progress: Progress) -> Res<Vec<Heard>> {
        get("transcribe", json!({ "project": p, "regions": regions, "language": language }), Some(progress))
    }
    fn voice(&self, p: &Project, path: &str) -> Res<()> { call("voice", json!({ "project": p, "path": path }), None).map(|_| ()) }
    fn snapshot(&self, p: &Project, time: f64, height: Option<f64>, path: &str) -> Res<()> {
        call("snapshot", json!({ "project": full(p), "time": time, "height": height, "path": path }), None).map(|_| ())
    }
    fn export(&self, p: &Project, path: &str, progress: Progress) -> Res<()> { call("export", json!({ "project": full(p), "path": path }), Some(progress)).map(|_| ()) }
    fn pcm(&self, path: &str, track: usize, to: &str) -> Res<usize> { get("pcm", json!({ "path": path, "track": track, "to": to }), None) }
    fn record(&self, path: &str) -> Res<()> { call("record", json!({ "path": path }), None).map(|_| ()) }
    fn recording(&self) -> Option<(f64, f64)> { get("recording", json!({}), None).ok()? }
    fn record_stop(&self) -> Res<f64> { get("recordStop", json!({}), None) }
    fn capture_sources(&self) -> Res<Sources> { get("captureSources", json!({}), None) }
    fn capture_open(&self, setup: &Setup) -> Res<Opened> { get("captureOpen", json!({ "setup": setup }), None) }
    fn capture_close(&self) { let _ = call("captureClose", json!({}), None); }
    fn capture_frame(&self, id: &str, after: u64) -> Option<(u64, Vec<u8>)> {
        let (id, mut n, mut len) = (CString::new(id).ok()?, 0u64, 0usize);
        let p = unsafe { duo_capture_frame(id.as_ptr(), after, &mut n, &mut len) };
        if p.is_null() { return None; }
        // Swift가 malloc으로 만든 것이라 옮겨 담고 돌려준다.
        let v = unsafe { std::slice::from_raw_parts(p as *const u8, len).to_vec() };
        unsafe { duo_free(p as *mut c_char) };
        Some((n, v))
    }
    fn capture_start(&self, files: &[String]) -> Res<()> { call("captureStart", json!({ "files": files }), None).map(|_| ()) }
    fn capture_state(&self) -> CaptureState { get("captureState", json!({}), None).unwrap_or_default() }
    fn capture_stop(&self) -> Res<Taken> {
        #[derive(serde::Deserialize)]
        struct Raw { files: Vec<Shot>, seconds: f64, dropped: u64, notes: Vec<String> }
        let mut r: Raw = get("captureStop", json!({}), None)?;
        if r.files.is_empty() { return Err("촬영한 영상을 쓰지 못했습니다".into()); }
        Ok(Taken { screen: Some(r.files.remove(0)), cameras: r.files, seconds: r.seconds, dropped: r.dropped, notes: r.notes })
    }
    fn shrink(&self, path: &str, to: &str, bytes: u64, progress: Progress) -> Res<()> {
        soft::small::shrink(&self.probe(path)?, path, to, bytes, 64_000.0, progress, &|part, r, f| {
            let _ = std::fs::remove_file(part);   // 맥은 있는 파일에 덮어쓰지 않는다
            call("shrink", json!({ "path": path, "to": part, "width": r.size.0, "height": r.size.1, "video": r.video, "audio": r.audio }), Some(f)).map(|_| ())
        })
    }
    fn strip(&self, path: &str, count: usize) -> Res<Vec<String>> { get("strip", json!({ "path": path, "count": count }), None) }
    fn thumb(&self, path: &str, at: f64, size: f64) -> Res<String> { get("thumb", json!({ "path": path, "at": at, "size": size }), None) }
    fn blank(&self, color: &str) -> Res<String> { get("blank", json!({ "color": color }), None) }
    fn voices(&self) -> Vec<String> {
        let Ok(o) = std::process::Command::new("/usr/bin/say").args(["-v", "?"]).output() else { return vec![] };
        // "Yuna                ko_KR    # 안녕하세요" 꼴. 이름에 빈칸과 괄호가 들어 있을 수 있다.
        let all = String::from_utf8_lossy(&o.stdout);
        let of = |tag: &str| -> Vec<String> { all.lines().filter_map(|l| l.split('#').next()?.split_once(tag).map(|x| x.0.trim().to_string())).filter(|x| !x.is_empty()).collect() };
        // 노래하거나 악기 소리를 내는 장난 목소리는 뺀다.
        const TOYS: [&str; 15] = ["Albert", "Bad News", "Bahh", "Bells", "Boing", "Bubbles", "Cellos", "Good News", "Jester", "Organ", "Superstar", "Trinoids", "Whisper", "Wobble", "Zarvox"];
        const FIRST: [&str; 14] = ["Yuna", "Samantha", "Kyoko", "Tingting", "Meijia", "Mónica", "Luciana", "Thomas", "Anna", "Alice", "Milena", "Yelda", "Damayanti", "Linh"];
        let mut out: Vec<String> = vec![];
        for l in crate::tongues() {
            let mut v = of(&if l.contains('_') { format!(" {l}") } else { format!(" {l}_") });
            v.retain(|x| !TOYS.contains(&x.as_str()) && !out.contains(x));
            v.sort_by_key(|x| if FIRST.iter().any(|f| x == f || l == "ko" && x.starts_with(f)) { 0 } else if x.contains('(') { 2 } else { 1 });
            out.extend(v);
        }
        out
    }
    fn speak(&self, text: &str, voice: &str, speed: f64, path: &str) -> Res<()> {
        // 맥의 음성 서비스가 가끔 답을 멈춘다. 끝없이 기다리지 않고 그만둔 뒤 한 번 더 해 본다.
        let limit = std::time::Duration::from_secs_f64(30.0 + text.chars().count() as f64 * 0.1);
        for _ in 0..2 { if let Some(r) = say(text, voice, speed, path, limit)? { return r; } }
        Err("맥의 음성 서비스가 답하지 않습니다. 잠시 뒤에 다시 해 주세요. 계속 그러면 맥을 다시 켜 보세요".into())
    }
    fn render_ms(&self) -> Option<f64> { call("renderMs", json!({}), None).ok()?.as_f64() }
}

/// 맥의 목소리로 읽는다. limit 안에 끝나지 않으면 멈추고 None.
fn say(text: &str, voice: &str, speed: f64, path: &str, limit: std::time::Duration) -> Res<Option<Res<()>>> {
    use std::{io::{Read, Write}, process::{Command, Stdio}};
    let mut c = Command::new("/usr/bin/say");
    if !voice.is_empty() { c.args(["-v", voice]); }
    // 글은 표준 입력으로 준다. "-"로 시작하는 글이 옵션으로 읽히지 않는다.
    let mut p = c.args(["-r", &format!("{}", (180.0 * speed) as i64), "--data-format=LEI16@44100", "--file-format=WAVE", "-o", path, "-f", "-"])
        .stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let _ = p.stdin.take().unwrap().write_all(text.as_bytes());   // 못 받고 끝났으면 까닭은 아래에서 안다
    let from = std::time::Instant::now();
    loop {
        if let Some(s) = p.try_wait().map_err(|e| e.to_string())? {
            let mut why = String::new();
            let _ = p.stderr.take().unwrap().read_to_string(&mut why);
            return Ok(Some(if s.success() { Ok(()) } else { Err(format!("목소리를 만들지 못했습니다: {}", why.trim())) }));
        }
        if from.elapsed() > limit { let _ = p.kill(); let _ = p.wait(); return Ok(None); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[derive(Default)]
pub struct MacStage;
impl Stage for MacStage {
    fn place(&self, parent: *mut c_void, [x, y, w, h]: [f64; 4], [vx, vy, vw, vh]: [f64; 4]) { unsafe { duo_stage_place(parent, x, y, w, h, vx, vy, vw, vh) } }
    fn load(&self, p: Option<&Project>, at: f64) {
        let j = p.map_or("{}".into(), |p| full(p).to_string());
        if let Ok(j) = CString::new(j) { unsafe { duo_stage_load(j.as_ptr(), at) } }
    }
    fn mark(&self, m: Option<&Mark>) {
        if let Ok(j) = CString::new(json!(m).to_string()) { unsafe { duo_stage_mark(j.as_ptr()) } }
    }
    fn seek_out(&self, t: f64) { unsafe { duo_stage_seek_out(t) } }
    fn play(&self, on: bool) { unsafe { duo_stage_play(on) } }
    fn seek(&self, t: f64) { unsafe { duo_stage_seek(t) } }
    fn state(&self) -> StageState { serde_json::from_value(take(unsafe { duo_stage_state() })).unwrap_or_default() }
}

/// 맥의 미리보기는 창에 바로 그린다.
pub fn stage() -> &'static (dyn Stage + Sync) { &MacStage }

#[cfg(test)]
mod tests {
    use super::*;
    use duocut_core::{Kind, Proposal};
    use crate::soft::{ff::{tests::{kit, make}, Ff}, media::Media, round::{self, Room}};
    use std::sync::{Mutex, MutexGuard};

    /// 빈 화면을 두는 곳을 시험용 임시 폴더로 바꾼다. 그곳은 프로그램에 하나뿐이라 이것을 쓰는 시험은 차례로 돌린다.
    fn home(room: &Room) -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
        MacEngine.home(&room.path("data"));
        g
    }
    /// 이 시간의 장면을 엔진으로 뽑아 읽는다.
    fn shot(room: &Room, p: &Project, t: f64) -> soft::image::Img {
        let f = room.path("shot.png");
        MacEngine.snapshot(p, t, None, &f).expect("장면 뽑기");
        let i = soft::image::Img::open(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        i
    }
    /// 한 트랙에서 이 음의 크기(0~1). 그 음이 얼마나 들어 있는지 본다.
    fn pitch(path: &str, track: usize, hz: f64) -> f64 {
        let (mut a, mut re, mut im, mut n) = (Ff::find().unwrap().audio(path, track).unwrap(), 0.0, 0.0, 0.0);
        let (rate, ch) = (a.rate(), a.channels());
        while let Some((t, v)) = a.next().unwrap() { for (i, s) in v.chunks_exact(ch).enumerate() {
            let w = std::f64::consts::TAU * hz * (t + i as f64 / rate);
            re += s[0] as f64 * w.cos(); im += s[0] as f64 * w.sin(); n += 1.0;
        } }
        2.0 * (re * re + im * im).sqrt() / f64::max(n, 1.0)
    }

    /// 12초짜리 소리 파일(48kHz, 한 채널, 실수). at은 i번째 표본의 값이다.
    fn wav(room: &Room, name: &str, at: impl Fn(usize) -> f32) -> String {
        let v: Vec<u8> = (0..48000 * 12).flat_map(|i| at(i).to_le_bytes()).collect();
        let head = [b"RIFF".as_slice(), &(36 + v.len() as u32).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &3u16.to_le_bytes(), &1u16.to_le_bytes(), &48000u32.to_le_bytes(), &192000u32.to_le_bytes(), &4u16.to_le_bytes(), &32u16.to_le_bytes(), b"data", &(v.len() as u32).to_le_bytes()].concat();
        let f = room.path(name);
        std::fs::write(&f, [head, v].concat()).unwrap();
        f
    }

    /// 받아쓸 소리는 16kHz라서 8kHz보다 높은 소리는 담을 수 없다. 거르지 않고 줄이면 낮은 잡음으로 바뀌어 말소리에 섞인다.
    #[test]
    fn 답하지_않는_목소리는_기다리다_그만둔다() {
        let to = std::env::temp_dir().join(format!("duocut-say-{}.wav", std::process::id()));
        let r = say("안녕하세요", "", 1.0, &to.to_string_lossy(), std::time::Duration::ZERO);
        let _ = std::fs::remove_file(&to);
        assert_eq!(r, Ok(None));
    }
    #[test]
    fn 받아쓸_소리에_높은_소리가_잡음으로_섞이지_않는다() {
        let room = Room::new();
        for (hz, lo, hi) in [(200.0, 0.99, 1.01), (3000.0, 0.99, 1.01), (6000.0, 0.97, 1.03), (9000.0, 0.0, 0.002), (13000.0, 0.0, 0.002)] {
            let (f, out) = (wav(&room, "음.wav", |i| (std::f64::consts::TAU * hz * i as f64 / 48000.0).sin() as f32 * 0.5), room.path("음.pcm"));
            MacEngine.voice(&Project::new(&f, None, 12.0, 0.0), &out).unwrap();
            let v: Vec<f64> = std::fs::read(&out).unwrap().chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f64 / 32767.0).collect();
            assert_eq!(v.len(), 12 * 16000);
            let k = (v[8000..184_000].iter().map(|x| x * x).sum::<f64>() / 176_000.0 * 2.0).sqrt() / 0.5;
            assert!(k >= lo && k <= hi, "{hz}Hz의 크기가 {k:.4}배");
        }
    }

    #[test]
    fn 작은_사본을_만든다() {
        if let Some(k) = kit() { round::작은_사본을_만든다(&k, &|path, to, bytes| MacEngine.shrink(path, to, bytes, &|_| {}), 20) }
    }

    /// 누워 저장된 60장짜리 영상에 소리 트랙이 둘(440, 1000Hz) 있어도, 바로 선 30장짜리 영상에 두 소리가 다 들어간다.
    #[test]
    fn 돌려_찍은_영상도_작게_만든다() {
        if kit().is_none() { return; }
        let room = Room::new();
        let (flat, src, to) = (room.path("flat.mp4"), room.path("turned.mp4"), room.path("small.mp4"));
        make(&["-f", "lavfi", "-i", "testsrc2=s=1280x720:r=60:d=5,noise=alls=12:allf=t", "-f", "lavfi", "-i", "sine=440:d=5", "-f", "lavfi", "-i", "sine=1000:d=5", "-map", "0:v", "-map", "1:a", "-map", "2:a", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", &flat]);
        make(&["-display_rotation", "90", "-i", &flat, "-map", "0", "-c", "copy", &src]);
        let (a, last) = (MacEngine.probe(&src).unwrap(), std::sync::Mutex::new(0.0));
        assert_eq!((a.width, a.height, a.audio), (720.0, 1280.0, 2));
        let limit = 300_000;
        assert!(std::fs::metadata(&src).unwrap().len() > limit * 2);
        MacEngine.shrink(&src, &to, limit, &|f| { let mut l = last.lock().unwrap(); assert!(f >= *l, "진행률이 뒤로 갔다"); *l = f; }).unwrap();
        assert_eq!(*last.lock().unwrap(), 1.0);
        assert!(std::fs::metadata(&to).unwrap().len() < limit);
        let b = MacEngine.probe(&to).unwrap();
        assert!((a.duration - b.duration).abs() < 0.1, "길이 {} → {}", a.duration, b.duration);
        assert!(b.width < a.width && (b.width / b.height - 720.0 / 1280.0).abs() < 0.01 && b.audio == 1, "{b:?}");
        // 두 음이 다 들린다. 없는 음은 들리지 않는다.
        let was = pitch(&src, 0, 440.0);
        assert!((pitch(&to, 0, 440.0) / was - 1.0).abs() < 0.2 && (pitch(&to, 0, 1000.0) / was - 1.0).abs() < 0.2 && pitch(&to, 0, 700.0) < was * 0.05, "{was} {} {}", pitch(&to, 0, 440.0), pitch(&to, 0, 1000.0));
        // 같은 시간에 같은 장면이 같은 방향으로 보인다.
        for t in [0.5, 2.5, 4.5] {
            let (x, y) = (shot(&room, &Project::new(&src, None, a.duration, 0.0), t), shot(&room, &Project::new(&to, None, b.duration, 0.0), t));
            let (x, y) = (x.scaled(90, 160), y.scaled(90, 160));
            let off = x.px.iter().zip(&y.px).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / x.px.len() as f64;
            assert!(off < 6.0, "{t}초의 장면이 다르다: {off}");
        }
        let out = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-count_packets", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0", &to]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim().trim_end_matches(','), "150", "1초에 30장");
        // 소리가 없는 영상.
        let (mute, small) = (room.path("mute.mp4"), room.path("mute-small.mp4"));
        make(&["-i", &flat, "-map", "0:v", "-c", "copy", &mute]);
        MacEngine.shrink(&mute, &small, limit, &|_| {}).unwrap();
        assert_eq!(MacEngine.probe(&small).unwrap().audio, 0);
        // 영상이 아닌 파일과 없는 파일.
        std::fs::write(room.path("글.mp4"), "영상이 아닙니다").unwrap();
        let had = room.files();
        for bad in ["글.mp4", "없는 영상.mp4"] { assert!(!MacEngine.shrink(&room.path(bad), &room.path("bad.mp4"), 1000, &|_| {}).unwrap_err().is_empty(), "{bad}"); }
        assert_eq!(room.files(), had);
    }

    /// 빈 화면 파일은 정해 준 폴더에 생기고, 어느 버전이 어디에 만든 것이든 이름으로 알아본다.
    #[test]
    fn 빈_화면은_정한_폴더에_만든다() {
        let room = Room::new();
        let _one = home(&room);
        let made = MacEngine.blank("#336699").unwrap();
        assert!(made.starts_with(&room.path("data/blank/")) && soft::media::blank_hex(&made).as_deref() == Some("#336699"), "{made}");
        let when = std::fs::metadata(&made).unwrap().modified().unwrap();
        assert_eq!(MacEngine.blank("#336699").unwrap(), made);
        assert_eq!(std::fs::metadata(&made).unwrap().modified().unwrap(), when, "있으면 다시 만들지 않는다");
        for bad in ["파랑", "#33669", "#3366999", "#336699\n", ""] { assert!(MacEngine.blank(bad).is_err(), "{bad:?}"); }
        // 예전 폴더의 이름(파일은 이미 없다)과, 한글을 풀어 쓴 이름(NFD).
        for f in [room.path("DuoCut/blank/빈 화면 336699.mp4"), room.path("data/blank/\u{1107}\u{1175}\u{11ab} \u{1112}\u{116a}\u{1106}\u{1167}\u{11ab} 336699.mp4")] {
            let i = MacEngine.probe(&f).unwrap();
            assert!((i.duration - 600.0).abs() < 0.1 && i.audio == 0, "{f}: {i:?}");
            let mut p = Project::new(&f, None, 5.0, 0.0);
            p.canvas = Some(vec![320, 180]);
            // 맨 끝이나 그 뒤의 시간을 청해도 마지막 장면이 나온다.
            for t in [2.0, 5.0, 99.0] { let c = shot(&room, &p, t).at(160, 90); assert!(round::close(c, [0x33, 0x66, 0x99], 1), "{f} {t}초: {c:?}"); }
        }
        assert!(MacEngine.probe(&room.path("DuoCut/빈 화면 336699.mp4")).is_err(), "blank 폴더가 아니면 빈 화면이 아니다");
        assert_eq!(std::fs::read_dir(room.path("data/blank")).unwrap().count(), 1, "만들다 쓴 파일이 남지 않는다");
    }

    /// 소리에 숫자가 아닌 값(NaN, 무한대)이 섞인 깨진 파일. 예전에는 여기서 앱이 통째로 꺼졌다.
    #[test]
    fn 깨진_소리에도_꺼지지_않는다() {
        let room = Room::new();
        let _one = home(&room);
        let talk = |name: &str, bad: &[f32]| wav(&room, name, |i| if i % 4801 == 7 && !bad.is_empty() { bad[i / 4801 % bad.len()] } else if (i / 24000) % 3 == 0 { 0.0 } else { (i as f32 * 0.04).sin() * 0.3 });
        let (good, bad, void) = (talk("좋음.wav", &[]), talk("깨짐.wav", &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30]), talk("모두.wav", &[f32::NAN]));
        for f in [&bad, &void] {
            let db = MacEngine.envelopes(f).unwrap();
            assert!(db[0].len() > 380 && db[0].iter().all(|x| x.is_finite()), "{f}");
            let clean = MacEngine.envelopes(&good).unwrap();
            assert!(db[0].iter().zip(&clean[0]).filter(|(a, b)| (*a - *b).abs() < 1.0).count() > 250, "{f}: 멀쩡한 곳은 그대로다");
            assert!(MacEngine.sync(f, 0, &good).unwrap().is_none_or(|(o, c)| o.abs() < 0.01 && c.is_finite()), "{f}");
            let p = Project::new(f, None, 12.0, 0.0);
            MacEngine.voice(&p, &room.path("말.pcm")).unwrap();
            assert_eq!(std::fs::metadata(room.path("말.pcm")).unwrap().len(), 12 * 16000 * 2);
            // 소리 레이어와 배경 음악으로 넣어도 내보내기가 끝난다.
            let mut p = Project::new(&MacEngine.blank("#000000").unwrap(), None, 3.0, 0.0);
            (p.canvas, p.settings.music_path) = (Some(vec![64, 64]), Some(f.clone()));
            p.proposals = vec![Proposal { path: Some(f.clone()), ..Proposal::manual(Kind::Sound, 0.0, 3.0) }];
            let out = room.path("결과.mp4");
            let _ = std::fs::remove_file(&out);
            MacEngine.export(&p, &out, &|_| {}).unwrap();
            assert!(MacEngine.envelopes(&out).unwrap()[0].iter().all(|x| x.is_finite()));
        }
        // 답에 숫자가 아닌 값이 들어가도(여기서는 Float로 담을 수 없게 큰 수) 오류나 답으로 끝난다.
        let huge: Vec<f64> = (0..500).map(|i| if i % 3 == 0 { 1e300 } else { -40.0 }).collect();
        let _ = call("compareSilence", json!({ "project": Project::new("a", None, 15.0, 0.0), "db": huge, "duration": 15.0 }), None);
    }

    /// 앱은 이 목록으로 받을 그림을 가린다. 적힌 것은 정말 모두 열리고 화면에 놓여야 한다.
    #[test]
    fn 받는다고_적은_그림은_모두_열린다() {
        let room = Room::new();
        let _one = home(&room);
        let i = image::RgbImage::from_pixel(80, 40, image::Rgb([200, 60, 30]));
        let png = room.path("원본.png");
        i.save(&png).unwrap();
        let mut p = Project::new(&MacEngine.blank("#000000").unwrap(), None, 2.0, 0.0);
        p.canvas = Some(vec![320, 180]);
        for ext in MacEngine.pictures() {
            let f = room.path(&format!("그림.{ext}"));
            match *ext {
                "png" => { std::fs::copy(&png, &f).unwrap(); }
                "webp" => i.save(&f).unwrap(),   // 맥의 sips는 webp를 쓰지 못한다
                x => {
                    let kind = match x { "jpg" => "jpeg", "tif" => "tiff", "heif" => "heic", x => x };
                    assert!(std::process::Command::new("/usr/bin/sips").args(["-s", "format", kind, &png, "--out", &f]).output().unwrap().status.success(), "{x}");
                }
            }
            let i = MacEngine.probe(&f).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!((i.width, i.height), (80.0, 40.0), "{ext}");
            p.proposals = vec![Proposal { path: Some(f.clone()), place: Some(duocut_core::Place::Center), scale: Some(0.5), ..Proposal::manual(Kind::Image, 0.0, 2.0) }];
            let c = shot(&room, &p, 1.0).at(160, 90);
            assert!(round::close(c, [200, 60, 30], 8), "{ext}: {c:?}");
        }
    }

    /// 이 컴퓨터가 알아듣지 못하는 언어는 소리를 읽거나 허락을 묻기 전에 알린다. 애플 서버로는 보내지 않는다.
    #[test]
    fn 모르는_언어는_받아쓰지_않는다() {
        let e = MacEngine.transcribe(&Project::new("/없는/영상.mp4", None, 10.0, 0.0), &[(0.0, 5.0)], "xx-XX", &|_| {}).unwrap_err();
        assert!(e.contains("알아듣지 못합니다") && e.contains("ElevenLabs"), "{e}");
    }
}
