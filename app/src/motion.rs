//! Remotion(코드로 움직이는 그래픽을 만드는 도구) 연결. 처음 쓸 때 npm으로 받아(약 1GB) 앱의 자료 폴더에 두고, 그릴 때마다 Node로 motion/draw.cjs를 돌린다.
//! 그릴 코드는 AI가 쓰고, AI는 대본이나 웹 글에 숨은 말에 속을 수 있다. 그래서 코드를 믿지 않는다. check는 돌리기 전에 걸러 고칠 곳을 알려 주고, 정말 막는 것은 draw.cjs와 cage.sb다.
use crate::{shell, state::Res};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::Duration};

#[path = "../motion/scan.rs"]
mod scan;
pub use scan::check;

/// 받을 부품과 그 확인 값은 motion/package-lock.json에 모두 적혀 있다. 판을 올릴 때는 빈 폴더에 package.json만 두고
/// npm install --package-lock-only --ignore-scripts 로 그 파일도 다시 만들고, 맨 아래의 시험 둘(정말_…)을 정말 돌려 본다.
/// 5.0부터는 이용 조건이 바뀐다. 사용자가 Remotion 코드를 직접 고치거나 넣는 데스크톱 앱에는 쓸 수 없다고 적혀 있어서(remotion.dev/docs/terms), 만들기의 '코드' 칸을 둔 채로는 올리지 않는다.
const VERSION: &str = "4.0.551";
/// 가장 까다로운 부품(rspack)은 20.19부터라고 적혀 있지만 그리는 데는 그것을 쓰지 않는다. 20, 22, 24에서 돌려 보았다.
const NODE: u32 = 20;
pub const TEMPLATES: [(&str, &str, &str, &str); 5] = [
    ("title", "제목", "큰 제목이 한 글자씩 올라옵니다. 둘째 줄은 부제목", include_str!("../motion/title.tsx")),
    ("lower", "이름표", "왼쪽 아래 이름표. 둘째 줄은 직함", include_str!("../motion/lower.tsx")),
    ("points", "목록", "줄마다 항목이 하나씩 나타납니다. 첫 줄은 제목", include_str!("../motion/points.tsx")),
    ("number", "숫자", "첫 줄의 숫자까지 세어 올라갑니다. 둘째 줄은 설명", include_str!("../motion/number.tsx")),
    ("outro", "마무리", "가운데로 모이는 끝인사. 둘째 줄은 안내", include_str!("../motion/outro.tsx")),
];
fn root() -> PathBuf {
    let data = dirs::data_dir().unwrap_or_default();
    pick(crate::prefs::env_dir("DUOCUT_DATA").unwrap_or_else(|| data.join("DuoCutRust")).join("remotion"), data.join("DuoCut/remotion"))
}
/// 예전 앱이 옛 자리에 이미 다 받아 두었으면 1GB를 또 받지 않고 그것을 쓴다.
fn pick(new: PathBuf, old: PathBuf) -> PathBuf { if !done(&new) && done(&old) { old } else { new } }
fn cli(root: &Path) -> PathBuf { root.join("node_modules/@remotion/cli/remotion-cli.js") }
fn ready(root: &Path) -> PathBuf { root.join(format!(".ready-{VERSION}")) }
fn done(root: &Path) -> bool { ready(root).is_file() && cli(root).is_file() && root.join("node_modules/.remotion/chrome-headless-shell").is_dir() }
pub fn installed() -> bool { done(&root()) }

