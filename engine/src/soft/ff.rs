//! 개발·시험용: ffmpeg 명령으로 영상과 소리를 읽는 곳.
//! 윈도우용 공통 코드(soft)를 맥에서 진짜 영상으로 돌려 보는 데만 쓴다(DUOCUT_SOFT=1). 앱이 평소에 쓰는 길이 아니다.
use super::{image::{shrink, square, Img}, media::{Audio, Media, Sink, Video}};
use crate::{Probe, Res};
use std::{io::{Read, Write}, path::PathBuf, process::{Child, ChildStdin, ChildStdout, Command, Stdio}, sync::Arc};

pub struct Ff { ffmpeg: PathBuf, ffprobe: PathBuf }

struct Info { probe: Probe, rate: f64, channels: Vec<(f64, usize)> }

impl Ff {
    /// 이 컴퓨터에 ffmpeg가 있으면.
    pub fn find() -> Option<Ff> {
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
        let d = dirs.into_iter().find(|d| d.join("ffmpeg").is_file() && d.join("ffprobe").is_file())?;
        Some(Ff { ffmpeg: d.join("ffmpeg"), ffprobe: d.join("ffprobe") })
    }
    fn info(&self, path: &str) -> Res<Info> {
        let o = Command::new(&self.ffprobe).args(["-v", "error", "-show_entries", "format=duration:stream=codec_type,width,height,sample_aspect_ratio,avg_frame_rate,sample_rate,channels:stream_side_data=rotation", "-of", "json", path])
            .output().map_err(|e| format!("ffprobe를 실행하지 못했습니다: {e}"))?;
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).map_err(|_| format!("파일 정보를 읽지 못했습니다: {}", String::from_utf8_lossy(&o.stderr).trim()))?;
        let num = |x: &serde_json::Value| x.as_f64().or_else(|| x.as_str()?.parse().ok());
        let duration = num(&v["format"]["duration"]).ok_or("길이를 알 수 없는 파일입니다")?;
        let (mut size, mut rate, mut channels) = ((0.0, 0.0), 30.0, vec![]);
        for s in v["streams"].as_array().into_iter().flatten() {
            match s["codec_type"].as_str() {
                Some("video") if size.0 == 0.0 => {
                    let ratio = s["sample_aspect_ratio"].as_str().and_then(|r| r.split_once(':')).and_then(|(a, b)| Some(a.parse::<u64>().ok()? << 32 | b.parse::<u64>().ok()?));
                    size = (square(num(&s["width"]).unwrap_or(0.0) as usize, ratio.unwrap_or(0)) as f64, num(&s["height"]).unwrap_or(0.0));
                    // 눕혀 찍은 영상은 ffmpeg가 세워서 준다.
                    let turn = s["side_data_list"].as_array().into_iter().flatten().find_map(|d| num(&d["rotation"])).unwrap_or(0.0);
                    if (turn.abs() as i64) % 180 == 90 { size = (size.1, size.0); }
                    if let Some((a, b)) = s["avg_frame_rate"].as_str().and_then(|r| r.split_once('/')) { if let (Ok(a), Ok(b)) = (a.parse::<f64>(), b.parse::<f64>()) { if b > 0.0 && a > 0.0 { rate = a / b; } } }
                }
                Some("audio") => channels.push((num(&s["sample_rate"]).unwrap_or(48000.0), num(&s["channels"]).unwrap_or(2.0) as usize)),
                _ => {}
            }
        }
        Ok(Info { probe: Probe { duration, width: size.0, height: size.1, audio: channels.len() }, rate, channels })
    }
}

impl Media for Ff {
    fn probe(&self, path: &str) -> Res<Probe> { Ok(self.info(path)?.probe) }
    fn video(&self, path: &str) -> Res<Box<dyn Video>> {
        let i = self.info(path)?;
        if i.probe.width < 1.0 { return Err("영상이 없는 파일입니다".into()); }
        Ok(Box::new(FfVideo { ffmpeg: self.ffmpeg.clone(), path: path.into(), size: (i.probe.width as usize, i.probe.height as usize), length: i.probe.duration, rate: i.rate, run: None, cur: None }))
    }
    fn audio(&self, path: &str, index: usize) -> Res<Box<dyn Audio>> {
        let i = self.info(path)?;
        let (rate, ch) = *i.channels.get(index).ok_or("그 소리 트랙이 없습니다")?;
        Ok(Box::new(FfAudio { ffmpeg: self.ffmpeg.clone(), path: path.into(), index, rate, ch: ch.max(1), run: None }))
    }
}

