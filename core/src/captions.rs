use crate::model::*;

/// 말한 구간 하나에서 알아들은 낱말들. 시간은 타임라인 초.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Heard { pub end: f64, pub words: Vec<(f64, f64, String)> }

#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub start: f64, pub end: f64, pub text: String }

/// 한 줄의 너비. 한글·한자·가나는 두 칸, 나머지는 한 칸으로 센다(한글 21자, 영어 40자쯤).
const WIDE: usize = 40;
fn width(t: &str) -> usize { t.chars().map(|c| if ('\u{1100}'..'\u{1200}').contains(&c) || c >= '\u{2E80}' { 2 } else { 1 }).sum() }

/// 붙여 읽는 두 낱말인가(한 번, 할 수, 있어요, 해 주세요). 그 사이에서 줄을 끊으면 읽기 어색하다.
fn sticks(a: &str, b: &str) -> bool {
    ["한", "두", "세", "네", "몇", "첫", "새", "각", "이", "그", "저", "안", "못", "더", "잘", "꼭", "수"].contains(&a)
        || ["있", "없", "않", "싶", "줍", "주세", "주시", "봅", "보세", "보시"].iter().any(|x| b.starts_with(x))
        || (b.trim_end_matches(['.', ',', '?', '!']).chars().count() <= 2 && ["수", "것", "거", "게", "때", "적", "뿐", "줄", "채", "등", "중", "번", "개", "명", "장"].iter().any(|x| b.starts_with(x)))
}

/// 이어 말한 낱말들을 줄로 나눈다. 한 줄에 다 들어가면 그대로 두고, 길면 문장 끝, 쉼표, 띄어 쓴 곳의 차례로 끊되 줄 길이를 고르게 한다. 한 낱말만 덜렁 남지 않는다.
fn split(ws: &[(f64, f64, &str)]) -> Vec<Line> {
    let n = ws.len();
    let wide = |i: usize, j: usize| ws[i..j].iter().map(|w| width(w.2) + 1).sum::<usize>() - 1;
    let line = |i: usize, j: usize| Line { start: ws[i].0, end: ws[j - 1].1, text: ws[i..j].iter().map(|w| w.2).collect::<Vec<_>>().join(" ") };
    if wide(0, n) <= WIDE { return vec![line(0, n)]; }
    // best[j]: 앞의 j낱말을 가장 좋게 나눈 값과, 그때 마지막 줄이 시작하는 낱말. 값이 작을수록 좋다.
    let mut best = vec![(0.0, 0); n + 1];
    for j in 1..=n {
        let cut = if j == n { 0.0 } else { match ws[j - 1].2.chars().last() { Some('.' | '?' | '!') => -0.8, Some(',') => -0.5, _ if sticks(ws[j - 1].2, ws[j].2) => 1.5, _ => 0.3 } };
        best[j] = (0..j).rev().take_while(|&i| i + 1 == j || wide(i, j) <= WIDE).map(|i| { let room = 1.0 - wide(i, j) as f64 / WIDE as f64; (best[i].0 + room * room + 0.2 + cut, i) })
            .min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    }
    let (mut out, mut j) = (vec![], n);
    while j > 0 { let i = best[j].1; out.push(line(i, j)); j = i; }
    out.reverse();
    out
}

