//! 소리를 읽는 자리가 밀리지 않는지 본다. 자막, 무음 자르기, 두 영상의 싱크가 모두 이것에 기댄다.
use duocut_engine::{Engine, Native};

/// sync.mov에는 같은 소리가 두 트랙에 0.4초 어긋나게 들어 있다(만드는 법: sync.py). 읽으면서 표본이 조금씩 늘거나 줄면 뒤로 갈수록 어긋나 일치도가 떨어진다.
#[test]
fn 소리의_자리가_밀리지_않는다() {
    let f = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sync.mov");
    let (offset, sure) = Native.sync(f, 1, f).unwrap().unwrap();
    assert!((offset + 0.4).abs() < 0.001 && sure > 0.9, "{offset}초, 일치도 {sure}");
}

/// tracks.mov에는 소리 트랙이 셋 있고, 차례대로 큰 소리, 가운데 소리, 작은 소리다(만드는 법: samples.py).
/// 앱은 앞의 둘만 읽어 1번을 마이크, 2번을 컴퓨터 소리로 본다. 차례가 뒤집히면 마이크 대신 엉뚱한 소리가 나온다.
#[test]
fn 소리_트랙의_차례는_파일에_적힌_대로다() {
    let level: Vec<f32> = Native.envelopes(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tracks.mov")).unwrap().iter().map(|x| x[x.len() / 2]).collect();
    assert!(matches!(level[..], [loud, middle] if loud > middle + 6.0), "{level:?}");
}