struct Pipe { child: Child, out: ChildStdout }
impl Drop for Pipe { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
fn spawn(ffmpeg: &PathBuf, args: &[String]) -> Res<Pipe> {
    let mut child = Command::new(ffmpeg).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("ffmpeg를 실행하지 못했습니다: {e}"))?;
    let out = child.stdout.take().ok_or("ffmpeg의 출력을 읽지 못했습니다")?;
    Ok(Pipe { child, out })
}
/// 꼭 n바이트를 읽는다. 끝나서 모자라면 false.
fn fill(out: &mut ChildStdout, buf: &mut [u8]) -> bool {
    let mut got = 0;
    while got < buf.len() { match out.read(&mut buf[got..]) { Ok(0) | Err(_) => return false, Ok(n) => got += n } }
    true
}

/// 영상의 한 구간을 차례로 풀고 있는 ffmpeg. start부터 1/rate초 간격으로 next번째 장면을 읽을 차례다.
struct Run { pipe: Pipe, start: f64, next: u64, size: (usize, usize), div: usize }
struct FfVideo { ffmpeg: PathBuf, path: String, size: (usize, usize), length: f64, rate: f64, run: Option<Run>, cur: Option<(f64, f64, Arc<Img>)> }
impl Video for FfVideo {
    fn frame(&mut self, time: f64, max: (usize, usize)) -> Res<Arc<Img>> {
        let step = 1.0 / self.rate;
        let div = shrink(self.size.0, self.size.1, max);
        if let Some((a, b, img)) = &self.cur { if self.run.as_ref().is_some_and(|r| r.div <= div) && time >= *a - 1e-4 && time < *b - 1e-4 { return Ok(img.clone()); } }
        // 이어서 읽을 수 있으면(조금 앞) 그대로, 아니면 그 자리에서 새로 시작한다.
        let ok = self.run.as_ref().is_some_and(|r| r.div <= div && { let at = r.start + r.next as f64 * step; time >= at - 1e-4 && time < at + 1.0 });
        if !ok {
            let (w, h) = ((self.size.0 / div / 2 * 2).max(2), (self.size.1 / div / 2 * 2).max(2));
            let start = (time.min(self.length - step).max(0.0) / step).floor() * step;
            // 그 장면이 반올림 때문에 빠지지 않게 조금 앞에서부터 청한다.
            let args = ["-v", "error", "-ss", &format!("{:.6}", (start - step * 0.25).max(0.0)), "-i", &self.path, "-an", "-sn", "-vf", &format!("scale={w}:{h}"), "-fps_mode", "passthrough", "-pix_fmt", "bgra", "-f", "rawvideo", "-"].map(String::from);
            self.run = Some(Run { pipe: spawn(&self.ffmpeg, &args)?, start, next: 0, size: (w, h), div });
            self.cur = None;
        }
        let r = self.run.as_mut().unwrap();
        let mut buf = vec![0u8; r.size.0 * r.size.1 * 4];
        loop {
            let at = r.start + r.next as f64 * step;
            if self.cur.is_some() && at > time + 1e-4 { break; }
            if !fill(&mut r.pipe.out, &mut buf) {
                // 파일이 끝났다: 마지막으로 읽은 장면을 계속 쓴다.
                if let Some((a, _, img)) = self.cur.take() { self.cur = Some((a, f64::INFINITY, img)); break; }
                return Err("장면을 읽지 못했습니다".into());
            }
            r.next += 1;
            if at + step > time + 1e-4 || self.cur.is_none() {
                let img = Img::from_bgra(&buf, r.size.0, r.size.1, r.size.0 * 4, false).ok_or("장면을 읽지 못했습니다")?;
                self.cur = Some((at, at + step, Arc::new(img)));
            }
            if at + step > time + 1e-4 { break; }
        }
        Ok(self.cur.as_ref().unwrap().2.clone())
    }
}

