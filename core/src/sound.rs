//! 효과음과 간단한 배경음을 계산해 만든다. 인터넷도 돈도 들지 않는다.
use std::f64::consts::PI;

/// 영상의 소리와 같은 값이라 내보낼 때 다시 바꾸지 않아도 된다.
pub const RATE: f64 = 48000.0;
pub const EFFECTS: [(&str, &str); 9] = [("whoosh", "휙 (전환)"), ("pop", "뽁 (등장)"), ("click", "딸깍"), ("ding", "딩 (알림)"), ("success", "성공"), ("error", "오류"), ("boom", "쿵 (강조)"), ("riser", "고조"), ("typing", "타자 소리")];
pub const MOODS: [(&str, &str); 4] = [("calm", "잔잔한"), ("bright", "밝은"), ("lofi", "로파이"), ("tense", "긴장감")];

struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f64 { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (self.0 >> 33) as f64 / (1u64 << 30) as f64 - 1.0 }
}
fn make(seconds: f64, mut f: impl FnMut(f64) -> f64) -> Vec<f32> { (0..(seconds * RATE) as usize).map(|i| f(i as f64 / RATE) as f32).collect() }
/// 주파수가 변하는 소리의 위상을 쌓는다.
fn sweep(seconds: f64, hz: impl Fn(f64) -> f64, amp: impl Fn(f64) -> f64) -> Vec<f32> {
    let mut ph = 0.0;
    make(seconds, |t| { ph += 2.0 * PI * hz(t) / RATE; ph.sin() * amp(t) })
}
fn bell(hz: f64, seconds: f64) -> Vec<f32> {
    make(seconds, |t| [(1.0, 1.0, 5.0), (2.01, 0.5, 7.0), (3.02, 0.25, 10.0), (4.2, 0.12, 14.0)].iter().map(|k| (2.0 * PI * hz * k.0 * t).sin() * k.1 * (-t * k.2).exp()).sum::<f64>() * (t * 400.0).min(1.0) * 0.5)
}
fn mix(parts: &[(f64, Vec<f32>)]) -> Vec<f32> {
    let mut out = vec![0f32; parts.iter().map(|p| (p.0 * RATE) as usize + p.1.len()).max().unwrap_or(0)];
    for (at, x) in parts { let o = (at * RATE) as usize; for (i, v) in x.iter().enumerate() { out[o + i] += v; } }
    out
}
fn tick(n: &mut Noise, hz: f64, gain: f32) -> Vec<f32> { make(0.05, |t| (n.next() * 0.6 + (2.0 * PI * hz * t).sin() * 0.5) * (-t * 160.0).exp()).into_iter().map(|x| x * gain).collect() }
/// 가운데 주파수가 움직이는 잡음(휙 소리).
fn air(n: &mut Noise, seconds: f64, hz: impl Fn(f64) -> f64, amp: impl Fn(f64) -> f64) -> Vec<f32> {
    let (mut low, mut band) = (0.0, 0.0);
    make(seconds, |t| {
        let f = 2.0 * (PI * hz(t).min(9000.0) / RATE).sin();
        low += f * band;
        let high = n.next() - low - 0.6 * band;
        band += f * high;
        band * amp(t)
    })
}

pub fn effect(id: &str) -> Option<Vec<f32>> {
    let n = &mut Noise(7);
    let x = match id {
        "whoosh" => air(n, 0.55, |t| 400.0 + 3800.0 * (PI * t / 0.55).sin(), |t| (PI * t / 0.55).sin().powi(2)),
        "pop" => sweep(0.14, |t| 180.0 + 700.0 * (-t * 35.0).exp(), |t| (t * 600.0).min(1.0) * (-t * 28.0).exp()),
        "click" => mix(&[(0.0, tick(n, 2400.0, 1.0)), (0.07, tick(n, 1700.0, 0.6))]),
        "ding" => bell(1318.5, 1.4),
        "success" => mix(&[(0.0, bell(783.99, 0.9)), (0.12, bell(1046.5, 0.9)), (0.24, bell(1567.98, 1.3))]),
        "error" => {
            let b = make(0.16, |t| ((2.0 * PI * 165.0 * t).sin() * 3.0).tanh() * 0.6 * (t * 200.0).min(1.0) * ((0.16 - t) * 60.0).min(1.0));
            mix(&[(0.0, b.clone()), (0.2, b)])
        }
        "boom" => mix(&[(0.0, sweep(1.6, |t| 42.0 + 90.0 * (-t * 14.0).exp(), |t| (t * 300.0).min(1.0) * (-t * 3.0).exp())), (0.0, air(n, 0.4, |_| 300.0, |t| (-t * 12.0).exp() * 0.5))]),
        "riser" => mix(&[(0.0, air(n, 2.0, |t| 300.0 + 5000.0 * (t / 2.0).powi(2), |t| (t / 2.0).powi(2) * 0.8)), (0.0, sweep(2.0, |t| 110.0 * 4f64.powf(t / 2.0), |t| (t / 2.0).powi(2) * 0.35 * ((2.0 - t) * 60.0).min(1.0)))]),
        "typing" => {
            let parts: Vec<_> = (0..14).map(|i| { let at = i as f64 * 0.105 + n.next() * 0.025 + 0.03; let hz = 1500.0 + n.next() * 500.0; let g = (0.7 + n.next() * 0.25) as f32; (at, tick(n, hz, g)) }).collect();
            mix(&parts)
        }
        _ => return None,
    };
    Some(level(x, 0.8))
}