/// 낱말들을 읽기 좋은 길이의 자막으로 묶는다. 말을 쉬었거나 문장이 끝나면 반드시 끊는다(아주 짧은 문장은 다음 말에 붙인다).
pub fn lines(heard: &[Heard]) -> Vec<Line> {
    heard.iter().flat_map(|h| {
        let ws: Vec<(f64, f64, &str)> = h.words.iter().map(|(s, e, t)| (*s, *e, t.trim())).filter(|w| !w.2.is_empty()).collect();
        let (mut out, mut from) = (vec![], 0);
        for i in 0..ws.len() {
            let over = ws[i].2.ends_with(['.', '?', '!']) && ws[from..=i].iter().map(|w| w.2.chars().count() + 1).sum::<usize>() > 9;
            if over || ws.get(i + 1).is_none_or(|w| w.0 - ws[i].1 > 0.7) { out.extend(split(&ws[from..=i])); from = i + 1; }
        }
        for i in 0..out.len() {
            let next = out.get(i + 1).map_or(h.end + 0.3, |l: &Line| l.start);
            let l = &mut out[i];
            l.end = (l.end + 0.15).max(l.start + 0.8).min(next.max(l.end));
            l.text = l.text.trim_matches(['.', ',']).to_string();
        }
        out
    }).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word { pub text: String, pub emph: bool, pub sep: String }

/// 자막 글자를 낱말로 나눈다. *별표*로 감싼 말은 강조한다.
pub fn parse(raw: &str) -> Vec<Word> {
    let (mut out, mut cur, mut emph, mut cur_emph) = (Vec::<Word>::new(), String::new(), false, false);
    fn flush(out: &mut Vec<Word>, cur: &mut String, emph: bool, sep: &str) {
        if cur.is_empty() { if let Some(l) = out.last_mut() { l.sep += sep; } return; }
        out.push(Word { text: std::mem::take(cur), emph, sep: sep.into() });
    }
    for ch in raw.chars() {
        match ch {
            '*' => { flush(&mut out, &mut cur, cur_emph, ""); emph = !emph; }
            ' ' | '\n' => flush(&mut out, &mut cur, cur_emph, &ch.to_string()),
            _ => { if cur.is_empty() { cur_emph = emph; } cur.push(ch); }
        }
    }
    flush(&mut out, &mut cur, cur_emph, "");
    out
}
pub fn join(parts: &[Word]) -> String {
    parts.iter().map(|p| {
        let t = if p.emph { format!("*{}*", p.text) } else { p.text.clone() };
        t + if p.sep.is_empty() { " " } else { &p.sep }
    }).collect::<String>().trim().to_string()
}

impl Project {
    pub fn put_captions(&mut self, heard: &[Heard]) -> usize {
        let ls = lines(heard);
        self.proposals.retain(|p| !(p.kind == Kind::Caption && p.origin == "auto"));
        let (n, d) = (ls.len(), self.duration);
        self.proposals.extend(ls.into_iter().map(|l| {
            let mut c = Proposal::new(Kind::Caption, l.start, l.end.min(d.max(l.start + 0.1))).note("자동 자막");
            c.status = Status::Accepted; c.text = Some(l.text); c
        }));
        n
    }
}

/// 바깥 받아쓰기 서비스에 보낼 때, 이어 붙인 구간 사이에 두는 조용한 틈(초).
pub const PACK_GAP: f64 = 0.4;

/// 말하는 구간만 PACK_GAP 간격으로 이어 붙인다(소리를 덜 보내려고). 돌려주는 것: (보낼 표본들, 구간마다 보낸 소리에서의 시작 초)
pub fn pack(samples: &[i16], regions: &[(f64, f64)], rate: f64) -> (Vec<i16>, Vec<f64>) {
    let (mut out, mut starts): (Vec<i16>, Vec<f64>) = (vec![], vec![]);
    for (i, &(a, b)) in regions.iter().enumerate() {
        if i > 0 { out.resize(out.len() + (PACK_GAP * rate) as usize, 0); }
        starts.push(out.len() as f64 / rate);
        // 녹음이 구간보다 짧아도 길이는 지킨다. 뒤 구간들의 자리가 밀리지 않게.
        let (want, from) = (((b - a).max(0.0) * rate) as usize, ((a.max(0.0) * rate) as usize).min(samples.len()));
        let have = want.min(samples.len() - from);
        out.extend_from_slice(&samples[from..from + have]);
        out.resize(out.len() + want - have, 0);
    }
    (out, starts)
}

/// pack으로 보낸 소리에서 알아들은 낱말(보낸 소리 기준 초)을 구간별로 나누고 타임라인 시간으로 되돌린다.
pub fn unpack(words: &[(f64, f64, String)], starts: &[f64], regions: &[(f64, f64)]) -> Vec<Heard> {
    let mut out: Vec<Heard> = regions.iter().map(|r| Heard { end: r.1, words: vec![] }).collect();
    for (s, e, text) in words {
        if text.trim().is_empty() || regions.is_empty() { continue; }
        // 낱말의 가운데가 들어 있는 구간. 틈에 걸쳤으면 가까운 쪽.
        let mid = (s + e) / 2.0;
        let far = |i: usize| { let (a, b) = (starts[i], starts[i] + regions[i].1 - regions[i].0); if mid < a { a - mid } else if mid > b { mid - b } else { 0.0 } };
        let i = (0..regions.len().min(starts.len())).min_by(|&x, &y| far(x).total_cmp(&far(y))).unwrap_or(0);
        let back = |t: f64| (regions[i].0 + t - starts[i]).clamp(regions[i].0, regions[i].1);
        let (a, b) = (back(*s), back(*e));
        out[i].words.push((a, b.max(a), text.trim().to_string()));
    }
    for h in &mut out { h.words.sort_by(|x, y| x.0.total_cmp(&y.0)); }
    out
}

#[cfg(test)]
mod pack_tests {
    use super::*;

    #[test]
    fn 말하는_구간만_모았다가_되돌린다() {
        // 1초에 표본 10개. 표본 값은 그 표본의 번호다.
        let samples: Vec<i16> = (0..100).collect();
        let regions = [(1.0, 2.0), (5.0, 5.5), (9.5, 11.0)];
        let (sent, starts) = pack(&samples, &regions, 10.0);
        assert_eq!(starts, vec![0.0, 1.4, 2.3]);
        assert_eq!(&sent[..10], &(10..20).collect::<Vec<i16>>()[..]);
        assert_eq!(&sent[10..14], &[0; 4]);
        assert_eq!(&sent[14..19], &[50, 51, 52, 53, 54]);
        // 마지막 구간은 녹음(10초)보다 길다: 있는 만큼만 넣고 나머지는 조용하게 채운다.
        assert_eq!(&sent[23..28], &[95, 96, 97, 98, 99]);
        assert_eq!(sent.len(), 23 + 15);
        assert!(sent[28..].iter().all(|&v| v == 0));

        let words = vec![(0.2, 0.5, "하나".to_string()), (1.5, 1.8, " 둘 ".to_string()), (1.25, 1.45, "틈".to_string()), (2.4, 9.0, "셋".to_string()), (0.6, 0.7, " ".to_string())];
        let heard = unpack(&words, &starts, &regions);
        assert_eq!(heard.len(), 3);
        assert_eq!(heard[0].end, 2.0);
        assert_eq!(heard[0].words.len(), 1);
        assert!((heard[0].words[0].0 - 1.2).abs() < 1e-9 && (heard[0].words[0].1 - 1.5).abs() < 1e-9 && heard[0].words[0].2 == "하나");
        // 틈(1.0~1.4)에 걸친 낱말은 가까운 구간에 넣고, 구간 밖으로 나가지 않게 한다. 순서는 시간순.
        assert_eq!(heard[1].words.iter().map(|w| w.2.as_str()).collect::<Vec<_>>(), ["틈", "둘"]);
        assert!((heard[1].words[0].0 - 5.0).abs() < 1e-9 && (heard[1].words[0].1 - 5.05).abs() < 1e-9);
        assert!((heard[1].words[1].0 - 5.1).abs() < 1e-9 && (heard[1].words[1].1 - 5.4).abs() < 1e-9);
        assert!((heard[2].words[0].0 - 9.6).abs() < 1e-9 && heard[2].words[0].1 == 11.0);
        assert!(unpack(&words, &[], &[]).is_empty());
    }
}

#[cfg(test)]
mod line_tests {
    use super::*;
    /// 낱말마다 0.3초씩, 쉬지 않고 말한 것으로 본다.
    fn said(t: &str) -> Vec<String> {
        let words: Vec<_> = t.split(' ').enumerate().map(|(i, w)| (i as f64 * 0.3, i as f64 * 0.3 + 0.28, w.to_string())).collect();
        lines(&[Heard { end: words.last().unwrap().1, words }]).into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn 자막은_사람이_끊듯이_끊는다() {
        assert_eq!(said("안녕하세요. 오늘은 사진 정리함을 소개합니다."), ["안녕하세요", "오늘은 사진 정리함을 소개합니다"]);
        assert_eq!(said("이 단추를 누르면, 비슷한 사진을 한 번에 묶어 줍니다."), ["이 단추를 누르면", "비슷한 사진을 한 번에 묶어 줍니다"]);
        assert_eq!(said("마음에 안 들면, 언제든지 되돌릴 수 있어요."), ["마음에 안 들면", "언제든지 되돌릴 수 있어요"]);
        assert_eq!(said("이렇게 삼백열두 장이 정리됐습니다."), ["이렇게 삼백열두 장이 정리됐습니다"], "한 줄에 들어가면 그대로");
        assert_eq!(said("네. 맞습니다."), ["네. 맞습니다"], "아주 짧은 문장은 다음 말에 붙인다");
        assert_eq!(said("오늘은 이걸 해 보겠습니다. 먼저 창을 엽니다."), ["오늘은 이걸 해 보겠습니다", "먼저 창을 엽니다"], "문장이 끝나면 끊는다");
        assert_eq!(said("Today I will show you how to merge two videos into one file."), ["Today I will show you how to", "merge two videos into one file"]);
    }

    #[test]
    fn 쉼표가_없는_긴_말도_고르게_나눈다() {
        let long = "이렇게 하면 여러 개로 나뉜 녹화를 한 번에 이어 붙여서 하나의 파일로 내보낼 수 있습니다";
        let l = said(long);
        assert_eq!(l.join(" "), long, "빠지거나 겹치는 말이 없다");
        assert!(l.iter().all(|t| (12..=WIDE).contains(&width(t))), "{l:?}");
        assert!(l.iter().all(|t| !t.ends_with(" 한") && !t.ends_with(" 수") && !t.starts_with("수 ") && !t.starts_with("있습니다")), "{l:?}");
        // 아주 긴 한 낱말, 천 낱말을 쉬지 않고 말한 것, 빈 것
        assert_eq!(said(&"가".repeat(60)).len(), 1);
        let many = vec!["말하는"; 1000].join(" ");
        assert_eq!(said(&many).join(" "), many);
        assert!(lines(&[Heard { end: 1.0, words: vec![(0.0, 0.1, "  ".into())] }]).is_empty());
    }

    #[test]
    fn 쉬었으면_끊고_시간은_겹치지_않는다() {
        let w = |s: f64, e: f64, t: &str| (s, e, t.to_string());
        let l = lines(&[Heard { end: 6.0, words: vec![w(0.0, 0.4, "하나"), w(0.5, 0.9, "둘"), w(2.0, 2.3, "셋"), w(2.35, 2.6, "넷")] }]);
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["하나 둘", "셋 넷"]);
        assert!(l.windows(2).all(|p| p[0].end <= p[1].start) && l.iter().all(|l| l.end > l.start), "{l:?}");
    }
}
