//! 맥의 미리보기를 창 없이 시험한다. 틀지는 않으므로 소리도 나지 않는다.
//! 미리보기는 프로그램의 첫 줄기(main)에서만 다룰 수 있는데 러스트의 시험 틀은 시험마다 다른 줄기를 쓴다. 그래서 이 파일만 자기 main을 쓴다.
#![cfg_attr(target_os = "macos", no_main)]
#![cfg(target_os = "macos")]
use duocut_core::{Clip, Project};
use duocut_engine::{soft::ff::Ff, Engine, Native, NativeStage, Stage};
use std::{ffi::c_void, process::Command, time::{Duration, Instant}};

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" { fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, once: u8) -> i32; static kCFRunLoopDefaultMode: *const c_void; }
/// 첫 줄기에 쌓인 일을 s초 동안 한다.
fn pump(s: f64) { let end = Instant::now() + Duration::from_secs_f64(s); while Instant::now() < end { unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.002, 0); } } }
/// 되기를 기다린다. 10초가 지나도 안 되면 그대로 돌아간다(뒤의 확인에서 걸린다).
fn until(ok: impl Fn() -> bool) { for _ in 0..500 { if ok() { break; } pump(0.02); } }

/// 다시 만드는 데는 0.05초쯤 걸리고, 앱은 영상을 끼워 넣자마자 그 자리로 옮긴다. 예전에는 그 옮김이 사라져서 옛 자리에 서 있었다.
fn 새로_만드는_동안_옮긴_자리로_간다(files: &[String; 2]) {
    let one = Project::new(&files[0], None, 20.0, 0.0);
    let clip = |path: &str, end: f64| Clip { id: path.into(), path: path.into(), face: None, start: 0.0, end, offset: None, volume: None, voice: None, cams: vec![] };
    let mut two = one.clone();
    (two.duration, two.clips) = (24.0, Some(vec![clip(&files[0], 20.0), clip(&files[1], 4.0)]));
    let at = |t: f64| (NativeStage.state().time - t).abs() < 0.05;
    let load = |p: &Project| { NativeStage.load(Some(p), 2.0); };
    let made = |len: f64| { until(|| (NativeStage.state().length - len).abs() < 0.1); pump(0.3); };
    for wait in [0.0, 0.002, 0.01] {
        for (back, place) in [(false, 20.5), (true, 23.5)] {
            load(&one);
            made(20.0);
            assert!(at(2.0), "불러올 때 정한 자리: {}", NativeStage.state().time);
            load(&two);
            pump(wait);
            if back { NativeStage.seek_out(-0.5) } else { NativeStage.seek(place) }
            made(24.0);
            assert!(at(place), "{wait}초 뒤에 {place}초로 옮겼는데 {}초에 있다", NativeStage.state().time);
        }
    }
}

/// 파일이 없는 편집을 닫고 새로 만들면, 앞 편집의 오류가 아니라 무엇을 넣으라는 안내가 보여야 한다(오류가 비어 있을 때 보인다).
fn 빈_편집에는_앞_편집의_오류가_없다(files: &[String; 2]) {
    let mut empty = Project::new("project-새것", None, 0.0, 0.0);
    empty.clips = Some(vec![]);
    for next in [None, Some(&empty)] {
        NativeStage.load(Some(&Project::new(&format!("{}.없음", files[0]), None, 5.0, 0.0)), 0.0);
        until(|| !NativeStage.state().error.is_empty());
        assert!(!NativeStage.state().error.is_empty(), "없는 파일인데 오류가 없다");
        NativeStage.load(next, 0.0);
        pump(0.3);
        assert_eq!(NativeStage.state().error, "");
    }
}

