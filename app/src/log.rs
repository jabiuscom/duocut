//! 기록 파일(duocut.log). 윈도우의 앱에는 터미널이 없어서, 문제가 생겼을 때 볼 것이 이것뿐이다.
//! 사용자가 남에게 보여 줄 수 있는 파일이라 홈 폴더의 이름은 ~로 바꿔 적는다. 열쇠와 대본은 적지 않는다.
use crate::state::lock;
use std::{io::Write, path::{Path, PathBuf}, sync::{Mutex, OnceLock}, time::{SystemTime, UNIX_EPOCH}};

static FILE: OnceLock<PathBuf> = OnceLock::new();
/// 이보다 커지면 하나만 옛 파일로 남기고 새로 시작한다.
const MAX: u64 = 1 << 20;

pub fn path() -> Option<&'static Path> { FILE.get().map(PathBuf::as_path) }
pub fn start(data: &Path) {
    let _ = FILE.set(data.join("duocut.log"));
    duocut_engine::set_log(add);
    add(&format!("DuoCut {} 시작 ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
}
pub fn add(text: &str) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let t = tidy(text);
    // eprintln!은 받는 쪽이 끊겼으면 여기서 죽는다. 그 소식을 적으려고 다시 불리면 ONE을 쥔 채로 영원히 기다린다.
    let _ = writeln!(std::io::stderr(), "{t}");
    let Some(f) = FILE.get() else { return };
    if f.metadata().is_ok_and(|m| m.len() > MAX) { let _ = std::fs::rename(f, f.with_extension("old.log")); }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut o| writeln!(o, "{} {t}", clock(now)));
}
fn tidy(text: &str) -> String {
    let mut t = text.to_string();
    if let Some(h) = dirs::home_dir().map(|h| h.to_string_lossy().to_string()).filter(|h| h.len() > 3) {
        // 윈도우의 폴더는 C:/Users/… 나 C:\\Users\\… 로도 찍힌다.
        for x in [h.replace('\\', r"\\"), h.replace('\\', "/"), h] { t = t.replace(&x, "~"); }
    }
    // 서버가 돌려준 오류 글에 열쇠의 일부가 섞여 있을 수 있다.
    duocut_ai::hide(&t).trim_end().chars().take(4000).collect::<String>().replace('\n', "\n    ")
}
/// 1970년부터의 초를 "2026-01-02 03:04:05Z"로 적는다(세계 표준시).
fn clock(s: u64) -> String {
    let (days, t) = ((s / 86400) as i64, s % 86400);
    // 3월을 한 해의 처음으로 보고 400년을 한 묶음으로 센다(윤날이 맨 끝에 오게).
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", yoe + era * 400 + i64::from(m <= 2), t / 3600, t / 60 % 60, t % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 시각과_글을_다듬는다() {
        for (s, want) in [(0, "1970-01-01 00:00:00Z"), (951_782_400, "2000-02-29 00:00:00Z"), (1_767_322_845, "2026-01-02 03:00:45Z"), (4_102_444_799, "2099-12-31 23:59:59Z")] { assert_eq!(clock(s), want); }
        let home = dirs::home_dir().unwrap();
        assert_eq!(tidy(&format!("{}: 없음\n둘째 줄\n", home.join("a.mp4").display())), format!("~{}a.mp4: 없음\n    둘째 줄", std::path::MAIN_SEPARATOR));
        assert_eq!(tidy(&format!("{}/a.mp4", home.display().to_string().replace('\\', "/"))), "~/a.mp4");
        assert_eq!(tidy("오류 401: Incorrect API key provided: abcd-1234567890abcdefghij"), "오류 401: Incorrect API key provided: …");
    }
}