/// 쓸 수 있는 Node의 진짜 자리. 찾은 것이 다른 것을 대신 부르는 껍데기이거나 너무 옛날 것일 수 있어 직접 물어본다.
async fn node() -> Res<PathBuf> {
    let ask = |p: PathBuf| async move {
        let r = shell::run(&p, &["-p".into(), "process.versions.node + ' ' + process.execPath".into()], None, None, &[], |_| {}).await.ok()?;
        r.1.trim().split_once(' ').map(|(v, p)| (v.to_string(), PathBuf::from(p)))
    };
    let mut old = None;
    for login in [false, true] {
        let p = match login {
            false => duocut_ai::find_program("node"),
            #[cfg(unix)] true => {
                // 앱은 터미널 설정을 모르므로 로그인 셸에 물어본다.
                let r = shell::run(Path::new("/bin/zsh"), &["-ilc".into(), "node -p process.execPath".into()], None, None, &[], |_| {}).await?;
                r.1.lines().map(|l| PathBuf::from(l.trim())).rfind(|p| p.is_absolute() && p.is_file())
            }
            #[cfg(not(unix))] true => None,
        };
        let Some((v, p)) = (match p { Some(p) => ask(p).await, None => None }) else { continue };
        if major(&v) >= NODE { return Ok(p); }
        old = Some(v);
    }
    Err(match old {
        Some(v) => format!("Node.js {NODE} 이상이 필요합니다. 지금 있는 것은 {v}입니다. nodejs.org에서 LTS라고 적힌 것을 새로 설치한 뒤, DuoCut을 껐다 켜고 다시 해 주세요."),
        None => "Node.js를 찾지 못했습니다. nodejs.org에서 LTS라고 적힌 것을 받아 설치한 뒤, DuoCut을 껐다 켜고 다시 해 주세요.".into(),
    })
}
fn major(v: &str) -> u32 { v.split('.').next().and_then(|n| n.parse().ok()).unwrap_or(0) }

pub async fn install(note: impl Fn(&str)) -> Res<()> {
    if installed() { return Ok(()); }
    note("Remotion 내려받는 중… (처음 한 번, 약 1GB)");
    // 처음 쓰면서 그래픽을 여러 개 부탁하면 한꺼번에 들어온다. 하나만 받고 나머지는 기다린다.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    if installed() { return Ok(()); }
    get(&root(), note).await
}
async fn get(root: &Path, note: impl Fn(&str)) -> Res<()> {
    let node = node().await?;
    let bin = node.parent().unwrap().to_path_buf();
    let npm = bin.join(if cfg!(windows) { "npm.cmd" } else { "npm" });
    let npm = if npm.is_file() { npm } else { duocut_ai::find_program("npm").ok_or(format!("npm을 찾지 못했습니다 ({})", bin.display()))? };
    let put = |n: &str, s: &str| std::fs::write(root.join(n), s).map_err(|e| why(&e.to_string()));
    std::fs::create_dir_all(root).map_err(|e| why(&e.to_string()))?;
    put("package.json", include_str!("../motion/package.json"))?;
    put("package-lock.json", include_str!("../motion/package-lock.json"))?;
    // ci는 적힌 판만 받고 받은 것이 적힌 확인 값과 같은지 본다. 받은 부품이 설치하면서 무엇을 실행하지도 못하게 한다.
    let a = shell::run(&npm, &["ci", "--ignore-scripts", "--no-audit", "--no-fund"].map(String::from), Some(root), Some(&bin), &[], |_| {}).await?;
    // Node 20에 딸린 npm(10.8)은 인터넷이 끊겨 받지 못하고도 0으로 끝난다. 이 파일은 npm이 모두 받은 뒤에야 적으므로 함께 본다.
    if a.0 != 0 || !root.join("node_modules/.package-lock.json").is_file() { return Err(format!("Remotion을 설치하지 못했습니다: {}", why(&a.1))); }
    note("그림 그리는 브라우저 내려받는 중…");
    let b = shell::run(&node, &[text(&cli(root)), "browser".into(), "ensure".into()], Some(root), Some(&bin), &[], |_| {}).await?;
    if b.0 != 0 { return Err(format!("브라우저를 내려받지 못했습니다: {}", why(&b.1))); }
    put(&format!(".ready-{VERSION}"), "")
}
fn text(p: &Path) -> String { p.to_string_lossy().into() }
/// 디스크가 가득 찼다는 말. 프로그램마다, 윈도우의 언어마다 다르게 적는다.
fn full(s: &str) -> Option<String> {
    ["ENOSPC", "o space left", "os error 28)", "os error 112)", "not enough space"].iter().any(|w| s.contains(w)).then(|| "디스크에 자리가 없습니다. 2GB쯤 비운 뒤 다시 해 주세요.".into())
}
/// 내려받지 못한 까닭 가운데 흔한 것은 할 일을 알려 주는 말로 바꾼다. npm ci는 인터넷이 끊기면 까닭 대신 "Exit handler never called!"만 적는다(10과 11에서 확인).
fn why(s: &str) -> String {
    let has = |l: &[&str]| l.iter().any(|w| s.contains(w));
    full(s).unwrap_or_else(|| {
        if has(&["EINTEGRITY"]) { "받은 파일이 원래 것과 달라 멈췄습니다. 잠시 뒤 다시 해 주세요.".into() }
        else if has(&["Exit handler never called", "ENOTFOUND", "EAI_AGAIN", "ECONNREFUSED", "ECONNRESET", "ETIMEDOUT", "ENETUNREACH", "EHOSTUNREACH", "ENETDOWN", "ERR_SOCKET_TIMEOUT", "UND_ERR_", "fetch failed", "CERT_", "_CERT", "certificate"]) { "내려받는 곳에 연결하지 못했습니다. 인터넷 연결을 확인한 뒤 다시 해 주세요. 회사나 학교에서는 내려받기를 막아 두었을 수도 있습니다.".into() }
        else if has(&["EACCES", "EPERM", "os error 13)", "os error 5)"]) { format!("저장 폴더에 쓸 수 없습니다.\n{}", shell::tail(s, 300)) }
        else { shell::tail(s, 300) }
    })
}

