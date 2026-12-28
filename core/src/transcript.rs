//! 대본: 글자를 지우면 영상이 잘린다. 지운 상태는 저장하지 않고 자르기 제안에서 계산한다.
use crate::captions::{join, parse, Heard, Word};
use crate::model::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use unicode_normalization::UnicodeNormalization;

pub const PAUSE_MIN: f64 = 0.7;

/// 대본을 만든 뒤에 넣어서 아직 듣지 않은 영상. 말이 없는 쉼과 다르다.
pub const UNHEARD: &str = "받아쓰지 않은 영상";

/// 낱말이거나 말이 없는 쉼(word 없음). 쉼의 글은 비어 있고, 아직 듣지 않은 영상이면 UNHEARD다. 시간은 타임라인 초.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Token { pub start: f64, pub end: f64, pub text: String, pub cut: bool, pub word: Option<usize>, pub clip: usize, #[serde(skip)] pub path: String, #[serde(skip)] pub file_start: f64 }
impl Token {
    pub fn is_pause(&self) -> bool { self.word.is_none() }
    pub fn mid(&self) -> f64 { (self.start + self.end) / 2.0 }
}
pub type Picked = BTreeSet<usize>;

pub fn runs(p: &Picked) -> Vec<RangeInclusive<usize>> {
    let mut out: Vec<RangeInclusive<usize>> = vec![];
    for &i in p {
        match out.last_mut() { Some(l) if *l.end() + 1 == i => *l = *l.start()..=i, _ => out.push(i..=i) }
    }
    out
}
pub fn bare(s: &str) -> String { s.nfc().collect::<String>().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }

/// 두 글의 낱말을 짝짓는다. 같은 글자끼리 차례를 지켜 가장 많이 짝짓고, 그 사이에 남은 낱말의 수가 서로 같으면 고친 글자로 보고 순서대로 짝짓는다.
fn pairs(a: &[String], b: &[String]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut most = vec![vec![0u32; m + 1]; n + 1];   // most[i][j]: a는 i번째부터, b는 j번째부터 볼 때 짝지을 수 있는 가장 많은 수
    for i in (0..n).rev() { for j in (0..m).rev() { most[i][j] = if a[i] == b[j] { most[i + 1][j + 1] + 1 } else { most[i + 1][j].max(most[i][j + 1]) }; } }
    let (mut out, mut i, mut j, mut from) = (vec![], 0, 0, (0, 0));
    loop {
        let end = i == n || j == m;
        if end { (i, j) = (n, m); }
        if end || a[i] == b[j] {
            if i - from.0 == j - from.1 { out.extend((from.0..i).zip(from.1..j)); }
            if end { return out; }
            out.push((i, j)); i += 1; j += 1; from = (i, j);
        } else if most[i + 1][j] >= most[i][j + 1] { i += 1 } else { j += 1 }
    }
}
fn matches(ts: &[Token], parts: &[Word]) -> Vec<(usize, usize)> {
    pairs(&ts.iter().map(|t| bare(&t.text)).collect::<Vec<_>>(), &parts.iter().map(|p| bare(&p.text)).collect::<Vec<_>>())
}
/// 자막의 글자 가운데 대본에서 지운 말인 것들.
fn unsaid(ts: &[Token], q: &Proposal, parts: &[Word]) -> BTreeSet<usize> {
    let mine = within(ts, q);
    if !mine.iter().any(|t| t.cut) { return BTreeSet::new(); }
    matches(mine, parts).into_iter().filter(|&(w, _)| mine[w].cut).map(|(_, p)| p).collect()
}
fn within<'a>(ts: &'a [Token], q: &Proposal) -> &'a [Token] {
    let a = ts.partition_point(|t| t.mid() < q.start);
    let b = ts.partition_point(|t| t.mid() < q.end);
    &ts[a..b.max(a)]
}

