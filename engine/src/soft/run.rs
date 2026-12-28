//! 오래 걸리는 일들을 공통 합성 코드로 한다: 내보내기, 장면 그림, 장면 줄, 작은 그림, 화면 변화, 소리 분석.
use super::{image::{hex, Img}, media::*, mix::{mono16, Mixer, RATE}, paint::Painter, plan::Plan};
use crate::{Probe, Progress, Res};
use duocut_core::{analysis::{envelope_db, sync_offset, Activity, RATE as HEAR, WINDOW}, Project, BLANK_LENGTH};
use std::sync::Arc;

/// 결과 영상의 초당 장면 수.
pub const FPS: f64 = 30.0;

pub fn probe(media: &dyn Media, path: &str) -> Res<Probe> {
    if blank_hex(path).is_some() { return Ok(Probe { duration: BLANK_LENGTH, width: 64.0, height: 64.0, audio: 0 }); }
    if is_image(path) { let (_, (w, h)) = Img::load(path)?; return Ok(Probe { duration: 0.0, width: w as f64, height: h as f64, audio: 0 }); }
    media.probe(path).map(Probe::sane)
}

/// 소리 트랙(둘까지)마다 30ms 간격의 크기(dB). 긴 녹화도 조금씩 읽어 가며 구한다. 끝까지 읽지 못했으면 앞부분만 주지 않고 그 까닭을 준다.
pub fn envelopes(media: &dyn Media, path: &str) -> Res<Vec<Vec<f32>>> {
    if blank_hex(path).is_some() || is_image(path) { return Ok(vec![]); }
    let window = (HEAR * WINDOW) as usize;
    let (mut out, mut shut) = (vec![], None);
    for i in 0..media.probe(path)?.audio.min(2) {
        // 아이폰 영상의 둘째 트랙(공간 음향)처럼 윈도우가 풀지 못하는 트랙은 빼고 듣는다.
        let a = match media.audio(path, i) { Ok(a) => a, Err(e) => { shut = Some(e); continue } };
        let (mut db, mut rest): (Vec<f32>, Vec<f32>) = (vec![], vec![]);
        mono16(a, None, |x| {
            rest.extend_from_slice(x);
            let whole = rest.len() / window * window;
            db.extend(envelope_db(&rest[..whole]));
            rest.drain(..whole);
        })?;
        out.push(db);
    }
    match shut { Some(e) if out.is_empty() => Err(e), _ => Ok(out) }
}

/// 두 녹화의 소리가 가장 잘 겹치는 자리. 앞의 100초만 본다(견주는 데 쓰는 길이가 90초까지다).
/// track은 화면 영상에서 말소리가 든 트랙이다. 그 트랙이 없으면 하나뿐인 첫 트랙이 말소리다.
pub fn sync(media: &dyn Media, screen: &str, track: usize, face: &str) -> Res<Option<(f64, f64)>> {
    let read = |path: &str, track: usize| -> Res<Vec<f32>> {
        let a = media.audio(path, track).or_else(|_| media.audio(path, 0)).map_err(|_| format!("오디오 트랙이 없습니다: {}", name(path)))?;
        let mut out = vec![];
        let _ = mono16(a, Some(100.0), |x| out.extend_from_slice(x));   // 견주는 데는 읽은 만큼이면 된다. 모자라면 일치도가 낮게 나온다
        Ok(out)
    };
    Ok(sync_offset(&read(face, 0)?, &read(screen, track)?))
}

/// 소리 트랙 하나를 머리글 없는 48kHz f32로 쓰고 채널 수를 준다.
pub fn pcm(media: &dyn Media, path: &str, track: usize, to: &str) -> Res<usize> {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(to).map_err(|e| e.to_string())?);
    let ch = super::mix::pcm48(media.audio(path, track)?, |x| x.iter().try_for_each(|v| f.write_all(&v.to_le_bytes())).map_err(|e| format!("임시 파일을 쓰지 못했습니다: {e}")))?;
    f.flush().map_err(|e| format!("임시 파일을 쓰지 못했습니다: {e}"))?;
    Ok(ch)
}

