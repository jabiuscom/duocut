use crate::model::Project;
use std::time::{Duration, Instant};

/// 열린 편집과 실행 취소. 편집을 바꾸는 길은 `mutate` 하나뿐이다.
#[derive(Default)]
pub struct History { pub project: Option<Project>, undo: Vec<Project>, redo: Vec<Project>, last: Option<(Instant, Vec<String>)> }

pub const EMPTY: &str = "영상이 하나도 남지 않아서 적용하지 않았습니다";
const BROKEN: &str = "시간이나 크기를 계산하지 못해서 적용하지 않았습니다";

impl History {
    pub fn open(&mut self, p: Project) { *self = History { project: Some(p), ..Default::default() }; }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    /// 바뀌었으면 Ok(true). 영상이 하나도 남지 않는 변경은 받지 않는다.
    pub fn mutate(&mut self, f: impl FnOnce(&mut Project)) -> Result<bool, String> {
        let Some(old) = self.project.as_ref() else { return Err("열린 영상이 없습니다".into()) };
        let mut p = old.clone();
        f(&mut p);
        if &p == old { return Ok(false); }
        if p.broken() { return Err(BROKEN.into()); }
        if !p.standalone() && p.clips.as_ref().is_some_and(|c| c.is_empty() || p.duration < 0.2) { return Err(EMPTY.into()); }
        if p.duration > 0.0 && p.segments().is_empty() && !old.segments().is_empty() { return Err(EMPTY.into()); }
        // 슬라이더를 끄는 동안처럼 같은 항목을 잇달아 고칠 때만 한 단계로 묶는다.
        let same = old.clips == p.clips && old.proposals.len() == p.proposals.len() && old.proposals.iter().zip(&p.proposals).all(|(a, b)| a.id == b.id);
        let what: Vec<String> = old.proposals.iter().zip(&p.proposals).filter(|(a, b)| a != b).map(|(a, _)| a.id.clone()).collect();
        if !same || self.last.as_ref().is_none_or(|(t, w)| t.elapsed() > Duration::from_millis(600) || *w != what) {
            self.undo.push(old.clone());
            if self.undo.len() > 100 { self.undo.remove(0); }
        }
        self.last = Some((Instant::now(), what));
        self.redo.clear();
        self.project = Some(p);
        Ok(true)
    }
    pub fn undo(&mut self) -> bool { Self::step(&mut self.project, &mut self.undo, &mut self.redo, &mut self.last) }
    pub fn redo(&mut self) -> bool { Self::step(&mut self.project, &mut self.redo, &mut self.undo, &mut self.last) }
    fn step(now: &mut Option<Project>, from: &mut Vec<Project>, to: &mut Vec<Project>, last: &mut Option<(Instant, Vec<String>)>) -> bool {
        let Some(p) = from.pop() else { return false };
        if let Some(cur) = now.replace(p) { to.push(cur); }
        *last = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, Proposal};
    #[test]
    fn 되돌리고_다시_하고_전부_지우기는_막는다() {
        let mut h = History::default();
        assert!(h.mutate(|_| {}).is_err());
        h.open(Project::new("a", None, 10.0, 0.0));
        let first = h.project.clone();
        assert_eq!(h.mutate(|_| {}), Ok(false));
        for i in 0..3 { let a = i as f64 * 2.0; assert_eq!(h.mutate(|p| p.proposals.push(Proposal::manual(Kind::Cut, a, a + 1.0))), Ok(true)); }
        let last = h.project.clone();
        assert!(h.mutate(|p| p.proposals.push(Proposal::manual(Kind::Cut, 0.0, 10.0))).is_err());
        assert_eq!(h.project, last);
        while h.undo() {}
        assert_eq!(h.project, first);
        while h.redo() {}
        assert_eq!(h.project, last);
        assert!(h.undo() && h.mutate(|p| p.settings.pip_left = true).unwrap() && !h.can_redo());
    }

    /// 숫자가 아닌 값(0으로 나눈 결과 등)은 저장하면 null이 되어 다음에 열리지 않는다. 그런 편집은 받지 않는다.
    #[test]
    fn 숫자가_아닌_값은_받지_않는다() {
        let mut h = History::default();
        h.open(Project::new("a", None, 10.0, 0.0));
        let first = h.project.clone();
        let bad: [fn(&mut Project); 6] = [|p| p.duration = f64::NAN, |p| p.settings.pip_x = Some(f64::INFINITY), |p| p.settings.caption_size = f64::NAN,
            |p| p.proposals.push(Proposal::manual(Kind::Cut, 0.0, f64::INFINITY)), |p| { let mut q = Proposal::manual(Kind::Text, 0.0, 1.0); q.scale = Some(f64::NAN); p.proposals.push(q) },
            |p| p.words = Some([("a".to_string(), vec![crate::Spoken { s: 0.0, e: f64::NAN, t: "말".into() }])].into())];
        for f in bad { assert_eq!(h.mutate(f), Err(BROKEN.to_string())); }
        assert_eq!(h.project, first);
        assert!(!h.can_undo() && !serde_json::to_string(&h.project).unwrap().contains("null"));
    }
}