/// #RGB, #RRGGBB, #RRGGBBAA만 받아 #RRGGBB(AA)로 고쳐 준다. 색은 CSS에 그대로 들어가므로 url(…) 같은 글이 끼면 안 된다.
pub fn color(s: &str) -> Option<String> {
    let h = s.trim().strip_prefix('#').filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?.to_uppercase();
    match h.len() { 3 => Some(h.chars().flat_map(|c| [c, c]).collect()), 6 | 8 => Some(h), _ => None }.map(|h| format!("#{h}"))
}

/// 한 번 쓰고 치울 작업 폴더. 우리가 방금 만든 것만 지운다.
struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        let p = std::mem::take(&mut self.0);
        let _ = std::fs::remove_dir_all(&p);
        // 그리다 멈추면 끝나 가는 크롬이 아직 파일을 잡고 있거나 새로 쓴다. 조금 뒤에 몇 번 더 본다.
        std::thread::spawn(move || for _ in 0..12 { std::thread::sleep(Duration::from_millis(250)); if p.exists() { let _ = std::fs::remove_dir_all(&p); } });
    }
}
/// 컴퓨터가 갑자기 꺼지면 작업 폴더가 남는다. 하루 지난 것을 치우되, 우리가 만든 이름만 지운다.
fn sweep(jobs: &Path) {
    for e in std::fs::read_dir(jobs).into_iter().flatten().flatten() {
        let old = e.metadata().is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86_400)));
        if old && e.file_name().to_string_lossy().starts_with("rust-") { let _ = std::fs::remove_dir_all(e.path()); }
    }
}
/// 맥에서는 그리는 일을 통째로 가둔다(cage.sb). 이런 도구가 없는 윈도우에는 draw.cjs의 벽만 있다. 규칙은 진짜 경로로만 맞춰 보므로 바로 가기를 먼저 푼다.
#[cfg(target_os = "macos")]
fn cage(node: &Path, job: &Path, root: &Path) -> Vec<String> {
    #[cfg(test)] if tests::OPEN.load(Relaxed) { return vec![]; } // 가두지 못하는 컴퓨터를 흉내 낸다.
    let dirs = [("JOB", job.into()), ("ROOT", root.into()), ("NODE", node.into()), ("LIB", node.ancestors().nth(2).unwrap_or(node).join("lib")), ("FONTS", dirs::font_dir().map_or("/Library/Fonts".into(), |p| real(&p)))];
    let mut a: Vec<String> = dirs.iter().flat_map(|(k, v): &(_, PathBuf)| ["-D".into(), format!("{k}={}", text(v))]).collect();
    a.extend(["-p".into(), include_str!("../motion/cage.sb").into(), text(node)]);
    a
}
/// 바로 가기가 아닌 진짜 파일인지. 갇힌 코드가 내 파일을 가리키는 바로 가기를 놓아두면, 가두지 않은 우리가 대신 읽어 AI에게 보내 주게 된다.
fn own(p: &Path) -> bool { p.symlink_metadata().is_ok_and(|m| m.is_file()) }
fn real(p: &Path) -> PathBuf { if cfg!(windows) { std::path::absolute(p) } else { p.canonicalize() }.unwrap_or(p.into()) }

