//! 영상과 소리를 읽고 쓰는 곳과의 약속. 운영체제마다 하나씩 만든다(윈도우: Media Foundation).
use super::image::Img;
use crate::{Probe, Res};
use std::{path::Path, sync::Arc};

pub trait Media: Send + Sync {
    /// 길이·크기(바로 세운 크기)·소리 트랙 수. 영상이 없으면 크기가 0이다.
    fn probe(&self, path: &str) -> Res<Probe>;
    fn video(&self, path: &str) -> Res<Box<dyn Video>>;
    /// index번째 소리 트랙.
    fn audio(&self, path: &str, index: usize) -> Res<Box<dyn Audio>>;
    /// 사람만 남기는 가림판(프레임과 같은 크기, 0~255). 이 컴퓨터에서 못 하면 None.
    fn matte(&self, _frame: &Img) -> Option<Vec<u8>> { None }
    fn can_matte(&self) -> bool { false }
}

pub trait Video: Send {
    /// 그 시간에 보이는 프레임(바로 세운 것). 가로·세로가 max보다 크면 줄여서 줘도 된다.
    fn frame(&mut self, time: f64, max: (usize, usize)) -> Res<Arc<Img>>;
    /// 그 시간 근처의 프레임과 그 프레임의 실제 시간. 빨리 찾는 것이 먼저라, 바로 앞의 키프레임을 줘도 된다.
    fn near(&mut self, time: f64, max: (usize, usize)) -> Res<(Arc<Img>, f64)> { self.frame(time, max).map(|i| (i, time)) }
}

pub trait Audio: Send {
    fn rate(&self) -> f64;
    fn channels(&self) -> usize;
    /// 이 시간(또는 조금 앞)부터 다시 읽게 한다.
    fn seek(&mut self, time: f64) -> Res<()>;
    /// 다음 덩어리: (첫 샘플의 시간, 채널이 번갈아 든 샘플들). 끝이면 None.
    fn next(&mut self) -> Res<Option<(f64, Vec<f32>)>>;
}

/// 결과 파일을 쓰는 곳. 영상은 30장/초, 소리는 48kHz 두 채널.
pub trait Sink {
    fn video(&mut self, frame: &Img) -> Res<()>;
    fn audio(&mut self, pcm: &[f32]) -> Res<()>;
    fn finish(self: Box<Self>) -> Res<()>;
}

/// 폴더를 뺀 파일 이름.
pub fn name(path: &str) -> String { Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }
fn ext(path: &str, list: &[&str]) -> bool { Path::new(path).extension().is_some_and(|e| list.contains(&e.to_string_lossy().to_lowercase().as_str())) }
pub fn is_video(path: &str) -> bool { ext(path, &["mov", "mp4", "m4v", "mkv", "webm"]) }
/// 이 코드(soft/image.rs)로 열 수 있는 그림의 확장자. 여기에 더하려면 Cargo.toml의 image에서 그 형식을 켜야 한다.
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];
pub fn is_image(path: &str) -> bool { ext(path, PICTURES) }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 파일_종류를_가린다() {
        assert!(is_video("/a/b.MP4") && is_video("c.mov") && is_video("a.mkv") && !is_video("c.png") && !is_video("mp4"));
        assert!(is_image("x.JPG") && !is_image("x.heic"));
        // 빈 화면: 예전 버전의 폴더, 지금 폴더, 윈도우의 경로, 풀어 쓴 한글.
        for p in ["/Users/x/Library/Application Support/DuoCut/blank/빈 화면 14213D.mp4", "/Users/x/Library/Application Support/DuoCutRust/blank/빈 화면 14213D.mp4",
            r"C:\Users\x\AppData\Roaming\DuoCutRust\blank\빈 화면 14213D.mp4", "/a/blank/\u{1107}\u{1175}\u{11AB} \u{1112}\u{116A}\u{1106}\u{1167}\u{11AB} 14213D.mp4"] {
            assert_eq!(blank_hex(p).as_deref(), Some("#14213D"), "{p}");
        }
        for p in ["/Users/x/DuoCutRust/blank/빈 화면 14213Z.mp4", "/Users/x/DuoCutRust/blank/빈 화면 14213D 사본.mp4", "/Users/x/Movies/빈 화면 14213D.mp4", "/DuoCutRust/blank/a.mp4", "빈 화면 14213D.mp4", "blank", ""] {
            assert_eq!(blank_hex(p), None, "{p}");
        }
    }
}