struct FfAudio { ffmpeg: PathBuf, path: String, index: usize, rate: f64, ch: usize, run: Option<(Pipe, f64, u64)> }
impl Audio for FfAudio {
    fn rate(&self) -> f64 { self.rate }
    fn channels(&self) -> usize { self.ch }
    fn seek(&mut self, time: f64) -> Res<()> {
        // 값만 이어서 나오므로 시간이 적혀 있지 않다. 파일보다 늦게 시작하는 소리는 앞을 조용하게 채워 받아야 제때 난다.
        let args = ["-v", "error", "-ss", &format!("{time:.6}"), "-i", &self.path, "-map", &format!("0:a:{}", self.index), "-vn", "-af", "aresample=async=1:first_pts=0", "-f", "f32le", "-acodec", "pcm_f32le", "-"].map(String::from);
        self.run = Some((spawn(&self.ffmpeg, &args)?, time, 0));
        Ok(())
    }
    fn next(&mut self) -> Res<Option<(f64, Vec<f32>)>> {
        if self.run.is_none() { self.seek(0.0)?; }
        let (pipe, start, done) = self.run.as_mut().unwrap();
        let mut buf = vec![0u8; 4096 * self.ch * 4];
        // 끝에서는 남은 만큼만 온다.
        let mut got = 0;
        while got < buf.len() { match pipe.out.read(&mut buf[got..]) { Ok(0) | Err(_) => break, Ok(n) => got += n } }
        let frames = got / (self.ch * 4);
        if frames == 0 { return Ok(None); }
        let time = *start + *done as f64 / self.rate;
        *done += frames as u64;
        Ok(Some((time, buf[..frames * self.ch * 4].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())))
    }
}

/// 시험용으로 mp4를 쓴다. 장면은 윈도우의 압축기에 넘기는 것과 똑같은 바이트(NV12, BT.709)로 넘긴다.
/// 소리는 따로 모아 두었다가 끝에 합친다.
pub struct FfSink { ffmpeg: PathBuf, path: String, size: (usize, usize), sound_rate: u32, child: Child, video: Option<ChildStdin>, sound: std::fs::File, frames: u64, heard: u64 }
impl FfSink {
    /// rate: 영상과 소리에 쓸 양(초당 비트). None이면 화질을 먼저 챙긴다.
    pub fn open(ff: &Ff, path: &str, size: (usize, usize), rate: Option<(u32, u32)>) -> Res<FfSink> {
        let color = ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];
        let much = match rate { None => vec!["-crf".into(), "12".into()], Some((v, _)) => ["-b:v", &v.to_string(), "-maxrate", &v.to_string(), "-bufsize", &(v * 2).to_string()].map(String::from).to_vec() };
        let mut child = Command::new(&ff.ffmpeg).args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-s", &format!("{}x{}", size.0, size.1), "-r", "30"]).args(color).args(["-i", "-", "-c:v", "libx264", "-preset", "veryfast"]).args(much).args(["-pix_fmt", "yuv420p"]).args(color).arg(format!("{path}.video.mp4"))
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().map_err(|e| format!("ffmpeg를 실행하지 못했습니다: {e}"))?;
        let video = child.stdin.take();
        let sound = std::fs::File::create(format!("{path}.sound.f32")).map_err(|e| e.to_string())?;
        Ok(FfSink { ffmpeg: ff.ffmpeg.clone(), path: path.into(), size, sound_rate: rate.map_or(192_000, |r| r.1), child, video, sound, frames: 0, heard: 0 })
    }
    fn parts(&self) -> (String, String) { (format!("{}.video.mp4", self.path), format!("{}.sound.f32", self.path)) }
}
/// 쓰다가 그만둬도 따로 모아 둔 파일을 남기지 않는다.
impl Drop for FfSink { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); let (v, a) = self.parts(); let _ = (std::fs::remove_file(v), std::fs::remove_file(a)); } }
impl Sink for FfSink {
    fn video(&mut self, f: &Img) -> Res<()> {
        if (f.w, f.h) != self.size { return Err("장면 크기가 맞지 않습니다".into()); }
        self.frames += 1;
        self.video.as_mut().ok_or("닫힌 파일입니다")?.write_all(&f.nv12()).map_err(|e| format!("장면을 쓰지 못했습니다: {e}"))
    }
    fn audio(&mut self, x: &[f32]) -> Res<()> {
        self.heard += x.len() as u64 / 2;
        let bytes: Vec<u8> = x.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.sound.write_all(&bytes).map_err(|e| format!("소리를 쓰지 못했습니다: {e}"))
    }
    fn finish(mut self: Box<Self>) -> Res<()> {
        drop(self.video.take());
        if !self.child.wait().map_err(|e| e.to_string())?.success() { return Err("영상을 쓰지 못했습니다".into()); }
        let (v, a) = self.parts();
        let ok = Command::new(&self.ffmpeg).args(["-v", "error", "-y", "-i", &v, "-f", "f32le", "-ar", "48000", "-ac", "2", "-i", &a, "-c:v", "copy", "-c:a", "aac", "-b:a", &self.sound_rate.to_string(), &self.path]).status().map_err(|e| e.to_string())?.success();
        if ok { Ok(()) } else { Err("영상과 소리를 합치지 못했습니다".into()) }
    }
}