impl Project {
    pub fn tokens(&self) -> Vec<Token> {
        let Some(words) = &self.words else { return vec![] };
        let mut list: Vec<Token> = vec![];
        for (i, (c, a)) in self.track().iter().zip(self.clip_starts()).enumerate() {
            for w in words.get(&c.path).into_iter().flatten().filter(|w| w.mid() >= c.start && w.mid() < c.end) {
                list.push(Token { start: a + w.s.max(c.start) - c.start, end: a + w.e.min(c.end) - c.start, text: w.t.clone(), cut: false, word: Some(list.len()), clip: i, path: c.path.clone(), file_start: w.s });
            }
        }
        if list.is_empty() { return vec![]; }
        let unheard: Vec<(f64, f64)> = self.track().iter().zip(self.clip_starts()).filter(|(c, _)| !words.contains_key(&c.path) && blank_hex(&c.path).is_none()).map(|(c, a)| (a, a + c.length())).collect();
        let rest = |out: &mut Vec<Token>, from: f64, to: f64| {
            let mut put = |a: f64, b: f64, t: &str| if b - a >= PAUSE_MIN { out.push(Token { start: a, end: b, text: t.into(), cut: false, word: None, clip: 0, path: String::new(), file_start: 0.0 }) };
            let mut a = from;
            for u in unheard.iter().filter(|u| u.1 > from && u.0 < to) { put(a, u.0, ""); put(u.0.max(from), u.1.min(to), UNHEARD); a = u.1; }
            put(a, to, "");
        };
        let (mut out, mut cursor) = (vec![], 0.0f64);
        for w in list {
            rest(&mut out, cursor, w.start);
            cursor = cursor.max(w.end);
            out.push(w);
        }
        rest(&mut out, cursor, self.duration);
        let cuts = self.cuts();
        for t in &mut out {
            let m = t.mid();
            let k = cuts.partition_point(|c| c.1 <= m);
            t.cut = cuts.get(k).is_some_and(|c| c.0 <= m);
        }
        out
    }

    /// 자를 구간. quiet(가까운 시간, 아래 끝, 위 끝)는 그 사이에서 가장 조용한 시간.
    fn cut_span(&self, ts: &[Token], r: &RangeInclusive<usize>, quiet: &dyn Fn(f64, f64, f64) -> f64) -> (f64, f64) {
        let (f, l) = (&ts[*r.start()], &ts[*r.end()]);
        let (cuts, starts, track) = (self.cuts(), self.clip_starts(), self.track());
        let prev = r.start().checked_sub(1).map(|i| &ts[i]);
        let next = ts.get(r.end() + 1);
        let mut a = if f.is_pause() { if prev.is_none() || !f.text.is_empty() { f.start } else { f.start + 0.15 } } else {
            let floor = starts[f.clip].max(prev.map_or(0.0, |p| if p.is_pause() { p.start } else { p.end }));
            let gap = (f.start - floor).max(0.0);
            quiet((floor + (gap / 2.0).min(0.08)).max(f.start - 0.25), starts[f.clip].max(floor - 0.03), (f.start + 0.03).min(f.mid()))
        };
        let mut b = if l.is_pause() { if next.is_none() || !l.text.is_empty() { l.end } else { l.end - 0.15 } } else {
            let clip_end = starts[l.clip] + track[l.clip].length();
            let ceil = clip_end.min(next.map_or(self.duration, |n| if n.is_pause() { n.end } else { n.start }));
            let b = l.end + ((ceil - l.end).max(0.0) / 2.0).min(0.06);
            quiet(b, (l.end - 0.03).max(l.mid()), clip_end.min(b.max((ceil + 0.03).min(l.end + 0.12))))
        };
        // 바로 옆이 이미 잘려 있으면 짧은 조각이 남지 않게 붙인다.
        if let Some(p) = prev.filter(|p| p.cut) {
            if let Some(c) = cuts.iter().rev().find(|c| c.1 <= a + 0.001 && c.1 > p.start) { if a - c.1 < 0.6 { a = c.1; } }
        }
        if let Some(n) = next.filter(|n| n.cut) {
            if let Some(c) = cuts.iter().find(|c| c.0 >= b - 0.001 && c.0 < n.end) { if c.0 - b < 0.6 { b = c.0; } }
        }
        (a, b)
    }

    /// 고른 조각을 지운다. 자른 덩어리 수를 돌려준다.
    pub fn cut_tokens(&mut self, ts: &[Token], picked: &Picked, quiet: &dyn Fn(f64, f64, f64) -> f64) -> usize {
        let mut n = 0;
        for r in runs(picked) {
            if ts[r.clone()].iter().all(|t| t.cut) { continue; }
            let (a, b) = self.cut_span(ts, &r, quiet);
            if b - a < 0.05 { continue; }
            let said = ts[r].iter().filter(|t| !t.text.is_empty()).map(|t| t.text.as_str()).collect::<Vec<_>>().join(" ");
            let note = if said.is_empty() { "대본에서 쉼 지움".into() } else if said.chars().count() > 30 { format!("대본에서 지움: {}…", said.chars().take(30).collect::<String>()) } else { format!("대본에서 지움: {said}") };
            self.proposals.push(Proposal::manual(Kind::Cut, a, b).note(note));
            n += 1;
        }
        n
    }