/// 타임라인 순서로 이은 말소리를 파일로 쓴다(16kHz, 한 채널, 16비트, 머리글 없음). 영상마다 말소리 트랙을 쓴다.
/// 통째로 이어 두면 긴 녹화에서 메모리가 몇 GB씩 들어, 앞에서부터 바로 쓴다.
/// 소리가 있는데 끝까지 읽지 못한 영상이 있으면 그만둔다. 조용한 것으로 치면 그 뒤에 한 말이 아무 표시 없이 대본에서 빠진다.
pub fn voice(media: &dyn Media, p: &Project, path: &str) -> Res<()> {
    use std::io::{copy, repeat, BufWriter, Read, Write};
    let read = |file: &str| -> Res<Vec<[u8; 2]>> {
        let mut x = vec![];
        if blank_hex(file).is_some() || is_image(file) { return Ok(x); }
        let n = media.probe(file)?.audio;
        if n > 0 { mono16(media.audio(file, p.settings.voice_track(n))?, None, |s| x.extend(s.iter().map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())))?; }
        Ok(x)
    };
    let mut files: std::collections::HashMap<String, Vec<[u8; 2]>> = Default::default();
    for c in p.track() {
        if files.contains_key(&c.path) { continue; }
        let x = read(&c.path).map_err(|e| format!("소리를 끝까지 읽지 못했습니다: {} ({e})", name(&c.path)))?;
        files.insert(c.path, x);
    }
    if files.values().all(|x| x.is_empty()) { return Err("소리가 없는 영상입니다".into()); }
    let write = || -> std::io::Result<()> {
        let (mut f, mut done, total) = (BufWriter::new(std::fs::File::create(path)?), 0, (p.duration * HEAR) as usize);
        for (c, at) in p.track().iter().zip(p.clip_starts()) {
            let x = &files[&c.path];
            let (from, to) = (((c.start.max(0.0) * HEAR) as usize).min(x.len()), ((at * HEAR) as usize).clamp(done, total));
            let n = ((c.length() * HEAR) as usize).min(x.len() - from).min(total - to);
            // 소리가 모자란 곳은 0으로 채워, 뒤의 말이 앞으로 당겨지지 않게 한다.
            copy(&mut repeat(0).take((to - done) as u64 * 2), &mut f)?;
            f.write_all(x[from..from + n].as_flattened())?;
            done = to + n;
        }
        copy(&mut repeat(0).take((total - done) as u64 * 2), &mut f)?;
        f.flush()
    };
    write().map_err(|e| format!("소리를 파일로 쓰지 못했습니다: {e}"))
}

/// 화면이 얼마나 바뀌는지(1초마다, 긴 녹화는 2초마다). 첫 값은 0이다.
/// 키프레임만 빨리 읽는 엔진에서는 두 키프레임 사이의 변화를 그 사이 전체에 적는다(어디서 바뀌었는지 모르므로).
pub fn activity(media: &dyn Media, path: &str, duration: f64) -> Res<Activity> {
    let step = if duration > 900.0 { 2.0 } else { 1.0 };
    let mut video = if blank_hex(path).is_some() { None } else { media.video(path).ok() };
    let mut values: Vec<f32> = vec![];
    let mut prev: Option<(Vec<u8>, f64, usize)> = None;   // (밝기, 프레임 시간, 그 프레임을 처음 본 자리)
    let mut t = step / 2.0;
    while t < duration {
        values.push(0.0);
        let i = values.len() - 1;
        if let Some((img, stamp)) = video.as_mut().and_then(|v| v.near(t, (160, 90)).ok()) {
            match &prev {
                Some((_, s, _)) if (s - stamp).abs() < 1e-6 => {}   // 같은 프레임: 다음 키프레임을 만나면 채운다
                _ => {
                    let cur = img.scaled(64, 36).gray();
                    if let Some((p, _, from)) = &prev {
                        let v = cur.iter().zip(p).map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs()).sum::<u32>() as f32 / cur.len() as f32 / 255.0;
                        for k in from + 1..=i { values[k] = v; }
                    }
                    prev = Some((cur, stamp, i));
                }
            }
        }
        t += step;
    }
    Ok(Activity { step, values })
}