/// 빠르기를 바꾸면 바로 보여 주고, 높낮이를 지킨 소리는 뒤에서 만들어 갈아 끼운다. 그 사이에도 보던 자리에 그대로 있다.
fn 빠르기를_바꾼_소리는_뒤에서_만든다(files: &[String; 2]) {
    let dir = std::path::Path::new(&files[0]).parent().unwrap();
    let (src, home) = (dir.join("소리.mp4"), dir.join("자료"));
    std::fs::create_dir_all(&home).unwrap();
    Native.home(&home.to_string_lossy());
    assert!(Command::new("ffmpeg").args(["-v", "error", "-y", "-i", &files[0], "-f", "lavfi", "-i", "sine=440:d=20", "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac"]).arg(&src).status().unwrap().success());
    let mut p = Project::new(&src.to_string_lossy(), None, 20.0, 0.0);
    p.set_speed(4.0, 12.0, 4.0, false);
    let made = || std::fs::read_dir(home.join("pace")).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "caf")).collect::<Vec<_>>();
    NativeStage.load(Some(&p), 8.0);
    until(|| (NativeStage.state().length - 14.0).abs() < 0.1);
    let s = NativeStage.state();
    assert!((s.length - 14.0).abs() < 0.1 && made().is_empty(), "소리를 만드는 동안 기다리지 않는다: {}", s.length);
    pump(0.2);
    NativeStage.seek(10.0);
    until(|| made().len() == 1);
    pump(0.5);
    let s = NativeStage.state();
    assert!(made().len() == 1 && s.error.is_empty() && (s.length - 14.0).abs() < 0.1, "{} {}", made().len(), s.error);
    assert!((s.time - 10.0).abs() < 0.15 && (s.out - 5.5).abs() < 0.05, "{} {}", s.time, s.out);
    NativeStage.load(None, 0.0);
    for f in made().iter().chain([&src]) { let _ = std::fs::remove_file(f); }
    for d in [home.join("pace"), home] { let _ = std::fs::remove_dir(d); }
}

/// 시험 틀이 하는 만큼만 한다: 이름 고르기, 목록, 결과 알리기.
#[no_mangle]
pub extern "C" fn main() -> i32 {
    let all: [(&str, fn(&[String; 2])); 3] = [("새로_만드는_동안_옮긴_자리로_간다", 새로_만드는_동안_옮긴_자리로_간다), ("빈_편집에는_앞_편집의_오류가_없다", 빈_편집에는_앞_편집의_오류가_없다), ("빠르기를_바꾼_소리는_뒤에서_만든다", 빠르기를_바꾼_소리는_뒤에서_만든다)];
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--list") { for (n, _) in all { println!("{n}: test"); } return 0; }
    let names: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let run: Vec<_> = all.iter().filter(|(n, _)| (names.is_empty() || names.iter().any(|a| n.contains(a.as_str()))) && !args.iter().any(|a| a == "--ignored")).collect();
    println!("\nrunning {} tests", run.len());
    let (mut bad, mut skipped) = (0, 0);
    if Ff::find().is_none() {
        eprintln!("건너뜀: ffmpeg가 있어야 하는 시험입니다");
        skipped = run.len();
    } else if !run.is_empty() {
        let dir = std::env::temp_dir().join(format!("duocut-stage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [("긴 영상.mp4", 20), ("짧은 영상.mp4", 4)].map(|(name, len)| {
            let f = dir.join(name).to_string_lossy().to_string();
            assert!(Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("testsrc2=s=320x180:r=30:d={len}"), "-pix_fmt", "yuv420p", "-c:v", "libx264", "-preset", "veryfast", &f]).status().expect("ffmpeg 실행").success());
            f
        });
        for (name, f) in &run {
            let ok = std::panic::catch_unwind(|| f(&files)).is_ok();
            bad += !ok as usize;
            println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
        }
        for f in &files { let _ = std::fs::remove_file(f); }
        let _ = std::fs::remove_dir(&dir);
    }
    println!("\ntest result: {}. {} passed; {bad} failed; {skipped} ignored; 0 measured; {} filtered out\n", if bad == 0 { "ok" } else { "FAILED" }, run.len() - bad - skipped, all.len() - run.len());
    if bad == 0 { 0 } else { 101 }
}