    /// 되살린다. 고른 조각만 들어 있던 자르기는 풀고, 더 넓은 자르기는 그 부분만 도려낸다.
    pub fn restore_tokens(&mut self, ts: &[Token], picked: &Picked) {
        for r in runs(picked) {
            if !ts[r.clone()].iter().any(|t| t.cut) { continue; }
            let (f, l) = (&ts[*r.start()], &ts[*r.end()]);
            let before = r.start().checked_sub(1).map_or(0.0, |i| ts[i].end);
            let after = ts.get(r.end() + 1).map_or(self.duration, |t| t.start);
            let a = if f.is_pause() { f.start } else { (f.start - 0.08).max(f.start.min(before)) };
            let b = if l.is_pause() { l.end } else { (l.end + 0.08).min(l.end.max(after)) };
            let mut out = vec![];
            for q in std::mem::take(&mut self.proposals) {
                if q.kind != Kind::Cut || !q.active() || q.end <= a || q.start >= b { out.push(q); continue; }
                let mut inside = ts.iter().enumerate().filter(|(_, t)| t.mid() >= q.start && t.mid() < q.end).map(|(i, _)| i).peekable();
                if inside.peek().is_some() && inside.all(|i| picked.contains(&i)) {
                    if q.origin == "auto" { let mut x = q; x.status = Status::Rejected; out.push(x); }
                    continue;
                }
                let (mut left, mut right) = (q.clone(), q.clone());
                left.end = a; right.start = b;
                if q.note.starts_with("대본에서 지움") { left.note = "대본에서 지움".into(); right.note = left.note.clone(); }
                let keep = left.end - left.start >= 0.1;
                if keep { right.id = new_id(); out.push(left); }
                if right.end - right.start >= 0.1 { out.push(right); }
            }
            self.proposals = out;
        }
    }

    /// 자동 자막에서 지운 말을 뺀 레이어들. 자막 원본은 고치지 않는다.
    pub fn spoken_layers(&self) -> Vec<Proposal> {
        let ts: Vec<Token> = self.tokens().into_iter().filter(|t| !t.is_pause()).collect();
        let any = ts.iter().any(|t| t.cut);
        self.proposals.iter().filter(|p| !p.kind.reviewable() && p.kind != Kind::Speed && p.active() && p.end > p.start).filter_map(|q| {
            if !any || q.kind != Kind::Caption || q.origin != "auto" { return Some(q.clone()); }
            let mut parts = parse(q.text.as_deref()?);
            let (drop, n) = (unsaid(&ts, q, &parts), parts.len());
            if drop.is_empty() { return Some(q.clone()); }
            let mut i = 0;
            parts.retain(|_| { i += 1; !drop.contains(&(i - 1)) });
            if parts.is_empty() { return None; }
            let mut text = join(&parts);
            if drop.contains(&(n - 1)) { text.truncate(text.trim_end_matches(['.', ',']).len()); }   // 끝의 말이 빠져서 남은 쉼표는, 자막을 처음 만들 때처럼 뗀다
            Some(Proposal { text: Some(text), ..q.clone() })
        }).collect()
    }

    /// 보이는 자막의 글을 text로 고쳤을 때 담아 둘 글. 대본에서 지워서 안 보이던 말은 제자리에 남겨, 되살리면 자막에도 돌아온다.
    pub fn rewrite(&self, q: &Proposal, text: &str) -> String {
        if q.kind != Kind::Caption || q.origin != "auto" { return text.into(); }
        let ts: Vec<Token> = self.tokens().into_iter().filter(|t| !t.is_pause()).collect();
        let (old, new) = (parse(q.text.as_deref().unwrap_or("")), parse(text));
        let gone = unsaid(&ts, q, &old);
        if gone.is_empty() || gone.len() == old.len() { return text.into(); }   // 통째로 지워진 자막은 글이 다 보인다
        let seen: Vec<usize> = (0..old.len()).filter(|i| !gone.contains(i)).collect();
        let to: BTreeMap<usize, usize> = pairs(&seen.iter().map(|&i| bare(&old[i].text)).collect::<Vec<_>>(), &new.iter().map(|w| bare(&w.text)).collect::<Vec<_>>()).into_iter().map(|(i, j)| (seen[i], j)).collect();
        // 안 보이던 말의 자리: 바로 앞의 말이 남아 있으면 그 뒤, 바뀌었으면 뒤에 남아 있는 말의 앞
        let (mut out, mut next) = (vec![], 0);
        for &i in &gone {
            let at = match seen.iter().rev().find(|&&k| k < i) { None => 0, Some(k) => to.get(k).map(|j| j + 1).or_else(|| to.range(i..).next().map(|x| *x.1)).unwrap_or(new.len()) };
            out.extend_from_slice(&new[next..at]); next = at;
            out.push(old[i].clone());
        }
        out.extend_from_slice(&new[next..]);
        join(&out)
    }

