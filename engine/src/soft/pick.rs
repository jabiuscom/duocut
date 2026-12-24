//! 차례로만 풀 수 있는 영상에서 "이 시간에 보이는 프레임"을 고른다.
//! 운영체제의 영상 풀기(윈도우: Media Foundation)는 "이 근처로 옮기기"와 "다음 프레임"만 해 준다.
//! 프레임에 적힌 길이는 믿지 않는다. 화면에 보이는 것은 "시작이 그 시간보다 늦지 않은 마지막 프레임"이고,
//! 그것은 다음 프레임을 풀어 봐야 안다. 그래서 늘 한 장을 미리 풀어 둔다.

/// 프레임을 차례로 내주는 곳.
pub trait Reel {
    type Frame;
    type Error;
    /// 이 시간(보통은 그 앞의 키프레임)부터 다시 내주게 한다. 옮기지 못하면 false.
    fn jump(&mut self, time: f64) -> bool;
    /// 다음 프레임과 그 시작 시간. 끝이면 None.
    fn next(&mut self) -> Result<Option<(f64, Self::Frame)>, Self::Error>;
}

/// 고른 프레임. serial은 프레임이 바뀔 때마다 달라진다(같은 프레임을 두 번 그림으로 바꾸지 않게).
pub struct Shown<'a, F> { pub frame: &'a F, pub start: f64, pub serial: u64 }

const EPS: f64 = 1e-4;
/// 한 번에 이보다 많이 풀지는 않는다(시간이 엉망으로 적힌 파일에서 끝없이 돌지 않게).
const MOST: usize = 500_000;

pub struct Picker<F> {
    /// 지금 보이는 프레임과, 미리 풀어 둔 다음 프레임: (시작 시간, 프레임)
    now: Option<(f64, F)>, ahead: Option<(f64, F)>,
    /// 지금 프레임이 맡는 첫 시간. 보통은 그 프레임의 시작이고, 첫 프레임이 찾는 시간보다 늦게 시작하면 그 앞도 맡는다.
    since: f64,
    /// 파일 끝까지 읽었다
    done: bool, serial: u64,
}
impl<F> Default for Picker<F> { fn default() -> Self { Picker { now: None, ahead: None, since: 0.0, done: false, serial: 0 } } }