fn tile(img: &Img) -> Option<String> {
    if img.w == 0 || img.h == 0 { return None; }
    img.scaled((img.w * 96 / img.h).max(1), 96).data_url(60).ok()
}
/// 타임라인에 까는 장면 줄(높이 96). 못 읽은 칸은 빈 글자다.
pub fn strip(media: &dyn Media, path: &str, count: usize) -> Res<Vec<String>> {
    let n = count.max(1);
    if let Some(c) = blank_hex(path).as_deref().and_then(hex) { return Ok(vec![tile(&Img::solid(96, 96, c)).unwrap_or_default(); n]); }
    let d = media.probe(path)?.duration;
    let mut v = media.video(path)?;
    Ok((0..n).map(|i| v.near((i as f64 + 0.5) * d / n as f64, (1, 96)).ok().and_then(|(img, _)| tile(&img)).unwrap_or_default()).collect())
}

/// 그림이나 영상의 작은 그림(긴 쪽이 size). 투명한 그림은 PNG로 둔다.
pub fn thumb(media: &dyn Media, path: &str, at: f64, size: f64) -> Res<String> {
    let side = (size as usize).max(8);
    let img = if let Some(c) = blank_hex(path).as_deref().and_then(hex) { Img::solid(64.min(side), 64.min(side), c) }
        else if is_image(path) { Img::open(path)?.fit(side) }
        else {
            let d = media.probe(path)?.duration;
            media.video(path).and_then(|mut v| v.near((d * 0.5).min(at).max(0.0), (side, side))).map_err(|_| "그림을 만들지 못했습니다".to_string())?.0.fit(side)
        };
    img.data_url(70)
}

/// 타임라인 시간의 장면을 그림 파일로. 이름이 .jpg로 끝나면 JPEG, 아니면 PNG.
pub fn snapshot(media: Arc<dyn Media>, p: &Project, time: f64, height: Option<f64>, path: &str) -> Res<()> {
    let plan = Plan::new(p, &*media, height)?;
    let (img, _) = Painter::new(media).frame(&plan, plan.output(time))?;
    let data = if path.to_lowercase().ends_with(".jpg") { img.jpeg(80)? } else { img.png()? };
    std::fs::write(path, data).map_err(|e| format!("그림으로 저장하지 못했습니다: {e}"))
}

