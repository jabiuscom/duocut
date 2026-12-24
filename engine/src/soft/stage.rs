//! 미리보기. 창에 바로 그리지 못하는 곳(윈도우)에서, 장면을 그려 화면(웹)에 넘겨준다.
//! 시계는 컴퓨터의 시간을 따른다. 그리는 것이 늦으면 장면을 건너뛸 뿐 시간은 밀리지 않는다.
use super::{media::Media, mix::{Mixer, RATE}, paint::Painter, plan::Plan, run::FPS};
use crate::{Mark, Stage, StageState};
use duocut_core::Project;
use std::{sync::{Arc, Condvar, Mutex, MutexGuard}, time::{Duration, Instant}};

/// 미리보기 장면의 짧은 쪽 크기. 크면 선명하지만 그리는 데 오래 걸린다.
const HEIGHT: f64 = 720.0;

#[derive(Default)]
struct State {
    /// 새로 열 편집(None이면 비운다)
    job: Option<Option<Project>>,
    /// 열고 나서 갈 자리: (결과 영상의 시간인지, 시간). 맡긴 때부터 다 열 때까지만 있고, 그 사이에 옮기면 옮긴 자리로 바뀐다
    want: Option<(bool, f64)>,
    plan: Option<Arc<Plan>>,
    /// 계획이 바뀔 때마다 오른다
    edition: u64,
    playing: bool,
    /// 재생을 시작한 때. pos는 그때(멈춰 있으면 지금)의 결과 시간
    since: Option<Instant>,
    pos: f64,
    /// 같은 자리라도 다시 그려야 한다
    again: bool,
    serial: u64,
    jpeg: Option<Arc<Vec<u8>>>,
    boxes: Vec<Mark>,
    error: String,
    ready: bool,
    stop: bool,
    ms: f64,
}
impl State {
    fn length(&self) -> f64 { self.plan.as_ref().map_or(0.0, |p| p.length) }
    /// 지금의 결과 시간. 끝에 닿으면 멈춘다.
    fn out(&mut self) -> f64 {
        let Some(t0) = self.since else { return self.pos };
        let t = self.pos + t0.elapsed().as_secs_f64();
        if t < self.length() { return t; }
        (self.playing, self.since, self.pos) = (false, None, self.length());
        self.pos
    }
    fn go(&mut self, out: f64) {
        self.pos = out.clamp(0.0, self.length());
        if self.playing { self.since = Some(Instant::now()); }
        self.again = true;
    }
    /// 타임라인 시간으로 옮긴다. whole이면 결과 영상의 시간이고, 그때 음수는 끝에서부터 센다.
    fn to(&mut self, whole: bool, time: f64) {
        if self.want.is_some() { self.want = Some((whole, time)); }
        let Some(p) = self.plan.clone() else { return };
        self.go(if !whole { p.output(time) } else if time < 0.0 { p.length + time } else { time });
    }
    fn clear(&mut self, error: String) {
        (self.plan, self.playing, self.since, self.pos, self.jpeg, self.ready, self.error) = (None, false, None, 0.0, None, false, error);
        self.boxes.clear();
        self.edition += 1;
        self.serial += 1;
    }
}