/// 양쪽에서 똑같이 나는 소리로.
pub fn both(x: Vec<f32>) -> Vec<[f32; 2]> { x.into_iter().map(|v| [v, v]).collect() }

/// 코드 네 개를 되풀이하는 짧은 배경음. 끝에서 줄어든다. [왼쪽, 오른쪽]
pub fn music(mood: &str, seconds: f64) -> Vec<[f32; 2]> {
    let (bpm, chords, drums, pluck, tone) = match mood {
        "bright" => (112.0, [[60, 64, 67, 71], [67, 71, 74, 79], [69, 72, 76, 79], [65, 69, 72, 76]], true, 0.30, 0.30),
        "lofi" => (78.0, [[62, 65, 69, 72], [67, 71, 74, 77], [60, 64, 67, 71], [57, 60, 64, 67]], true, 0.16, 0.12),
        "tense" => (96.0, [[57, 60, 64, 69], [56, 60, 64, 68], [53, 57, 60, 65], [52, 56, 59, 64]], false, 0.20, 0.18),
        _ => (72.0, [[60, 64, 67, 74], [57, 60, 64, 71], [65, 69, 72, 76], [55, 59, 62, 69]], false, 0.18, 0.16),
    };
    let n = (seconds.clamp(3.0, 600.0) * RATE) as usize;
    let mut out = vec![[0f32; 2]; n];
    let (beat, bar) = (60.0 / bpm, 240.0 / bpm);
    let hz = |note: i32| 440.0 * 2f64.powf((note - 69) as f64 / 12.0);
    /// 악기마다 놓이는 자리(왼쪽 크기, 오른쪽 크기). 낮은 소리와 북은 가운데에, 나머지는 좌우로 조금 벌려 놓는다.
    const MID: [f32; 2] = [1.0, 1.0];
    const LEFT: [f32; 2] = [1.0, 0.45];
    const RIGHT: [f32; 2] = [0.45, 1.0];
    fn add(out: &mut [[f32; 2]], at: f64, length: f64, side: [f32; 2], mut f: impl FnMut(f64) -> f64) {
        for (i, x) in out.iter_mut().skip((at * RATE) as usize).take((length * RATE) as usize).enumerate() { let v = f(i as f64 / RATE) as f32; x[0] += v * side[0]; x[1] += v * side[1]; }
    }
    let mut noise = Noise(11);
    let mut k = 0usize;
    while (k as f64) * bar < n as f64 / RATE {
        let (t0, chord) = (k as f64 * bar, chords[k % 4]);
        for note in chord {   // 길게 까는 소리
            let f = hz(note - 12);
            let e = |t: f64| (t / 0.5).min(1.0) * ((bar * 1.15 - t).max(0.0) / 0.6).min(1.0) * 0.10;
            add(&mut out, t0, bar * 1.15, LEFT, |t| (2.0 * PI * f * t).sin() * 1.3 * e(t));
            add(&mut out, t0, bar * 1.15, RIGHT, |t| (2.0 * PI * f * 1.004 * t).sin() * e(t));   // 살짝 어긋난 음이 반대쪽에서 나 소리가 넓어진다
            add(&mut out, t0, bar * 1.15, MID, |t| (4.0 * PI * f * t).sin() * tone * e(t));
        }
        let bass = hz(chord[0] - 24);
        for b in [0.0, 2.0] { add(&mut out, t0 + b * beat, beat * 1.8, MID, |t| (2.0 * PI * bass * t).sin() * (t * 80.0).min(1.0) * (-t * 1.6).exp() * 0.32); }
        for (i, j) in [0, 2, 1, 3, 2, 1, 3, 2].into_iter().enumerate() {   // 또르르 튀는 소리
            let f = hz(chord[j] + 12);
            add(&mut out, t0 + i as f64 * beat / 2.0, 1.0, if i % 2 == 0 { LEFT } else { RIGHT }, |t| ((2.0 * PI * f * t).sin() + 0.3 * (4.0 * PI * f * t).sin()) * (t * 300.0).min(1.0) * (-t * 6.0).exp() * pluck);
        }
        if drums && k > 0 {
            for b in [0.0, 2.0] { add(&mut out, t0 + b * beat, 0.3, MID, |t| (2.0 * PI * (48.0 * t + 5.0 * (1.0 - (-t * 30.0).exp()))).sin() * (-t * 13.0).exp() * 0.5); }
            for b in [1.0, 3.0] { add(&mut out, t0 + b * beat, 0.2, MID, |t| noise.next() * (-t * 24.0).exp() * 0.14); }
            for i in 0..8 { add(&mut out, t0 + i as f64 * beat / 2.0, 0.06, [0.75, 1.0], |t| noise.next() * (-t * 90.0).exp() * 0.07); }
        }
        k += 1;
    }
    let (tail, head) = (n.min((1.5 * RATE) as usize), n.min((0.05 * RATE) as usize));
    for i in 0..tail { out[n - 1 - i] = out[n - 1 - i].map(|v| v * i as f32 / tail as f32); }
    for i in 0..head { out[i] = out[i].map(|v| v * i as f32 / head as f32); }
    let m = out.iter().flatten().fold(0f32, |a, b| a.max(b.abs()));
    if m > 0.0 { for v in out.iter_mut().flatten() { *v *= 0.7 / m; } }
    out
}
fn level(x: Vec<f32>, peak: f32) -> Vec<f32> {
    let m = x.iter().fold(0f32, |a, b| a.max(b.abs()));
    if m > 0.0 { x.into_iter().map(|v| v * peak / m).collect() } else { x }
}