    /// 잘못 알아들은 낱말을 고친다. 자동 자막의 같은 글자도 고친다.
    pub fn fix_word(&mut self, k: &Token, text: &str) {
        let text = text.split_whitespace().collect::<Vec<_>>().join("\u{a0}");
        if text.is_empty() || k.is_pause() { return; }
        let ts: Vec<Token> = self.tokens().into_iter().filter(|t| !t.is_pause()).collect();
        for q in self.proposals.iter_mut().filter(|q| q.kind == Kind::Caption && q.origin == "auto" && k.mid() >= q.start && k.mid() < q.end) {
            let mine = within(&ts, q);
            let mut parts = parse(q.text.as_deref().unwrap_or(""));
            let hit = matches(mine, &parts).into_iter().find(|&(w, p)| mine[w].word == k.word && bare(&parts[p].text) == bare(&k.text));
            if let Some((_, p)) = hit { parts[p].text = text.trim_matches(['.', ',']).into(); q.text = Some(join(&parts)); }
        }
        if let Some(w) = self.words.as_mut().and_then(|m| m.get_mut(&k.path)).and_then(|l| l.iter_mut().find(|w| (w.s - k.file_start).abs() < 0.0005 && w.t == k.text)) { w.t = text; }
    }

    /// 알아들은 낱말을 파일마다 나눠 담는다.
    pub fn store_words(&mut self, heard: &[Heard]) {
        let mut words = self.words.take().unwrap_or_default();
        for (c, a) in self.track().iter().zip(self.clip_starts()) {
            let list = words.entry(c.path.clone()).or_default();
            list.retain(|w| !(w.mid() >= c.start && w.mid() < c.end));
            for (s, e, t) in heard.iter().flat_map(|h| &h.words) {
                let m = (s + e) / 2.0;
                if m >= a && m < a + c.length() { list.push(Spoken { s: s - a + c.start, e: e - a + c.start, t: t.clone() }); }
            }
            list.sort_by(|x, y| x.s.total_cmp(&y.s));
        }
        self.words = Some(words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clip(path: &str, end: f64) -> Clip { Clip { id: path.into(), path: path.into(), face: None, start: 0.0, end, offset: None, volume: None, voice: None, cams: vec![] } }
    /// 대본을 만든 뒤에 넣은 영상을 쉼으로 보여 주면, 쉼을 지우다가 말이 가득한 영상을 통째로 지운다.
    #[test]
    fn 아직_듣지_않은_영상은_쉼과_다르다() {
        let mut p = Project::new("/a.mov", None, 0.0, 0.0);
        p.clips = Some(vec![clip("/새것.mov", 5.0), clip("/a.mov", 8.0), clip("/d/blank/빈 화면 101014.mp4", 3.0), clip("/b.mov", 12.0)]);
        p.duration = 28.0;
        p.words = Some([("/a.mov".to_string(), vec![Spoken { s: 0.1, e: 0.6, t: "안녕".into() }, Spoken { s: 6.0, e: 6.5, t: "끝".into() }])].into());
        let said = |p: &Project| p.tokens().iter().map(|t| (t.text.clone(), (t.start * 10.0).round() as i32, (t.end * 10.0).round() as i32, t.cut)).collect::<Vec<_>>();
        let (s, n) = (|t: &str, a, b, cut| (t.to_string(), a, b, cut), UNHEARD);
        assert_eq!(said(&p), [s(n, 0, 50, false), s("안녕", 51, 56, false), s("", 56, 110, false), s("끝", 110, 115, false), s("", 115, 160, false), s(n, 160, 280, false)], "빈 화면은 들을 것이 없으니 쉼이다");
        // 그것을 지우면 그 영상만 앞뒤로 남는 것 없이 빠지고, 무엇을 지웠는지 적힌다
        let ts = p.tokens();
        assert_eq!(p.cut_tokens(&ts, &[5].into(), &|t, _, _| t), 1);
        let q = p.proposals.last().unwrap();
        assert_eq!((q.start, q.end, q.note.as_str()), (16.0, 28.0, "대본에서 지움: 받아쓰지 않은 영상"));
        assert_eq!(p.cuts(), [(16.0, 28.0)]);
        // 들어 보니 말이 없었으면 쉼이다
        p.words.as_mut().unwrap().insert("/b.mov".into(), vec![]);
        assert!(said(&p).iter().filter(|x| x.0 == n).count() == 1);
    }
    /// 지운 말은 자막에서도 빠지고, 그 자막을 고친 뒤에 되살려도 돌아온다.
    #[test]
    fn 지운_말은_자막에서도_빠진다() {
        let mut p = Project::new("/a.mov", None, 12.0, 0.0);
        let w = |s: f64, t: &str| Spoken { s, e: s + 0.4, t: t.into() };
        p.words = Some([("/a.mov".to_string(), vec![w(1.0, "사진이"), w(1.5, "쌓이면,"), w(2.0, "찾기,"), w(2.5, "그러니까,"), w(3.0, "찾기가"), w(3.5, "어렵죠."), w(6.0, "끝."), w(6.5, "정리암"), w(7.0, "좋아요.")])].into());
        let mut line = |a, b, t: &str| { let mut q = Proposal::new(Kind::Caption, a, b); q.status = Status::Accepted; q.text = Some(t.into()); p.proposals.push(q); };
        line(1.0, 2.45, "사진이 쌓이면, 찾기"); line(2.5, 4.0, "그러니까, 찾기가 어렵죠"); line(6.0, 8.0, "끝. 정리함 좋아요");
        let shown = |p: &Project| p.spoken_layers().iter().map(|q| q.text.clone().unwrap()).collect::<Vec<_>>();
        let pick = |p: &mut Project, cut: bool, l: &[&str]| { let ts = p.tokens(); let i = (0..ts.len()).filter(|&i| l.contains(&ts[i].text.as_str())).collect(); if cut { p.cut_tokens(&ts, &i, &|t, _, _| t); } else { p.restore_tokens(&ts, &i); } };
        let old = shown(&p);
        pick(&mut p, true, &["찾기,", "그러니까,"]);
        assert_eq!(shown(&p), ["사진이 쌓이면", "찾기가 어렵죠", "끝. 정리함 좋아요"]);
        // 보이는 글을 고쳐도 안 보이는 말은 그대로 있고, 새로 쓴 말이 대신 빠지지 않는다
        let q = p.proposals[0].clone();
        for (new, kept) in [("사진이 쌓이면", "사진이 쌓이면 찾기"), ("사진이 많이 쌓이면", "사진이 많이 쌓이면 찾기"), ("사진이 쌓이면 힘들죠", "사진이 쌓이면 찾기 힘들죠"), ("*사진*", "*사진* 찾기"), ("파일이 쌓이면", "파일이 쌓이면 찾기")] {
            assert_eq!(p.rewrite(&q, new), kept);
            p.proposals[0].text = Some(kept.into());
            assert_eq!(shown(&p)[0], new);
        }
        p.proposals[0].text = q.text.clone();
        assert_eq!(p.rewrite(&p.proposals[1], "찾기가 정말 어렵죠"), "그러니까, 찾기가 정말 어렵죠");
        assert_eq!(p.rewrite(&p.proposals[2], "끝"), "끝", "지운 말이 없는 자막은 쓴 그대로 담는다");
        // 자막에서만 고친 낱말도, 대본에서 그 말을 지우면 빠진다
        pick(&mut p, true, &["정리암"]);
        assert_eq!(shown(&p)[2], "끝. 좋아요");
        pick(&mut p, false, &["찾기,", "그러니까,", "정리암"]);
        assert_eq!(shown(&p), old);
        // 통째로 지워진 자막은 나오지 않는다
        pick(&mut p, true, &["끝.", "정리암", "좋아요."]);
        assert_eq!(shown(&p).len(), 2);
        assert_eq!(p.rewrite(&p.proposals[2], "다른 말"), "다른 말");
    }
}