/// 편집한 영상을 만든다. open은 결과 크기를 받아 파일을 쓰는 곳을 연다.
pub fn export(media: Arc<dyn Media>, p: &Project, open: impl FnOnce((usize, usize)) -> Res<Box<dyn Sink>>, progress: Progress) -> Res<()> {
    let plan = Plan::new(p, &*media, None)?;
    let sink = open(plan.size)?;
    let (mut painter, mixer) = (Painter::new(media.clone()), Mixer::new(media, &plan));
    write(sink, plan.length, mixer, progress, |t| painter.frame(&plan, t).map(|x| x.0))
}
/// length초짜리 영상을 쓴다. draw는 그 시간의 장면을 그린다.
pub fn write(mut sink: Box<dyn Sink>, length: f64, mut mixer: Mixer, progress: Progress, mut draw: impl FnMut(f64) -> Res<Img>) -> Res<()> {
    let frames = ((length * FPS - 1e-6).ceil() as u64).max(1);
    let total = (frames as f64 / FPS * RATE).round() as u64;   // 소리 길이는 영상 길이에 맞춘다
    let mut heard = 0u64;
    for i in 0..frames {
        sink.video(&draw(i as f64 / FPS)?)?;
        // 그림 한 장마다 그만큼의 소리를 번갈아 넣는다.
        let until = (((i + 1) as f64 / FPS * RATE).round() as u64).min(total);
        if until > heard { sink.audio(&mixer.read(heard, (until - heard) as usize))?; heard = until; }
        progress((i + 1) as f64 / frames as f64);
    }
    sink.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soft::fake::{time_code, wave, Fake, BROKEN};
    use duocut_core::{Clip, Kind, Proposal};
    use std::sync::Mutex;

    #[test]
    fn 깨진_길이는_바로잡는다() {
        for (secs, want) in [(f64::NAN, 0.0), (f64::INFINITY, 0.0), (-5.0, 0.0), (1e300, 86400.0), (12.5, 12.5)] {
            let f = Fake::new().file("a.mp4", secs, (64, 64), 0);
            assert_eq!(probe(&f, &f.path("a.mp4")).unwrap().duration, want);
        }
    }

    #[derive(Default)]
    struct Tape { size: (usize, usize), frames: Vec<[u8; 4]>, audio: Vec<f32>, order: Vec<char>, done: bool }
    struct Rec(Arc<Mutex<Tape>>);
    impl Sink for Rec {
        fn video(&mut self, f: &Img) -> Res<()> { let mut t = self.0.lock().unwrap(); assert_eq!((f.w, f.h), t.size); t.frames.push(f.at(5, 5)); t.order.push('v'); Ok(()) }
        fn audio(&mut self, pcm: &[f32]) -> Res<()> { let mut t = self.0.lock().unwrap(); t.audio.extend_from_slice(pcm); t.order.push('a'); Ok(()) }
        fn finish(self: Box<Self>) -> Res<()> { self.0.lock().unwrap().done = true; Ok(()) }
    }

    #[test]
    fn 말소리를_타임라인_순서로_뽑는다() {
        let fake = Fake::new().file("a.mp4", 10.0, (640, 360), 1).file("b.mp4", 6.0, (640, 360), 1);
        let mut p = Project::new(&fake.path("a.mp4"), None, 10.0, 0.0);
        let clip = |id: &str, file: &str, start: f64, end: f64| Clip { id: id.into(), path: fake.path(file), face: None, start, end, offset: None, volume: None, voice: None, cams: vec![] };
        // 둘째 조각은 파일(6초)보다 길게, 셋째 조각은 파일이 끝난 뒤에 잡혀 있다.
        p.clips = Some(vec![clip("1", "a.mp4", 2.0, 5.0), clip("2", "b.mp4", 1.0, 9.0), clip("3", "b.mp4", 20.0, 21.0), clip("4", "a.mp4", 6.0, 8.0)]);
        p.duration = 14.0;
        let out = fake.path("voice.pcm");
        voice(&fake, &p, &out).unwrap();
        let d = std::fs::read(&out).unwrap();
        assert_eq!(d.len(), 14 * 16000 * 2);
        let at = |t: f64| { let i = (t * 16000.0) as usize * 2; i16::from_le_bytes([d[i], d[i + 1]]) as f32 / 32767.0 };
        // 가짜 파일은 둘째 채널이 절반 크기다: 하나로 합치면 (1 + 0.5) / √2 배.
        let k = 1.5 * std::f32::consts::FRAC_1_SQRT_2;
        assert!((at(1.0) - wave(3.0) * k).abs() < 2e-4, "타임라인 1초 = a의 3초: {}", at(1.0));
        assert!((at(4.0) - wave(2.0) * k).abs() < 2e-4, "타임라인 4초 = b의 2초: {}", at(4.0));
        assert!([8.5, 10.9, 11.5].iter().all(|t| at(*t) == 0.0), "b는 6초에서 끝난다");
        assert!((at(12.5) - wave(6.5) * k).abs() < 2e-4, "앞의 소리가 모자라도 뒤의 말은 제자리다: {}", at(12.5));
        // 말소리가 2번 트랙이면(가짜 파일의 둘째 트랙은 부호가 반대다) 그 트랙을 뽑는다. 트랙이 하나뿐인 b는 그대로다.
        let fake = fake.file("two.mp4", 10.0, (640, 360), 2);
        p.clips.as_mut().unwrap()[0].path = fake.path("two.mp4");
        for (swap, sign) in [(false, 1.0), (true, -1.0)] {
            p.settings.swap_audio = swap;
            voice(&fake, &p, &out).unwrap();
            let d = std::fs::read(&out).unwrap();
            let at = |t: f64| { let i = (t * 16000.0) as usize * 2; i16::from_le_bytes([d[i], d[i + 1]]) as f32 / 32767.0 };
            assert!((at(1.0) - wave(3.0) * k * sign).abs() < 2e-4 && (at(4.0) - wave(2.0) * k).abs() < 2e-4, "{swap}: {} {}", at(1.0), at(4.0));
        }
        // 소리가 하나도 없으면 알려 준다.
        let quiet = Fake::new().file("c.mp4", 5.0, (640, 360), 0);
        assert!(voice(&quiet, &Project::new(&quiet.path("c.mp4"), None, 5.0, 0.0), &quiet.path("v.pcm")).is_err());
    }

    #[test]
    fn 내보내기() {
        let fake = Arc::new(Fake::new().file("s.mp4", 10.0, (640, 360), 1));
        let mut p = Project::new(&fake.path("s.mp4"), None, 10.0, 0.0);
        p.proposals = vec![Proposal::manual(Kind::Cut, 2.0, 7.0)];
        let tape = Arc::new(Mutex::new(Tape::default()));
        let seen = Mutex::new(vec![]);
        let t2 = tape.clone();
        export(fake.clone(), &p, move |size| { t2.lock().unwrap().size = size; Ok(Box::new(Rec(t2.clone()))) }, &|v| seen.lock().unwrap().push(v)).unwrap();
        let t = tape.lock().unwrap();
        assert!(t.done);
        assert_eq!(t.size, (640, 360));
        assert_eq!(t.frames.len(), 150, "5초 × 30장");
        assert_eq!(t.audio.len(), 5 * 48000 * 2);
        assert_eq!(&t.order[..4], &['v', 'a', 'v', 'a'], "그림과 소리를 번갈아 넣는다");
        // 30번째 장(1초) = 파일 1초, 90번째 장(3초) = 자른 곳을 건너뛴 파일 8초.
        assert_eq!(t.frames[30][..2], [time_code(1.0), fake.seed("s.mp4")]);
        assert_eq!(t.frames[90][..2], [time_code(8.0), fake.seed("s.mp4")]);
        assert!((t.audio[3 * 48000 * 2] - wave(8.0)).abs() < 1e-5);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 150);
        assert!(seen.windows(2).all(|w| w[1] > w[0]) && *seen.last().unwrap() == 1.0);
        // 남는 것이 없으면 파일을 만들기 전에 그만둔다.
        p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 10.0)];
        assert!(export(fake.clone(), &p, |_| panic!("열면 안 된다"), &|_| {}).is_err());
        // 쓰는 곳이 열리지 않으면 그 까닭을 그대로 알린다.
        p.proposals.clear();
        assert_eq!(export(fake.clone(), &p, |_| Err("디스크가 가득 찼습니다".into()), &|_| {}).unwrap_err(), "디스크가 가득 찼습니다");
    }

    #[test]
    fn 장면_그림과_작은_그림() {
        let fake = Arc::new(Fake::new().file("s.mp4", 10.0, (640, 360), 1).file("snd.wav", 3.0, (0, 0), 1));
        let mut p = Project::new(&fake.path("s.mp4"), None, 10.0, 0.0);
        p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 4.0)];
        let (png, jpg) = (fake.path("a.png"), fake.path("a.JPG"));
        snapshot(fake.clone(), &p, 6.0, None, &png).unwrap();
        let img = Img::open(&png).unwrap();
        assert_eq!((img.w, img.h), (640, 360));
        assert_eq!(img.at(5, 5)[..2], [time_code(6.0), fake.seed("s.mp4")], "타임라인 6초의 장면");
        snapshot(fake.clone(), &p, 6.0, Some(180.0), &jpg).unwrap();
        let small = Img::open(&jpg).unwrap();
        assert_eq!((small.w, small.h), (320, 180));
        assert_eq!(&std::fs::read(&jpg).unwrap()[..2], &[0xFF, 0xD8], "JPEG로 저장");
        // 작은 그림: 영상, 그림 파일, 빈 화면.
        let t = thumb(&*fake, &fake.path("s.mp4"), 2.0, 100.0).unwrap();
        assert!(t.starts_with("data:image/jpeg;base64,"));
        assert!(thumb(&*fake, &png, 0.0, 100.0).unwrap().starts_with("data:image/jpeg"));
        let clear = fake.path("clear.png");
        std::fs::write(&clear, Img::new(30, 20).png().unwrap()).unwrap();
        assert!(thumb(&*fake, &clear, 0.0, 100.0).unwrap().starts_with("data:image/png"), "투명한 그림은 PNG");
        assert!(thumb(&*fake, "/x/DuoCutRust/blank/빈 화면 14213D.mp4", 0.0, 100.0).unwrap().starts_with("data:image/jpeg"));
        assert_eq!(thumb(&*fake, &fake.path("snd.wav"), 0.0, 100.0).unwrap_err(), "그림을 만들지 못했습니다");
        // 파일 정보.
        assert_eq!(probe(&*fake, &clear).map(|i| (i.duration, i.width, i.height, i.audio)).unwrap(), (0.0, 30.0, 20.0, 0));
        assert_eq!(probe(&*fake, "/x/DuoCutRust/blank/빈 화면 14213D.mp4").unwrap().duration, BLANK_LENGTH);
        assert_eq!(probe(&*fake, &fake.path("s.mp4")).unwrap().width, 640.0);
        // 장면 줄.
        let s = strip(&*fake, &fake.path("s.mp4"), 5).unwrap();
        assert_eq!(s.len(), 5);
        assert!(s.iter().all(|x| x.starts_with("data:image/jpeg")));
        assert_ne!(s[0], s[4], "칸마다 다른 장면");
        assert_eq!(strip(&*fake, "/x/DuoCutRust/blank/빈 화면 14213D.mp4", 3).unwrap().len(), 3);
        assert!(strip(&*fake, &fake.path("snd.wav"), 3).is_err());
    }

    #[test]
    fn 화면_변화() {
        let mut fake = Fake::new().file("s.mp4", 10.0, (640, 360), 1);
        let a = activity(&fake, &fake.path("s.mp4"), 10.0).unwrap();
        assert_eq!((a.step, a.values.len()), (1.0, 10));
        assert_eq!(a.values[0], 0.0);
        assert!(a.values[1..].iter().all(|v| *v > 0.0 && *v < 0.05), "{:?}", a.values);
        assert_eq!(activity(&fake, &fake.path("s.mp4"), 1000.0).unwrap().step, 2.0);
        // 키프레임만 주는 엔진(4초 간격): 0.5~3.5초는 같은 장면, 4.5초에 새 장면 → 그 사이 전체에 변화를 적는다.
        fake.gop = 4.0;
        let k = activity(&fake, &fake.path("s.mp4"), 10.0).unwrap().values;
        assert_eq!(k[0], 0.0);
        assert!(k[1] > 0.0 && k[1] == k[2] && k[2] == k[3] && k[3] == k[4], "{k:?}");
        assert!(k[5] > 0.0 && k[5] == k[8]);
        assert_eq!(k[9], 0.0, "마지막 키프레임 뒤는 알 수 없다");
        // 열 수 없는 파일과 빈 화면은 변화가 없다고 본다.
        assert!(activity(&fake, "/없는/파일.mp4", 3.0).unwrap().values.iter().all(|v| *v == 0.0));
        assert_eq!(activity(&fake, "/x/DuoCutRust/blank/빈 화면 14213D.mp4", 3.0).unwrap().values, vec![0.0; 3]);
    }

    #[test]
    fn 소리_분석() {
        let fake = Fake::new().file("s.mp4", 6.0, (640, 360), 3).noise("screen.wav", 30.0, 0.0).noise("face.wav", 30.0, 0.5).file("mute.mp4", 5.0, (640, 360), 0);
        let e = envelopes(&fake, &fake.path("s.mp4")).unwrap();
        assert_eq!(e.len(), 2, "트랙은 둘까지만 본다");
        assert_eq!(e[0].len(), 200, "6초 / 30ms");
        assert!(e[0][150] > e[0][10] && e[0][10] > -80.0, "점점 커지는 소리: {} {}", e[0][10], e[0][150]);
        assert!(envelopes(&fake, &fake.path("mute.mp4")).unwrap().is_empty());
        assert!(envelopes(&fake, "/x/DuoCutRust/blank/빈 화면 14213D.mp4").unwrap().is_empty());
        // 얼굴 쪽 소리가 0.5초 늦게 시작한다.
        for track in [0, 1] {   // 트랙이 하나뿐이면 몇 번을 말해도 그 트랙을 쓴다
            let (offset, score) = sync(&fake, &fake.path("screen.wav"), track, &fake.path("face.wav")).unwrap().unwrap();
            assert!((offset - 0.5).abs() < 0.002 && score > 0.9, "{offset} {score}");
        }
        assert!(sync(&fake, &fake.path("screen.wav"), 0, &fake.path("mute.mp4")).unwrap_err().starts_with("오디오 트랙이 없습니다"));
        // 2번 트랙에만 목소리가 있는 녹화.
        let two = Fake::new().file("voice2.mp4", 30.0, (640, 360), 2).noise("face.wav", 30.0, 0.5).voice_at("voice2.mp4", 1);
        let (offset, score) = sync(&two, &two.path("voice2.mp4"), 1, &two.path("face.wav")).unwrap().unwrap();
        assert!((offset - 0.5).abs() < 0.002 && score > 0.9, "{offset} {score}");
        assert!(sync(&two, &two.path("voice2.mp4"), 0, &two.path("face.wav")).unwrap().is_none_or(|r| r.1 < 0.3), "1번 트랙에는 목소리가 없다");
        // 이어 붙인 영상의 내보내기에서도 빈 화면은 소리 없이 지나간다.
        let fake = Arc::new(fake);
        let mut p = Project::new("project-1", None, 2.0, 0.0);
        p.canvas = Some(vec![320, 180]);
        p.clips = Some(vec![Clip { id: "1".into(), path: "/x/DuoCutRust/blank/빈 화면 14213D.mp4".into(), face: None, start: 0.0, end: 1.0, offset: None, volume: None, voice: None, cams: vec![] },
            Clip { id: "2".into(), path: fake.path("mute.mp4"), face: None, start: 1.0, end: 2.0, offset: None, volume: None, voice: None, cams: vec![] }]);
        let tape = Arc::new(Mutex::new(Tape::default()));
        let t2 = tape.clone();
        export(fake.clone(), &p, move |size| { t2.lock().unwrap().size = size; Ok(Box::new(Rec(t2.clone()))) }, &|_| {}).unwrap();
        let t = tape.lock().unwrap();
        assert_eq!((t.frames.len(), t.frames[0], t.frames[45][1]), (60, [0x14, 0x21, 0x3D, 255], fake.seed("mute.mp4")));
        assert!(t.audio.len() == 2 * 48000 * 2 && t.audio.iter().all(|v| *v == 0.0));
    }

    /// 읽다가 끊긴 소리(뽑힌 네트워크 드라이브, 가운데가 상한 파일)의 앞부분만 주면, 못 읽은 곳에서 한 말을 조용한 곳으로 알고 잘라 낸다.
    #[test]
    fn 끊긴_소리를_조용한_것으로_치지_않는다() {
        let fake = Fake::new().file("s.mp4", 6.0, (640, 360), 2).broken("s.mp4", 0, 4.0).file("phone.mp4", 6.0, (640, 360), 2).broken("phone.mp4", 1, 0.0).file("odd.mp4", 6.0, (640, 360), 1).broken("odd.mp4", 0, 0.0)
            .file("mute.mp4", 6.0, (640, 360), 0).noise("screen.wav", 30.0, 0.0).broken("screen.wav", 0, 20.0).noise("face.wav", 30.0, 0.5);
        let read = |f: &str| envelopes(&fake, &fake.path(f));
        assert_eq!(read("s.mp4").unwrap_err(), BROKEN);
        // 풀지 못하는 둘째 트랙이 있어도 첫 트랙은 듣는다. 하나도 열리지 않으면 소리가 없는 영상이 아니라 못 읽은 영상이다.
        assert_eq!(read("phone.mp4").unwrap().len(), 1);
        assert_eq!(read("odd.mp4").unwrap_err(), BROKEN);
        // 말소리를 뽑을 때는 어느 영상인지 알리고 파일을 만들지 않는다. 그 트랙을 쓰지 않거나 소리가 없는 영상이면 그대로 된다.
        let out = fake.path("voice.pcm");
        let clip = |f: &str| Clip { id: f.into(), path: fake.path(f), face: None, start: 0.0, end: 6.0, offset: None, volume: None, voice: None, cams: vec![] };
        let mut p = Project::new("project-1", None, 12.0, 0.0);
        for f in ["s.mp4", "odd.mp4"] {
            p.clips = Some(vec![clip("phone.mp4"), clip(f)]);
            assert_eq!(voice(&fake, &p, &out).unwrap_err(), format!("소리를 끝까지 읽지 못했습니다: {f} ({BROKEN})"));
            assert!(!std::path::Path::new(&out).exists());
        }
        p.clips = Some(vec![clip("phone.mp4"), clip("mute.mp4")]);
        voice(&fake, &p, &out).unwrap();
        // 두 소리를 견주는 데는 읽은 만큼이면 된다.
        let (offset, score) = sync(&fake, &fake.path("screen.wav"), 0, &fake.path("face.wav")).unwrap().unwrap();
        assert!((offset - 0.5).abs() < 0.002 && score > 0.9, "{offset} {score}");
    }
}