/// 16비트 두 줄(왼쪽, 오른쪽) wav 파일의 내용. 한 줄로 적으면, 이 소리만 쓴 편집을 내보낼 때 영상의 소리도 한 줄(모노)이 된다.
pub fn wav(x: &[[f32; 2]]) -> Vec<u8> {
    let (rate, len) = (RATE as u32, x.len() as u32 * 4);
    let mut o = Vec::with_capacity(44 + len as usize);
    o.extend(b"RIFF"); o.extend((36 + len).to_le_bytes()); o.extend(b"WAVEfmt "); o.extend(16u32.to_le_bytes());
    o.extend(1u16.to_le_bytes()); o.extend(2u16.to_le_bytes()); o.extend(rate.to_le_bytes()); o.extend((rate * 4).to_le_bytes());
    o.extend(4u16.to_le_bytes()); o.extend(16u16.to_le_bytes()); o.extend(b"data"); o.extend(len.to_le_bytes());
    for v in x.iter().flatten() { o.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 모든_소리가_나온다() {
        for (id, _) in EFFECTS { let x = effect(id).unwrap(); assert!(x.len() > 4000 && x.iter().all(|v| v.is_finite() && v.abs() <= 0.81), "{id}"); }
        assert!(effect("없음").is_none());
        for (m, _) in MOODS {
            let x = music(m, 8.0); let n = 384000.0;
            assert_eq!(x.len(), n as usize);
            for side in 0..2 { assert!(x.iter().all(|v| v[side].abs() <= 0.701) && x.iter().map(|v| v[side].abs()).sum::<f32>() / n > 0.02, "{m} {side}"); }
            assert!(x.iter().map(|v| (v[0] - v[1]).abs()).sum::<f32>() / n > 0.003, "{m}: 좌우가 똑같다");
        }
        let w = wav(&[[0.5, -0.5]; 10]);
        assert_eq!((w.len(), w[22], u32::from_le_bytes(w[24..28].try_into().unwrap()), w[32]), (84, 2, 48000, 4));
        assert_eq!((i16::from_le_bytes([w[44], w[45]]), i16::from_le_bytes([w[46], w[47]])), (16383, -16383));
    }
}