/// 윈도우에서 도는 것과 같은 시험을 ffmpeg로 돌린다. 시험 자체가 맞는지도 이것으로 확인한다. ffmpeg가 없으면 건너뛴다.
#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::soft::{round::{self, Kit}, small};
    pub fn kit() -> Option<Kit> {
        let Some(ff) = Ff::find() else { round::skip("ffmpeg가 있어야 하는 시험입니다"); return None };
        let sink = Ff::find()?;
        Some(Kit { media: Arc::new(ff), open: Box::new(move |path, size, rate| FfSink::open(&sink, path, size, rate).map(|s| Box::new(s) as Box<dyn Sink>)) })
    }
    fn with(test: fn(&Kit)) { if let Some(k) = kit() { test(&k) } }
    /// 시험용 파일을 ffmpeg 명령으로 만든다.
    pub fn make(args: &[&str]) { assert!(Command::new(Ff::find().unwrap().ffmpeg).args(["-v", "error", "-y"]).args(args).status().unwrap().success(), "{args:?}"); }
    #[test]
    fn 제때의_장면이_나온다() { with(round::제때의_장면이_나온다); }
    #[test]
    fn 크기를_바꿔도_같은_장면이다() { with(round::크기를_바꿔도_같은_장면이다); }
    #[test]
    fn 색과_밝기가_그대로다() { with(round::색과_밝기가_그대로다); }
    #[test]
    fn 소리가_제때_난다() { with(round::소리가_제때_난다); }
    #[test]
    fn 다른_곳에서_찍은_영상도_장면이_빠지지_않는다() { with(round::다른_곳에서_찍은_영상도_장면이_빠지지_않는다); }
    #[test]
    fn 잘라_내거나_늦춘_영상도_제때_나온다() { with(round::잘라_내거나_늦춘_영상도_제때_나온다); }
    /// 캠코더(HDV)의 영상은 1440x1080으로 저장되고 1920x1080으로 보인다. 저장된 모양 그대로 쓰면 사람이 홀쭉해진다.
    #[test]
    fn 점이_정사각형이_아닌_영상은_펼쳐서_읽는다() {
        with(|k| {
            let room = round::Room::new();
            let file = room.path("hdv.mp4");
            // 저장된 크기는 405x540, 보이는 크기는 540x540인 하얀 상자
            make(&["-f", "lavfi", "-i", "color=black:s=1440x1080:r=30:d=0.4,drawbox=x=500:y=270:w=405:h=540:color=white:t=fill,setsar=4/3", "-pix_fmt", "yuv420p", &file]);
            let i = k.media.probe(&file).unwrap();
            assert_eq!((i.width, i.height), (1920.0, 1080.0));
            let img = k.media.video(&file).unwrap().frame(0.1, (1920, 1080)).unwrap();
            let long = |n: usize, at: &dyn Fn(usize) -> [u8; 4]| (0..n).filter(|i| at(*i)[1] > 128).count() as i64;
            let (w, h) = (long(img.w, &|x| img.at(x, 540)), long(img.h, &|y| img.at(960, y)));
            assert!((w - 540).abs() <= 4 && (h - 540).abs() <= 4, "{w}x{h}");
        });
    }
    /// 윈도우 엔진이 쓰는 길(small::copy)을 그대로 돌린다.
    #[test]
    fn 작은_사본을_만든다() {
        with(|k| round::작은_사본을_만든다(k, &|path, to, bytes| {
            let i = k.media.probe(path)?;
            small::shrink(&i, path, to, bytes, 96_000.0, &|_| {}, &|part, r, f| small::copy(k.media.clone(), &i, path, r.size, (k.open)(part, r.size, Some((r.video, r.audio)))?, f))
        }, 20));
    }
}