impl<F> Picker<F> {
    fn shown(&self) -> Option<Shown<'_, F>> { self.now.as_ref().map(|(start, frame)| Shown { frame, start: *start, serial: self.serial }) }
    /// 더 풀지 않아도 time에 보이는 것이 지금 프레임인지.
    fn covers(&self, time: f64) -> bool {
        self.now.is_some() && time >= self.since - EPS && match &self.ahead { Some(a) => a.0 > time + EPS, None => self.done }
    }
    fn put(&mut self, f: (f64, F)) { self.since = f.0; self.now = Some(f); self.serial += 1; }
    fn jump<R: Reel<Frame = F>>(&mut self, r: &mut R, time: f64) -> bool {
        (self.now, self.ahead, self.done) = (None, None, false);
        r.jump(time.max(0.0))
    }
    /// 다음 프레임이 time보다 늦게 시작할 때까지 풀어 나간다.
    fn run<R: Reel<Frame = F>>(&mut self, r: &mut R, time: f64) -> Result<(), R::Error> {
        for _ in 0..MOST {
            if self.ahead.as_ref().is_some_and(|a| a.0 > time + EPS) { break; }
            if let Some(a) = self.ahead.take() { self.put(a); }
            if self.done { break; }
            match r.next()? { Some(f) => self.ahead = Some(f), None => self.done = true }
        }
        Ok(())
    }
    /// 옮긴 뒤에 프레임이 제자리에 없을 때를 정리한다.
    fn settle<R: Reel<Frame = F>>(&mut self, r: &mut R, time: f64) -> Result<(), R::Error> {
        if self.now.is_none() && self.ahead.is_none() {
            // 끝을 넘겨 찾았다(또는 그 자리로 옮기지 못했다): 조금씩 더 앞에서부터 마지막 프레임까지 푼다.
            for back in [2.0, 10.0, 60.0] {
                let from = (time - back).max(0.0);
                if self.jump(r, from) { self.run(r, f64::INFINITY)?; }
                if self.now.is_some() || from <= 0.0 { break; }
            }
        }
        // 첫 프레임이 찾는 시간보다 늦게 시작한다(파일의 맨 앞이거나, 옮긴 자리가 조금 뒤다): 그 프레임이 그 앞도 맡는다.
        if self.now.is_none() { if let Some(a) = self.ahead.take() { self.put(a); self.since = self.since.min(time); } }
        Ok(())
    }
    /// time에 보이는 프레임: 시작이 time보다 늦지 않은 마지막 프레임. 영상에 프레임이 없으면 None.
    pub fn at<R: Reel<Frame = F>>(&mut self, r: &mut R, time: f64) -> Result<Option<Shown<'_, F>>, R::Error> {
        if !self.covers(time) {
            // 뒤로 가거나 멀리 건너뛰면 그 자리로 옮기고, 바로 앞이면 이어서 푼다.
            let reach = self.ahead.as_ref().or(self.now.as_ref()).map(|f| f.0);
            let on = self.now.is_some() && time >= self.since - EPS && reach.is_some_and(|e| time < e + 1.0);
            if on || self.jump(r, time) { self.run(r, time)?; }
            self.settle(r, time)?;
        }
        Ok(self.shown())
    }
    /// time 바로 앞의 키프레임. 정확한 프레임보다 빨리 찾는 것이 먼저일 때 쓴다.
    pub fn near<R: Reel<Frame = F>>(&mut self, r: &mut R, time: f64) -> Result<Option<Shown<'_, F>>, R::Error> {
        if self.jump(r, time) {
            // 0초보다 앞의 것은 잘라 내고 파일에만 남은 장면이다. 마지막 것이 0초까지 이어질 때만 쓴다.
            let mut hidden = None;
            for _ in 0..MOST {
                match r.next()? {
                    Some(f) if f.0 < -EPS => hidden = Some(f),
                    Some(f) => { self.put(if f.0 > time + EPS { hidden.unwrap_or(f) } else { f }); break; }
                    None => { self.done = true; if let Some(f) = hidden { self.put(f); } break; }
                }
            }
        }
        self.settle(r, time)?;
        Ok(self.shown())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 가짜 영상: 프레임마다 시작 시간이 있고, 몇 장마다 키프레임이다. 프레임의 내용은 그 차례 번호다.
    struct Tape { starts: Vec<f64>, key: usize, pos: usize, jumps: usize, reads: usize, stuck: bool, broken: Option<usize> }
    impl Tape {
        fn new(starts: Vec<f64>, key: usize) -> Tape { Tape { starts, key, pos: 0, jumps: 0, reads: 0, stuck: false, broken: None } }
        /// 일정한 간격으로 찍힌 영상.
        fn even(seconds: f64, fps: f64, key: usize) -> Tape { Tape::new((0..(seconds * fps).round() as usize).map(|i| i as f64 / fps).collect(), key) }
    }
    impl Reel for Tape {
        type Frame = usize;
        type Error = String;
        /// 그 시간 앞의 키프레임으로 간다. 마지막 프레임보다 한참 뒤면 끝으로 간다(윈도우가 그렇게 한다).
        fn jump(&mut self, time: f64) -> bool {
            if self.stuck { return false; }
            self.jumps += 1;
            let last = self.starts.last().copied().unwrap_or(0.0);
            self.pos = if time > last + 0.5 { self.starts.len() } else { self.starts.iter().rposition(|s| *s <= time + 1e-9).unwrap_or(0) / self.key * self.key };
            true
        }
        fn next(&mut self) -> Result<Option<(f64, usize)>, String> {
            if self.broken == Some(self.pos) { return Err("깨진 프레임".into()); }
            let Some(s) = self.starts.get(self.pos) else { return Ok(None) };
            self.pos += 1;
            self.reads += 1;
            Ok(Some((*s, self.pos - 1)))
        }
    }
    fn at(p: &mut Picker<usize>, t: &mut Tape, time: f64) -> Option<(usize, f64, u64)> { p.at(t, time).unwrap().map(|s| (*s.frame, s.start, s.serial)) }
    fn frame(p: &mut Picker<usize>, t: &mut Tape, time: f64) -> usize { at(p, t, time).unwrap().0 }

    #[test]
    fn 차례로_볼_때는_옮기지_않고_이어서_푼다() {
        let (mut t, mut p) = (Tape::even(3.0, 30.0, 30), Picker::default());
        // 프레임의 경계: 시작 시간에 딱 맞으면 그 프레임, 조금 앞이면 앞 프레임.
        assert_eq!(frame(&mut p, &mut t, 0.0), 0);
        assert_eq!(frame(&mut p, &mut t, 0.03), 0);
        assert_eq!(frame(&mut p, &mut t, 1.0 / 30.0), 1);
        assert_eq!(frame(&mut p, &mut t, 0.05), 1);
        for i in 2..80 { assert_eq!(frame(&mut p, &mut t, i as f64 / 30.0), i); }
        assert_eq!(t.jumps, 1, "처음 한 번만 옮긴다");
        assert_eq!(t.reads, 81, "본 프레임과 미리 푼 한 장만 푼다");
        // 같은 프레임을 다시 물으면 아무것도 풀지 않고, 번호도 그대로다.
        let a = at(&mut p, &mut t, 79.0 / 30.0).unwrap();
        let b = at(&mut p, &mut t, 79.4 / 30.0).unwrap();
        assert_eq!((a, t.reads), (b, 81));
        assert_ne!(a.2, at(&mut p, &mut t, 80.0 / 30.0).unwrap().2, "프레임이 바뀌면 번호가 달라진다");
    }

    #[test]
    fn 뒤로_가거나_멀리_건너뛰면_키프레임부터_푼다() {
        let (mut t, mut p) = (Tape::even(10.0, 30.0, 30), Picker::default());
        assert_eq!(frame(&mut p, &mut t, 0.5), 15);
        // 멀리 앞으로: 5초의 키프레임(150번)부터 157번까지만 푼다.
        let before = t.reads;
        assert_eq!(frame(&mut p, &mut t, 5.25), 157);
        assert_eq!((t.jumps, t.reads - before), (2, 9));
        // 1초 안쪽이면 옮기지 않고 이어서 푼다.
        assert_eq!(frame(&mut p, &mut t, 6.0), 180);
        assert_eq!(t.jumps, 2);
        // 뒤로.
        assert_eq!(frame(&mut p, &mut t, 2.0), 60);
        assert_eq!(t.jumps, 3);
        assert_eq!(at(&mut p, &mut t, 2.02).unwrap().1, 2.0, "프레임의 시작 시간을 알려 준다");
    }

    #[test]
    fn 한참_멈춰_있는_화면은_다음_프레임이_올_때까지_같은_프레임이다() {
        // 화면 녹화처럼 프레임 간격이 들쭉날쭉한 영상: 0.1초의 프레임이 5초까지 이어진다.
        let (mut t, mut p) = (Tape::new(vec![0.0, 0.1, 5.0, 5.1, 9.0], 1), Picker::default());
        assert_eq!(frame(&mut p, &mut t, 0.1), 1);
        let (jumps, reads) = (t.jumps, t.reads);
        for time in [0.5, 2.0, 3.3, 4.99] { assert_eq!(frame(&mut p, &mut t, time), 1); }
        assert_eq!((t.jumps, t.reads), (jumps, reads), "다음 프레임을 이미 알고 있으니 다시 옮기거나 풀지 않는다");
        assert_eq!(frame(&mut p, &mut t, 5.0), 2);
        assert_eq!(frame(&mut p, &mut t, 8.9), 3);
        assert_eq!(frame(&mut p, &mut t, 9.0), 4);
        // 멈춘 구간의 한가운데로 바로 가도 그 구간의 프레임이 나온다.
        let mut p = Picker::default();
        assert_eq!(frame(&mut p, &mut t, 3.0), 1);
        assert_eq!(frame(&mut p, &mut t, 3.5), 1);
    }

    #[test]
    fn 끝을_넘긴_시간은_마지막_프레임이다() {
        let (mut t, mut p) = (Tape::even(3.0, 30.0, 30), Picker::default());
        assert_eq!(frame(&mut p, &mut t, 2.9), 87);
        assert_eq!(frame(&mut p, &mut t, 3.2), 89, "조금 넘긴 것은 이어서 읽다가 끝을 만난다");
        assert_eq!(t.jumps, 1);
        let reads = t.reads;
        assert_eq!(frame(&mut p, &mut t, 3.4), 89);
        assert_eq!(t.reads, reads, "끝까지 읽었으면 더 풀지 않는다");
        // 한참 넘긴 시간으로 바로 가면 윈도우는 아무것도 주지 않는다. 앞에서부터 다시 풀어 마지막 프레임을 찾는다.
        let mut p = Picker::default();
        assert_eq!(frame(&mut p, &mut t, 9.0), 89);
        assert_eq!(frame(&mut p, &mut t, 100.0), 89);
        // 끝에서 다시 앞으로 돌아올 수 있다.
        assert_eq!(frame(&mut p, &mut t, 1.0), 30);
        // 프레임이 하나도 없는 영상.
        let (mut t, mut p) = (Tape::new(vec![], 1), Picker::default());
        assert!(at(&mut p, &mut t, 0.0).is_none() && at(&mut p, &mut t, 5.0).is_none());
    }

    #[test]
    fn 잘라_내고_파일에만_남은_앞_장면은_보여_주지_않는다() {
        // 앞의 셋은 잘라 낸 것이라 0초보다 앞에 있다.
        let (mut t, mut p) = (Tape::new(vec![-0.1, -0.0667, -0.0333, 0.0, 0.0333, 0.0667], 6), Picker::default());
        assert_eq!(frame(&mut p, &mut t, 0.0), 3);
        assert_eq!(p.near(&mut t, 0.0).unwrap().map(|s| *s.frame), Some(3));
        // 멈춰 있는 화면: 앞에서 시작한 장면이 0초를 지나 3초까지 이어진다.
        let (mut t, mut p) = (Tape::new(vec![-0.5, -0.1, 3.0, 3.1], 4), Picker::default());
        assert_eq!(frame(&mut p, &mut t, 0.0), 1);
        assert_eq!(p.near(&mut t, 0.0).unwrap().map(|s| *s.frame), Some(1));
        let (mut t, mut p) = (Tape::new(vec![-0.5, -0.1], 2), Picker::default());
        assert_eq!(p.near(&mut t, 0.0).unwrap().map(|s| *s.frame), Some(1));
    }

    #[test]
    fn 첫_프레임이_늦게_시작하면_그_앞도_첫_프레임이다() {
        let (mut t, mut p) = (Tape::new(vec![0.5, 0.6, 0.7], 1), Picker::default());
        assert_eq!(at(&mut p, &mut t, 0.2).map(|x| (x.0, x.1)), Some((0, 0.5)));
        assert_eq!(frame(&mut p, &mut t, 0.3), 0);
        assert_eq!(frame(&mut p, &mut t, 0.45), 0);
        assert_eq!(t.jumps, 1, "앞으로 가는 동안에는 다시 옮기지 않는다");
        assert_eq!(frame(&mut p, &mut t, 0.6), 1);
        assert_eq!(frame(&mut p, &mut t, 0.0), 0);
    }

    #[test]
    fn 대충_찾을_때는_앞의_키프레임을_준다() {
        let (mut t, mut p) = (Tape::even(10.0, 30.0, 30), Picker::default());
        assert_eq!(p.near(&mut t, 1.7).unwrap().map(|s| (*s.frame, s.start)), Some((30, 1.0)));
        assert_eq!(t.reads, 1, "한 장만 푼다");
        // 이어서 정확한 프레임을 물으면 거기서부터 푼다.
        assert_eq!(frame(&mut p, &mut t, 1.7), 51);
        assert_eq!(t.jumps, 1);
        assert_eq!(p.near(&mut t, 4.2).unwrap().map(|s| *s.frame), Some(120));
        // 끝을 넘겨 찾으면 마지막 프레임.
        assert_eq!(p.near(&mut t, 50.0).unwrap().map(|s| *s.frame), Some(299));
    }

    #[test]
    fn 옮기지_못하거나_읽다가_깨지면_알린다() {
        let (mut t, mut p) = (Tape::even(2.0, 30.0, 30), Picker::default());
        t.stuck = true;
        assert!(at(&mut p, &mut t, 1.0).is_none(), "옮길 수 없는 영상은 프레임이 없는 것으로 친다");
        t.stuck = false;
        t.broken = Some(40);
        assert_eq!(frame(&mut p, &mut t, 1.0), 30);
        assert_eq!(p.at(&mut t, 1.5).err().as_deref(), Some("깨진 프레임"));
        // 깨진 곳 앞은 그 뒤에도 볼 수 있다.
        assert_eq!(frame(&mut p, &mut t, 0.5), 15);
    }
}