struct Inner { media: Arc<dyn Media>, s: Mutex<State>, wake: Condvar, mix: Mutex<Option<(u64, Mixer)>> }
impl Inner { fn lock(&self) -> MutexGuard<'_, State> { self.s.lock().unwrap_or_else(|e| e.into_inner()) } }

pub struct SoftStage { inner: Arc<Inner> }

impl SoftStage {
    pub fn new(media: Arc<dyn Media>) -> SoftStage {
        let inner = Arc::new(Inner { media, s: Default::default(), wake: Condvar::new(), mix: Mutex::new(None) });
        let i = inner.clone();
        let _ = std::thread::Builder::new().name("duocut-stage".into()).spawn(move || work(i));
        SoftStage { inner }
    }
    /// 최근 장면을 그리는 데 걸린 평균 시간(ms).
    pub fn render_ms(&self) -> Option<f64> { let s = self.inner.lock(); (s.ms > 0.0).then_some(s.ms) }
    fn with(&self, f: impl FnOnce(&mut State)) { f(&mut self.inner.lock()); self.inner.wake.notify_all(); }
}
impl Drop for SoftStage { fn drop(&mut self) { self.with(|s| s.stop = true); } }

/// 장면을 그리는 줄기. 그릴 것이 생기면 그리고, 없으면 쉰다.
fn work(inner: Arc<Inner>) {
    let mut painter = Painter::new(inner.media.clone());
    let mut shown: Option<(u64, i64)> = None;
    // DUOCUT_STAGE_LOG=1이면 2초마다 몇 장을 그렸는지 적는다(느린 PC에서 원인을 찾을 때 쓴다).
    let (log, mut count, mut since) = (std::env::var_os("DUOCUT_STAGE_LOG").is_some(), 0u32, Instant::now());
    loop {
        let mut s = inner.lock();
        if s.stop { return; }
        if let Some(p) = s.job.take() {
            drop(s);
            // 파일을 여는 일은 오래 걸릴 수 있어 잠금 밖에서 한다. 아직 아무것도 넣지 않은 편집은 열 것이 없을 뿐 잘못이 아니다.
            let made = p.as_ref().filter(|p| !p.track().is_empty()).map(|p| Plan::new(p, &*inner.media, Some(HEIGHT)));
            let mut s = inner.lock();
            if s.job.is_some() { continue; }   // 그 사이에 더 새 편집이 왔다
            let want = s.want.take();
            match made {
                None => s.clear(String::new()),
                Some(Err(e)) => s.clear(e),
                Some(Ok(plan)) => {
                    painter.keep(&plan);
                    s.plan = Some(Arc::new(plan));
                    s.edition += 1;
                    s.error.clear();
                    let (whole, time) = want.unwrap_or_default();
                    s.to(whole, time);
                }
            }
            continue;
        }
        let Some(plan) = s.plan.clone() else { drop(inner.wake.wait(s)); continue };
        let out = s.out();
        let key = (s.edition, (out * FPS).floor() as i64);
        if !s.again && shown == Some(key) {
            // 할 일이 없다: 재생 중이면 다음 장면 때까지, 아니면 누가 깨울 때까지 쉰다.
            if s.playing { drop(inner.wake.wait_timeout(s, Duration::from_secs_f64(((key.1 + 1) as f64 / FPS - out).clamp(0.001, 0.05)))); } else { drop(inner.wake.wait(s)); }
            continue;
        }
        s.again = false;
        drop(s);
        let began = Instant::now();
        let made = painter.frame(&plan, out.min(plan.length - 1.0 / FPS).max(0.0)).and_then(|(img, boxes)| Ok((img.jpeg(82)?, boxes)));
        let mut s = inner.lock();
        shown = Some(key);
        if s.edition != key.0 { continue; }   // 그리는 동안 편집이 바뀌었다
        match made {
            Ok((jpeg, boxes)) => {
                let ms = began.elapsed().as_secs_f64() * 1000.0;
                s.ms = if s.ms > 0.0 { s.ms * 0.9 + ms * 0.1 } else { ms };
                count += 1;
                if log && since.elapsed().as_secs_f64() >= 2.0 {
                    crate::log(&format!("미리보기: {:.1}장/초, 한 장에 {:.1}ms", count as f64 / since.elapsed().as_secs_f64(), s.ms));
                    (count, since) = (0, Instant::now());
                }
                (s.jpeg, s.boxes, s.ready) = (Some(Arc::new(jpeg)), boxes, true);
                s.serial += 1;
                s.error.clear();
            }
            Err(e) => s.error = e,
        }
    }
}

impl Stage for SoftStage {
    /// 그림은 화면(웹)이 그리므로 창에 놓을 것이 없다.
    fn place(&self, _: *mut std::ffi::c_void, _: f64, _: f64, _: f64, _: f64) {}
    fn load(&self, p: Option<&Project>, time: f64) { self.with(|s| (s.job, s.want) = (Some(p.cloned()), Some((false, time)))); }
    /// 고른 것의 테두리도 화면(웹)이 그린다.
    fn mark(&self, _: Option<&Mark>) {}
    fn seek_out(&self, time: f64) { self.with(|s| s.to(true, time)); }
    fn play(&self, on: bool) {
        self.with(|s| {
            if s.plan.is_none() || on == s.playing { return; }
            if on {
                if s.pos >= s.length() - 0.05 { s.pos = 0.0; }   // 끝에서 누르면 처음부터
                (s.playing, s.since, s.again) = (true, Some(Instant::now()), true);
            } else {
                let now = s.out();
                (s.playing, s.since, s.pos) = (false, None, now);
            }
        });
    }
    fn seek(&self, time: f64) { self.with(|s| s.to(false, time)); }
    fn state(&self) -> StageState {
        let mut s = self.inner.lock();
        let out = s.out();
        let (time, length) = (s.plan.as_ref().map_or(0.0, |p| p.source(out)), s.length());
        StageState { time, out, length, playing: s.playing, ready: s.ready, error: s.error.clone(), boxes: Some(s.boxes.clone()) }
    }
    fn soft(&self) -> bool { true }
    fn frame(&self, after: u64) -> Option<(u64, Arc<Vec<u8>>)> {
        let s = self.inner.lock();
        if s.serial <= after { return None; }
        Some((s.serial, s.jpeg.clone().unwrap_or_default()))
    }
    fn audio(&self, from: f64, seconds: f64) -> Vec<u8> {
        let (plan, edition) = { let s = self.inner.lock(); (s.plan.clone(), s.edition) };
        let Some(plan) = plan else { return vec![] };
        let mut m = self.inner.mix.lock().unwrap_or_else(|e| e.into_inner());
        if m.as_ref().map(|x| x.0) != Some(edition) { *m = Some((edition, Mixer::new(self.inner.media.clone(), &plan))); }
        let (first, n) = ((from.max(0.0) * RATE).round() as u64, (seconds.clamp(0.0, 10.0) * RATE).round() as usize);
        let n = n.min(((plan.length * RATE) as u64).saturating_sub(first) as usize);
        m.as_mut().unwrap().1.read(first, n).iter().flat_map(|v| ((v * 32767.0).round() as i16).to_le_bytes()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use crate::soft::{fake::{time_code, wave, Fake}, media::{Audio, Video}};
    use duocut_core::{Kind, Proposal};

    /// 조건이 될 때까지 기다린다(2초까지).
    fn until(st: &SoftStage, f: impl Fn(&StageState) -> bool) -> StageState {
        let t = Instant::now();
        loop {
            let s = st.state();
            if f(&s) { return s; }
            assert!(t.elapsed() < Duration::from_secs(2), "기다리다 지쳤습니다: {s:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    /// 가장 새 장면의 왼쪽 위 색.
    fn look(st: &SoftStage, after: u64) -> (u64, [u8; 3], (u32, u32)) {
        let t = Instant::now();
        loop {
            if let Some((n, jpeg)) = st.frame(after) {
                if !jpeg.is_empty() {
                    let i = image::load_from_memory(&jpeg).unwrap().to_rgb8();
                    return (n, i.get_pixel(8, 8).0, i.dimensions());
                }
            }
            assert!(t.elapsed() < Duration::from_secs(2), "장면이 오지 않습니다");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn near(a: u8, b: u8) -> bool { (a as i32 - b as i32).abs() <= 6 }

    fn setup() -> (Arc<Fake>, Project, SoftStage) {
        let fake = Arc::new(Fake::new().file("s.mp4", 20.0, (1920, 1080), 1));
        let mut p = Project::new(&fake.path("s.mp4"), None, 20.0, 0.0);
        p.proposals = vec![Proposal::manual(Kind::Cut, 0.0, 5.0)];
        let st = SoftStage::new(fake.clone());
        (fake, p, st)
    }

    #[test]
    fn 열고_옮기고_다시_연다() {
        let (fake, mut p, st) = setup();
        assert!(st.soft());
        assert!(!st.state().ready && st.frame(0).is_none());
        st.load(Some(&p), 7.0);
        let s = until(&st, |s| s.ready);
        assert_eq!((s.time, s.out, s.length, s.playing), (7.0, 2.0, 15.0, false));
        let (n1, px, size) = look(&st, 0);
        assert_eq!(size, (1280, 720), "미리보기는 줄여서 그린다");
        assert!(near(px[0], time_code(7.0)) && near(px[1], fake.seed("s.mp4")), "{px:?}");
        assert!(st.frame(n1).is_none(), "새 장면이 없으면 주지 않는다");
        // 타임라인 시간으로 옮긴다. 자른 곳(0~5초)을 가리키면 그 뒤 첫 장면이다.
        st.seek(12.0);
        let (n2, px, _) = look(&st, n1);
        assert!(near(px[0], time_code(12.0)), "{px:?}");
        assert_eq!(st.state().out, 7.0);
        st.seek(3.0);
        assert_eq!((st.state().out, st.state().time), (0.0, 5.0));
        // 결과 시간으로 옮긴다. 음수는 끝에서부터.
        st.seek_out(-2.0);
        assert_eq!((st.state().out, st.state().time), (13.0, 18.0));
        let (n3, _, _) = look(&st, n2);
        // 편집이 바뀌면 같은 타임라인 자리를 다시 그린다.
        p.proposals.clear();
        st.load(Some(&p), 18.0);
        let s = until(&st, |s| s.length == 20.0);
        assert_eq!((s.out, s.time), (18.0, 18.0));
        let (n4, px, _) = look(&st, n3);
        assert!(near(px[0], time_code(18.0)));
        // 놓인 것의 자리도 알려 준다.
        p.proposals = vec![Proposal { text: Some("자막".into()), ..Proposal::manual(Kind::Caption, 0.0, 20.0) }];
        st.load(Some(&p), 1.0);
        look(&st, n4);
        if crate::soft::text::Fonts::system().ready() { assert_eq!(until(&st, |s| s.boxes.as_ref().is_some_and(|b| !b.is_empty())).boxes.unwrap()[0].kind, "caption"); }
        // 비우면 장면도 없어진다.
        st.load(None, 0.0);
        let s = until(&st, |s| !s.ready);
        assert_eq!((s.length, s.error.as_str()), (0.0, ""));
        assert!(st.frame(0).is_some_and(|f| f.1.is_empty()), "빈 장면을 알린다");
        // 열 수 없는 편집은 까닭을 알린다.
        p.screen_path = "/없는/파일.mp4".into();
        st.load(Some(&p), 0.0);
        assert!(until(&st, |s| !s.error.is_empty()).error.starts_with("파일을 찾을 수 없습니다"));
    }

    /// 파일 정보를 읽는 데 시간이 걸리는 곳(느린 디스크, 영상이 많은 편집). 몇 번 읽기 시작했는지 센다.
    struct Slow(Arc<Fake>, AtomicUsize);
    impl Media for Slow {
        fn probe(&self, path: &str) -> crate::Res<crate::Probe> { self.1.fetch_add(1, SeqCst); std::thread::sleep(Duration::from_millis(100)); self.0.probe(path) }
        fn video(&self, path: &str) -> crate::Res<Box<dyn Video>> { self.0.video(path) }
        fn audio(&self, path: &str, index: usize) -> crate::Res<Box<dyn Audio>> { self.0.audio(path, index) }
    }
    /// 맡긴 일이 끝날 때까지 기다린다. was는 맡기기 전의 번호.
    fn opened(st: &SoftStage, was: u64) -> StageState { until(st, |_| st.inner.lock().edition > was) }

    /// 앱은 영상을 넣자마자 그 자리로 옮긴다. 미리보기가 아직 여는 중이어도 거기로 가야 한다.
    #[test]
    fn 여는_사이에_옮겨도_그_자리로_간다() {
        let (fake, mut p, _) = setup();
        let slow = Arc::new(Slow(fake, AtomicUsize::new(0)));
        let st = SoftStage::new(slow.clone());
        // late면 파일을 읽기 시작한 뒤에 옮긴다.
        let go = |p: &Project, late: bool, to: &dyn Fn()| {
            let (was, n) = (st.inner.lock().edition, slow.1.load(SeqCst));
            st.load(Some(p), 7.0);
            if late { until(&st, |_| slow.1.load(SeqCst) > n); }
            to();
            let s = opened(&st, was);
            (s.time, s.out)
        };
        for late in [true, false, true] {
            assert_eq!(go(&p, late, &|| {}), (7.0, 2.0), "옮기지 않았으면 열 때 말한 자리");
            assert_eq!(go(&p, late, &|| st.seek(12.0)), (12.0, 7.0), "{late}");
            assert_eq!(go(&p, late, &|| st.seek_out(-2.0)), (18.0, 13.0), "{late}");
        }
        // 막 붙인 영상의 자리는 앞의 편집에는 없던 시간이다.
        p.proposals.clear();
        let mut c = p.track().remove(0);
        (c.id, c.end) = ("둘째".into(), 5.0);
        (p.clips, p.duration) = (Some(vec![p.track().remove(0), c]), 25.0);
        assert_eq!(go(&p, true, &|| st.seek(21.0)), (21.0, 21.0));
    }

    /// 아직 아무것도 넣지 않은 프로젝트는 오류가 아니다. 앞의 편집이 남긴 오류도 지워야 화면에 무엇을 하면 되는지 적힌다.
    #[test]
    fn 빈_프로젝트는_오류가_아니다() {
        let (_fake, mut p, st) = setup();
        p.screen_path = "/없는/파일.mp4".into();
        st.load(Some(&p), 0.0);
        until(&st, |s| !s.error.is_empty());
        let was = st.inner.lock().edition;
        st.load(Some(&Project::new("project-1", None, 0.0, 0.0)), 0.0);
        let s = opened(&st, was);
        assert_eq!((s.error.as_str(), s.ready, s.length), ("", false, 0.0));
        assert!(st.frame(0).is_some_and(|f| f.1.is_empty()));
    }

    #[test]
    fn 재생하면_시간이_흐르고_끝에서_멈춘다() {
        let (_fake, mut p, st) = setup();
        st.play(true);
        assert!(!st.state().playing, "연 것이 없으면 재생하지 않는다");
        st.load(Some(&p), 5.0);
        until(&st, |s| s.ready);
        let (n, _, _) = look(&st, 0);
        st.play(true);
        let a = until(&st, |s| s.playing && s.out > 0.1);
        assert!(a.out < 1.0 && (a.time - a.out - 5.0).abs() < 1e-9);
        let (n2, _, _) = look(&st, n);
        assert!(look(&st, n2).0 > n2, "재생 중에는 새 장면이 계속 온다");
        st.play(false);
        let b = st.state();
        assert!(!b.playing && b.out >= a.out);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(st.state().out, b.out, "멈추면 시간이 흐르지 않는다");
        // 끝 바로 앞에서 재생하면 끝에 닿아 멈춘다.
        st.seek_out(-0.1);
        st.play(true);
        let e = until(&st, |s| !s.playing);
        assert_eq!((e.out, e.time), (15.0, 20.0));
        // 끝에서 다시 누르면 처음부터.
        st.play(true);
        assert!(until(&st, |s| s.playing).out < 1.0);
        // 재생 중에 편집이 바뀌어도 계속 재생한다.
        p.proposals.clear();
        st.load(Some(&p), 2.0);
        let s = until(&st, |s| s.length == 20.0);
        assert!(s.playing && s.out >= 2.0 && s.out < 3.0);
        assert!(st.render_ms().is_some());
    }

    #[test]
    fn 미리보기_소리() {
        let (_fake, p, st) = setup();
        assert!(st.audio(0.0, 1.0).is_empty(), "연 것이 없으면 소리도 없다");
        st.load(Some(&p), 5.0);
        until(&st, |s| s.ready);
        let pcm = st.audio(1.0, 0.5);
        assert_eq!(pcm.len(), 24000 * 2 * 2, "0.5초, 두 채널, 16비트");
        let at = |i: usize| i16::from_le_bytes([pcm[i * 4], pcm[i * 4 + 1]]) as f32 / 32767.0;
        assert!((at(0) - wave(6.0)).abs() < 1e-4, "결과 1초 = 파일 6초: {}", at(0));
        assert!((at(12000) - wave(6.25)).abs() < 1e-4);
        // 끝을 넘겨 달라고 하면 남은 만큼만.
        assert_eq!(st.audio(14.75, 1.0).len(), 12000 * 4);
        assert!(st.audio(20.0, 1.0).is_empty());
    }
}