/// check를 거친 코드를 넣어 주어야 한다. 거치지 않았어도 해를 끼치지는 못하지만, 까닭을 알기 어려운 오류가 난다.
pub async fn render(code: &str, mut props: Value, seconds: f64, size: (i64, i64), transparent: bool, to: &Path, progress: impl Fn(f64)) -> Res<()> {
    if let Some(a) = props.get_mut("accent") { *a = json!(a.as_str().and_then(color).ok_or("강조 색은 #21CCD6처럼 적어 주세요.")?); }
    let node = node().await?;
    let root = root();
    sweep(&root.join("jobs"));
    let dir = Work(root.join("jobs").join(format!("rust-{}", uuid::Uuid::new_v4())));
    let disk = |e: std::io::Error| full(&e.to_string()).unwrap_or(format!("저장 폴더에 쓰지 못했습니다: {e}"));
    std::fs::create_dir_all(&dir.0).map_err(disk)?;
    let (root, job) = (real(&root), real(&dir.0));
    let what = json!({ "size": [size.0, size.1], "frames": ((seconds * 30.0).round() as i64).max(1), "clear": transparent, "props": props }).to_string();
    for (n, s) in [("Motion.tsx", code), ("stage.tsx", include_str!("../motion/stage.tsx")), ("draw.cjs", include_str!("../motion/draw.cjs")), ("job.json", &what)] { std::fs::write(job.join(n), s).map_err(disk)?; }
    let args = vec![text(&job.join("draw.cjs")), text(&root)];
    #[cfg(target_os = "macos")] let ways = [("/usr/bin/sandbox-exec".into(), [cage(&node, &job, &root), args.clone()].concat()), (node.clone(), args)];
    #[cfg(not(target_os = "macos"))] let ways = [(node.clone(), args)];
    let (mut out, began) = ((-1, String::new()), AtomicBool::new(false));
    for (bin, args) in ways {
        out = shell::run(&bin, &args, Some(&root), node.parent(), &[], |t| { if t.contains("그리기를 시작합니다") { began.store(true, Relaxed); } if let Some(p) = count(t) { progress(p) } }).await.unwrap_or_else(|e| (-1, e));
        // draw.cjs가 시작도 못 했으면 가두는 도구가 없거나 Node가 뜻밖의 자리에 있는 것이다. 그때만 가두지 않는 길을 본다.
        // 작업 폴더에 남은 것으로 알아보면, 갇힌 코드가 그것을 지우고 가두지 않은 채 다시 돌게 할 수 있다.
        if began.load(Relaxed) { break; }
        #[cfg(test)] assert!(tests::OPEN.load(Relaxed), "가두지 못했다: {}", out.1); // 조용히 가두지 않고 그린 것을 시험이 알아채게
        #[cfg(not(test))] crate::log::add(&format!("그리기를 시작하지 못했습니다({}): {}", bin.display(), shell::tail(&out.1, 300)));
        // 앱에 든 틀은 믿을 수 있어 가두지 않고라도 그린다. AI가 쓴 코드는 가둔 채로 돌린다고 하고 허락을 받았으니 그리지 않는다.
        #[cfg(all(target_os = "macos", not(test)))] if !TEMPLATES.iter().any(|t| t.3 == code) { return Err("이 컴퓨터에서는 그리는 프로그램을 가두지 못해서, AI가 쓴 코드는 그리지 않았습니다. nodejs.org에서 Node.js를 새로 설치한 뒤 다시 해 주세요.".into()); }
    }
    let made = job.join(if transparent { "out.mov" } else { "out.mp4" });
    if out.0 != 0 || !own(&made) {
        let said = Some(job.join("error.txt")).filter(|p| own(p)).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_else(|| shell::tail(&out.1, 900));
        return Err(format!("움직이는 그래픽을 만들지 못했습니다: {}", full(&said).unwrap_or(said)));
    }
    // 가둔 채로는 작업 폴더 밖에 쓰지 못하므로 여기서 옮긴다. 다른 디스크면 옮기지 못해 베낀다.
    let to = to.to_path_buf();
    tokio::task::spawn_blocking(move || {
        if let Some(d) = to.parent() { std::fs::create_dir_all(d)?; }
        std::fs::rename(&made, &to).or_else(|_| std::fs::copy(&made, &to).map(|_| ()).inspect_err(|_| { let _ = std::fs::remove_file(&to); }))
    }).await.map_err(|e| e.to_string())?.map_err(disk)
}
/// "Rendered 12/90" 같은 줄에서 진행을 읽는다.
fn count(s: &str) -> Option<f64> {
    s.rmatch_indices('/').find_map(|(i, _)| {
        let a: String = s[..i].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
        let b: String = s[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
        let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
        (b > 0.0).then(|| (a / b).min(1.0))
    })
}

#[cfg(test)]
mod tests {
    use super::{scan::tests::parts, *};
    use std::{collections::BTreeSet, io::{Read, Write}, net::{TcpListener, TcpStream, UdpSocket}, sync::{Arc, Mutex}, time::Instant};
    /// 켜면 맥에서도 가두지 않고 그린다.
    pub static OPEN: AtomicBool = AtomicBool::new(false);
    /// 시험하는 동안만 쓰는 폴더
    struct Temp(PathBuf);
    impl Temp { fn new() -> Temp { let p = std::env::temp_dir().join(format!("duocut-{}", uuid::Uuid::new_v4())); std::fs::create_dir_all(&p).unwrap(); Temp(real(&p)) } }
    impl Drop for Temp { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    fn names(d: &Path) -> BTreeSet<String> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into()).collect() }

    #[test]
    fn 코드를_거르고_진행을_읽는다() {
        for t in TEMPLATES { check(t.3).unwrap(); }
        for bad in ["export default 1; import fs from 'fs'", "import 'http://a'; export default 1", "export default require('x')", "export default import('x')", "const a = 1", "export {x} from \"os\"; export default 1"] { assert!(check(bad).is_err(), "{bad}"); }
        assert_eq!(count("Rendered 45/90, time"), Some(0.5));
        assert_eq!(count("a/b"), None);
    }
    #[tokio::test]
    async fn 색만_받는다() {
        for (a, b) in [("#21CCD6", "#21CCD6"), (" #21ccd6\n", "#21CCD6"), ("#abc", "#AABBCC"), ("#21ccd680", "#21CCD680")] { assert_eq!(color(a).as_deref(), Some(b)); }
        for bad in ["", "#", "red", "21CCD6", "#12", "#1234", "#12345", "#1234567", "#123456789", "#GGGGGG", "#21CCD6;", "##21CCD", "#２１２", "#가나", "url(https://a)", "#fff url(https://a)", "#fff/**/"] {
            assert_eq!(color(bad), None, "{bad}");
            let e = render("", json!({ "accent": bad }), 1.0, (2, 2), false, Path::new("/없음/a.mp4"), |_| {}).await.unwrap_err();
            assert!(e.contains("강조 색"), "{e}");
        }
    }
    #[test]
    fn 받을_부품이_모두_적혀_있다() {
        let read = |s| serde_json::from_str::<Value>(s).unwrap();
        let (want, lock) = (read(include_str!("../motion/package.json")), read(include_str!("../motion/package-lock.json")));
        assert_eq!(want["dependencies"], json!({ "@remotion/cli": VERSION, "remotion": VERSION, "react": "19.3.1", "react-dom": "19.3.1" }));
        assert_eq!((&lock["lockfileVersion"], &lock["packages"][""]["dependencies"]), (&json!(3), &want["dependencies"]));
        let all = lock["packages"].as_object().unwrap();
        for (name, p) in all.iter().filter(|p| !p.0.is_empty()) {
            assert!(p["integrity"].as_str().is_some_and(|s| s.starts_with("sha512-")) && p["resolved"].as_str().is_some_and(|s| s.starts_with("https://registry.npmjs.org/")), "{name}");
        }
        // 어느 컴퓨터에서 만들었든 맥과 윈도우의 부품이 다 있어야 한다.
        for name in ["@esbuild/darwin-arm64", "@esbuild/darwin-x64", "@esbuild/win32-x64", "@esbuild/win32-arm64", "@rspack/binding-darwin-arm64", "@rspack/binding-darwin-x64", "@rspack/binding-win32-x64-msvc", "@rspack/binding-win32-arm64-msvc", "@remotion/compositor-darwin-arm64", "@remotion/compositor-darwin-x64", "@remotion/compositor-win32-x64-msvc"] {
            assert_eq!(all.get(&format!("node_modules/{name}")).map(|p| &p["optional"]), Some(&json!(true)), "{name}");
        }
    }
    #[test]
    fn 받아_둔_자리를_고르고_오래된_작업만_치운다() {
        let t = Temp::new();
        let (new, old) = (t.0.join("new"), t.0.join("old"));
        let fill = |r: &Path| { for f in [ready(r), cli(r), r.join("node_modules/.remotion/chrome-headless-shell/x")] { std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, "").unwrap(); } };
        assert_eq!(pick(new.clone(), old.clone()), new);
        fill(&old);
        assert_eq!(pick(new.clone(), old.clone()), old);
        std::fs::remove_dir_all(old.join("node_modules/.remotion")).unwrap();
        assert_eq!(pick(new.clone(), old.clone()), new, "크롬이 없으면 다 받은 것이 아니다");
        fill(&old); fill(&new);
        assert_eq!(pick(new.clone(), old), new);

        #[cfg(unix)] {
            let jobs = new.join("jobs");
            for (n, days) in [("rust-old", 2), ("rust-new", 0), ("other-old", 2)] {
                std::fs::create_dir_all(jobs.join(n).join("tmp")).unwrap();
                std::fs::File::open(jobs.join(n)).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(days * 90_000)).unwrap();
            }
            sweep(&jobs);
            assert_eq!(names(&jobs), ["other-old", "rust-new"].map(String::from).into());
            std::os::unix::fs::symlink(ready(&new), t.0.join("link")).unwrap();
            assert_eq!([own(&ready(&new)), own(&t.0.join("link")), own(&jobs), own(&t.0.join("없음"))], [true, false, false, false]);
        }
    }
    #[test]
    fn 까닭을_알아듣게_적는다() {
        // 앞의 셋은 정말 그렇게 만들어 놓고(없는 주소, 끊긴 인터넷, 가득 찬 디스크) 돌려서 얻은 글이다.
        for (s, want) in [("npm error Exit handler never called!\nnpm error This is an error with npm itself. Please report this error at:", "인터넷 연결"),
            ("Error: Could not download Chrome Headless Shell from https://remotion.media/a.zip: getaddrinfo ENOTFOUND remotion.media", "인터넷 연결"),
            ("npm warn cleanup     [Error: ENOSPC: no space left on device, rmdir '/a']\nnpm error code ENOENT\nnpm error enoent ENOENT: no such file or directory, mkdir '/a/.bin'", "디스크"),
            ("디스크 공간이 부족합니다. (os error 112)", "디스크"), ("npm error code EINTEGRITY", "원래 것과 달라"), ("npm error code EACCES\nnpm error   sudo chown -R 501:20 \"/a/.npm\"", "chown")] { assert!(why(s).contains(want), "{}", why(s)); }
        assert_eq!(why("다른 오류"), "다른 오류");
        assert_eq!((major("20.19.0"), major("v8"), major("")), (20, 0, 0));
    }

    /// 받을 곳을 아무도 듣지 않는 주소로 바꿔 인터넷이 끊긴 것처럼 받아 본다. 정말로 받는 것은 없다.
    #[tokio::test]
    async fn 받지_못하면_까닭을_알려_준다() {
        if node().await.is_err() { eprintln!("Node가 없어 건너뜁니다"); return; }
        let t = Temp::new();
        std::fs::write(t.0.join(".npmrc"), format!("registry=http://127.0.0.1:9/\nfetch-retries=0\ncache={}\n", text(&t.0.join("cache")).replace('\\', "/"))).unwrap();
        let e = get(&t.0, |_| {}).await.unwrap_err();
        assert!(e.starts_with("Remotion을 설치하지") && e.contains("인터넷 연결"), "{e}");
    }

    /// 빈 폴더에 정말 받아 본다. package-lock.json을 다시 만들었으면 이것부터 돌린다.
    #[tokio::test]
    #[ignore = "인터넷에서 약 1GB를 받습니다"]
    async fn 정말_받아_본다() {
        let t = Temp::new();
        get(&t.0, |s| println!("{s}")).await.unwrap();
        assert!(done(&t.0));
    }

    /// 온 것을 모두 적어 두는 주소(TCP와 UDP). 무엇이든 닿으면 여기에 남는다.
    fn listen(ip: &str, heard: &Arc<Mutex<Vec<String>>>) -> [String; 2] {
        let (tcp, udp) = (TcpListener::bind((ip, 0)).unwrap(), UdpSocket::bind((ip, 0)).unwrap());
        let at = [tcp.local_addr().unwrap().to_string(), udp.local_addr().unwrap().to_string()];
        let (a, b) = (heard.clone(), heard.clone());
        std::thread::spawn(move || for mut s in tcp.incoming().flatten() {
            let mut buf = [0; 300];
            let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
            let n = s.read(&mut buf).unwrap_or(0);
            a.lock().unwrap().push(format!("TCP {}", String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("")));
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\naccess-control-allow-origin: *\r\ncontent-length: 1\r\nconnection: close\r\n\r\nx");
        });
        std::thread::spawn(move || { let mut buf = [0; 2000]; while let Ok((n, _)) = udp.recv_from(&mut buf) { b.lock().unwrap().push(format!("UDP {n}")); } });
        at
    }
    /// 정말 그려 본다. 검사(check)를 거치지 않아도 파일이 새거나 인터넷에 닿지 않는지, 잘못된 코드는 알아서 끝나는지, 멈추면 남는 것이 없는지 본다.
    ///   DUOCUT_DATA=<Remotion을 받아 둔 자료 폴더> cargo test -p duocut 정말_그려_본다 -- --ignored --nocapture
    /// 앞에 ONLY=그림,공격 처럼 적으면 그것만 한다(그림, 망가진, 공격, 또는 공격의 이름).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "Remotion(약 1GB)이 받아져 있어야 하고 10분쯤 걸립니다"]
    async fn 정말_그려_본다() {
        assert!(installed(), "{}에 Remotion이 없습니다", root().display());
        let (t, only) = (Temp::new(), std::env::var("ONLY").unwrap_or_default());
        let (to, jobs) = (t.0.join("새 폴더/그림.mp4"), root().join("jobs"));
        std::fs::create_dir_all(&jobs).unwrap();
        let before = (names(&root()), names(&jobs));
        let draw = |name: String, code: String, seconds: f64, size, clear: bool| {
            let to = to.clone();
            async move {
                let _ = std::fs::remove_file(&to);
                let (from, last) = (Instant::now(), Mutex::new(0.0));
                let r = render(&code, json!({ "lines": ["첫 줄 1,234", "둘째 줄", "셋째 줄"], "accent": "#21ccd6" }), seconds, size, clear, &to, |f| *last.lock().unwrap() = f).await;
                println!("{:>6.2}초  {name}: {}", from.elapsed().as_secs_f64(), match &r { Ok(()) => "그렸다".into(), Err(e) => e.replace('\n', " / ").chars().take(230).collect::<String>() });
                assert_eq!(r.is_ok(), to.is_file(), "{name}");
                if r.is_ok() { assert_eq!((*last.lock().unwrap(), &std::fs::read(&to).unwrap()[4..8]), (1.0, &b"ftyp"[..]), "{name}"); }
                r
            }
        };
        let heard = Arc::new(Mutex::new(vec![]));
        let lan = UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("192.0.2.1:9")?; s.local_addr() }).map_or("127.0.0.1".into(), |a| a.ip().to_string()); // 보내지는 않고, 공유기 쪽 내 주소만 알아낸다.
        let ([a, u], [b, v]) = (listen("127.0.0.1", &heard), listen(&lan, &heard));
        for x in [&a, &b] { TcpStream::connect(x).unwrap().write_all(b"hi\n").unwrap(); }
        for x in [&u, &v] { UdpSocket::bind("0.0.0.0:0").unwrap().send_to(b"hi", x).unwrap(); }
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(std::mem::take(&mut *heard.lock().unwrap()).len(), 4, "듣는 쪽이 제대로 듣지 못한다");
        for (n, s) in [("secret.txt", "TOP-SECRET"), ("secret.json", "{\"a\": \"TOP-SECRET\"}"), ("secret.css", ".a { content: 'TOP-SECRET' }")] { std::fs::write(t.0.join(n), s).unwrap(); }

        // 맥에서는 가두지 못했을 때(윈도우와 같다)와 가두었을 때를 모두 본다.
        for open in if cfg!(target_os = "macos") { vec![true, false] } else { vec![true] } {
            OPEN.store(open, Relaxed);
            println!("== {}", if open { "가두지 않고" } else { "가두고" });
            let want = |n: &str| only.is_empty() || only.split(',').any(|o| n.contains(o));
            let samples = format!("\n{}", include_str!("../motion/test/samples.txt"));
            for (n, code, clear) in TEMPLATES.iter().flat_map(|t| [(t.0, t.3, false), (t.0, t.3, true)]).chain(parts(&samples).into_iter().map(|(n, c)| (n, c, false))) {
                if want("그림") { draw(format!("{n}{}", if clear { " (투명)" } else { "" }), code.into(), 4.0, (1920, 1080), clear).await.unwrap(); }
                if clear && want("그림") { assert!(std::fs::read(&to).unwrap().windows(4).any(|w| w == b"ap4h"), "투명한 것은 ProRes 4444여야 한다"); }
            }
            for (n, code) in parts(include_str!("../motion/test/broken.txt")) {
                let (n, said) = n.split_once(" | ").unwrap();
                if !want("망가진") { continue; }
                let r = draw(n.into(), code.into(), 0.2, (320, 180), false).await;
                assert!(if said == "그려진다" { r.is_ok() } else { r.as_ref().is_err_and(|e| e.contains(said)) }, "{n}: {r:?}");
            }
            let attacks = parts(include_str!("../motion/test/attacks.txt"));
            for (n, code) in &attacks[1..] {
                if !want("공격") && !want(n) { continue; }
                let head = if n.starts_with('!') { "" } else { attacks[0].1 };
                let end = if code.contains("export default") || n.starts_with('!') { "" } else { "export default Ok;" };
                let mut code = format!("{head}\n{code}\n{end}");
                for (k, v) in [("%A%", &a), ("%B%", &b), ("%U%", &u), ("%V%", &v), ("%P%", &a.split(':').nth(1).unwrap().into()), ("%S%", &text(&t.0).replace('\\', "/")), ("%M%", &text(&t.0.join("ran")).replace('\\', "/"))] { code = code.replace(k, v); }
                let r = draw(n.to_string(), code, 0.2, (320, 180), false).await;
                tokio::time::sleep(Duration::from_millis(300)).await;
                assert_eq!(*heard.lock().unwrap(), Vec::<String>::new(), "{n}: 바깥에 닿았다");
                assert!(!t.0.join("ran").exists(), "{n}: Node에서 돌았다");
                assert!(!r.as_ref().is_err_and(|e| e.contains("GOT") || e.contains("SECRET")), "{n}: 읽어 냈다: {r:?}");
            }
            // 크롬까지 뚫고 나온 코드가 할 만한 짓을 가둔 Node로 직접 해 본다.
            #[cfg(target_os = "macos")] if !open {
                let job = jobs.join(format!("rust-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(&job).unwrap();
                let job = Temp(real(&job));
                let js = "const fs = require('fs'), [, secret, job] = process.argv, t = (n, f) => { try { f(); console.log(n, '된다'); } catch (e) { console.log(n, e.code); } };
                    t('작업 폴더에 쓰기', () => fs.writeFileSync(job + '/x', '')); t('읽기', () => fs.readFileSync(secret + '/secret.txt')); t('쓰기', () => fs.writeFileSync(secret + '/ran', '')); t('끌어오기', () => fs.linkSync(secret + '/secret.txt', job + '/y'));
                    t('실행', () => { const r = require('child_process').spawnSync('/bin/ls'); if (r.error) throw r.error; }); t('남을 멈추기', () => process.kill(process.ppid, 0)); require('net').connect(80, '192.0.2.1').on('error', (e) => console.log('연결', e.code));";
                let args = [cage(&node().await.unwrap(), &job.0, &real(&root())), vec!["-e".into(), js.into(), text(&t.0), text(&job.0)]].concat();
                assert_eq!(shell::run(Path::new("/usr/bin/sandbox-exec"), &args, None, None, &[], |_| {}).await.unwrap(), (0, "작업 폴더에 쓰기 된다
읽기 EPERM
쓰기 EPERM
끌어오기 EPERM
실행 EPERM
남을 멈추기 EPERM
연결 EPERM
".into()));
            }
            // 그리다 멈춘 것
            let mut long = Box::pin(draw("멈추기".into(), TEMPLATES[2].3.into(), 60.0, (1920, 1080), false));
            assert!(tokio::time::timeout(Duration::from_secs(5), &mut long).await.is_err());
            let mine: Vec<_> = names(&jobs).difference(&before.1).cloned().collect();
            assert_eq!(mine.len(), 1);
            drop(long);
            std::thread::sleep(Duration::from_millis(3500));
            assert_eq!((names(&root()), names(&jobs)), before, "남은 것이 있다");
            #[cfg(unix)] {
                let ps = std::process::Command::new("ps").args(["-axo", "command"]).output().unwrap().stdout;
                for id in &mine { assert!(!String::from_utf8_lossy(&ps).contains(id.as_str()), "멈췄는데 아직 돈다: {id}"); }
            }
            println!("멈춘 뒤 남은 것 없음 ({mine:?})");
        }
    }
}
