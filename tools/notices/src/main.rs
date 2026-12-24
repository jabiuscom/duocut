//! 앱에 함께 들어가는 남의 코드의 라이선스 글을 한 파일로 모은다. 앱을 나눠 줄 때 이 글을 같이 주어야 한다.
//!   cargo run -p duocut-notices -- <대상> <만들 파일>      예) aarch64-apple-darwin build/THIRD-PARTY-NOTICES.txt
//! 라이선스를 알 수 없거나 허용 목록에 없는 부품이 하나라도 있으면 파일을 만들지 않고 실패한다.
use serde_json::Value;
use std::{collections::BTreeSet, path::{Path, PathBuf}, process::Command};

/// 고지 글을 함께 싣는 것만으로 앱에 넣어 나눌 수 있는 라이선스. 여기에 없는 것은 조건을 읽어 보고 더한다.
/// MPL-2.0은 고치지 않은 원본이 어디 있는지 알리면 되고, IJG는 정해진 문장을 실으면 된다(아래 special).
const ALLOWED: &[&str] = &["MIT", "MIT-0", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0", "Unlicense", "CC0-1.0", "0BSD", "BSL-1.0", "MPL-2.0", "IJG"];
/// 라이선스 파일에는 없고 소스 맨 앞의 주석에만 적혀 있는 고지. 실행 파일을 나눌 때도 함께 실어야 한다. (부품, 소스)
const INSIDE: &[(&str, &str)] = &[("color_quant", "src/lib.rs"), ("futures-channel", "src/mpsc/queue.rs"), ("image", "src/codecs/jpeg/transform.rs"), ("jpeg-encoder", "src/fdct.rs")];
/// 라이선스 글 없이 올라왔고, 부품 정보의 이름이 원본 저장소의 저작권 줄과 다른 것. (부품, 저작권 줄의 이름)
const OWNERS: &[(&str, &str)] = &[("alloc-stdlib", "2016 Dropbox, Inc."), ("webview2-com", "2021 Bill Avery"), ("webview2-com-sys", "2021 Bill Avery")];
const LINE: &str = "--------------------------------------------------------------------------------";

struct Part { name: String, version: String, license: String, authors: String, repo: String, dir: PathBuf }
/// 같은 글을 쓰는 부품끼리 묶은 것.
struct Text { key: String, text: String, users: Vec<String> }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [target, out] = args.as_slice() else { stop("쓰는 법: cargo run -p duocut-notices -- <대상> <만들 파일>") };
    match make(target).and_then(|(text, parts, texts)| std::fs::write(out, &text).map(|_| (text.len(), parts, texts)).map_err(|e| format!("{out}에 쓰지 못했습니다: {e}"))) {
        Ok((size, parts, texts)) => println!("라이선스 글을 모았습니다: 부품 {parts}개, 글 {texts}가지, {}KB → {out}", size / 1024),
        Err(e) => stop(&e),
    }
}
fn stop(why: &str) -> ! { eprintln!("{why}"); std::process::exit(1) }

fn make(target: &str) -> Result<(String, usize, usize), String> {
    let parts = parts(target)?;
    let wrong: Vec<String> = parts.iter().filter(|p| !usable(&p.license, &|x| ALLOWED.contains(&x))).map(|p| format!("  {} {}: {}", p.name, p.version, if p.license.is_empty() { "라이선스가 적혀 있지 않음" } else { &p.license })).collect();
    if !wrong.is_empty() { return Err(format!("앱에 넣어도 되는지 알 수 없는 부품이 있습니다. 라이선스를 확인한 뒤 tools/notices의 ALLOWED에 더하거나 부품을 빼 주세요.\n{}", wrong.join("\n"))); }
    let (mut texts, mut marked) = (vec![], vec![]);
    for p in &parts {
        let mut found = vec![];
        files(&p.dir, "", &mut found).map_err(|e| format!("{} 폴더를 읽지 못했습니다: {e}", p.dir.display()))?;
        if !found.iter().any(|(f, _)| is_license(f)) { marked.push(p.name.clone()); found.push(("표준 글 / standard text".into(), standard(p)?)); }
        for (_, file) in INSIDE.iter().filter(|i| i.0 == p.name) {
            let text = std::fs::read_to_string(p.dir.join(file)).ok().and_then(|s| comment(&s));
            found.push((file.to_string(), text.ok_or(format!("{} {}의 {file} 맨 앞에 있던 저작권 고지가 없습니다. 소스를 확인한 뒤 tools/notices의 INSIDE를 고쳐 주세요.", p.name, p.version))?));
        }
        for (file, text) in found { add(&mut texts, format!("{} {} ({file})", p.name, p.version), text); }
    }
    let rust = rust()?;
    for (user, text) in rust.1 { add(&mut texts, user, text); }
    Ok((page(target, &parts, &marked, &rust.0, &texts), parts.len(), texts.len()))
}

/// 실행 파일에 실제로 들어가는 부품만 고른다. 빌드할 때만 쓰는 것과 매크로는 들어가지 않는다.
/// 목록은 cargo tree가 정확하고(metadata에는 쓰지 않는 것도 섞인다), 폴더와 만든 사람은 metadata에만 있다.
fn parts(target: &str) -> Result<Vec<Part>, String> {
    let tree = cargo(&["tree", "--locked", "-p", "duocut", "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none", "-f", "{p}"])?;
    let meta: Value = serde_json::from_str(&cargo(&["metadata", "--locked", "--format-version", "1", "--filter-platform", target])?).map_err(|e| e.to_string())?;
    let (all, own) = (meta["packages"].as_array().ok_or("부품 목록을 읽지 못했습니다")?, meta["workspace_members"].as_array().ok_or("부품 목록을 읽지 못했습니다")?);
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = vec![];
    for (name, version) in names(&tree) {
        let p = all.iter().find(|p| p["name"] == name.as_str() && p["version"] == version.as_str()).ok_or(format!("{name} {version}의 정보를 찾지 못했습니다"))?;
        if own.contains(&p["id"]) { continue; }
        // 만든 사람의 메일 주소는 옮겨 적지 않는다.
        let authors: Vec<&str> = p["authors"].as_array().into_iter().flatten().filter_map(|a| a.as_str()?.split('<').next()).map(str::trim).filter(|a| !a.is_empty()).collect();
        out.push(Part { license: text(&p["license"]), authors: authors.join(", "), repo: text(&p["repository"]), dir: Path::new(&text(&p["manifest_path"])).parent().unwrap_or(Path::new("")).into(), name, version });
    }
    if out.is_empty() { return Err(format!("{target}에 들어가는 부품을 찾지 못했습니다")); }
    Ok(out)
}
fn cargo(args: &[&str]) -> Result<String, String> {
    let program = std::env::var("CARGO").unwrap_or("cargo".into());
    // 이미 받아 둔 것만으로 먼저 해 본다(인터넷이 없어도 된다). 모자라면 그때 cargo가 받게 한다.
    run(&program, &[args, &["--offline"]].concat()).or_else(|_| run(&program, args))
}
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program).args(args).current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).output().map_err(|e| format!("{program}을(를) 실행하지 못했습니다: {e}"))?;
    if !out.status.success() { return Err(format!("{program} {}이(가) 실패했습니다.\n{}", args[0], String::from_utf8_lossy(&out.stderr))); }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
/// "이름 v1.2.3 (경로)" 줄들 → (이름, 판). 같은 부품은 여러 번 나온다.
fn names(tree: &str) -> BTreeSet<(String, String)> {
    tree.lines().filter_map(|l| { let mut w = l.split_whitespace(); Some((w.next()?.to_string(), w.next()?.strip_prefix('v')?.to_string())) }).collect()
}

/// 라이선스 표기를 읽어, `ok`인 라이선스만으로 쓸 수 있는지 본다. OR(옛 표기는 /)는 하나만, AND는 모두 맞아야 한다. 읽을 수 없는 표기는 쓸 수 없는 것으로 친다.
fn usable(expr: &str, ok: &dyn Fn(&str) -> bool) -> bool {
    let text = expr.replace('(', " ( ").replace(')', " ) ").replace('/', " OR ");
    let (words, mut at) = (text.split_whitespace().collect::<Vec<_>>(), 0);
    either(&words, &mut at, ok) == Some(true) && at == words.len()
}
fn either(w: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut r = both(w, at, ok)?;
    while w.get(*at) == Some(&"OR") { *at += 1; r |= both(w, at, ok)?; }
    Some(r)
}
fn both(w: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let mut r = one(w, at, ok)?;
    while w.get(*at) == Some(&"AND") { *at += 1; r &= one(w, at, ok)?; }
    Some(r)
}
fn one(w: &[&str], at: &mut usize, ok: &dyn Fn(&str) -> bool) -> Option<bool> {
    let word = *w.get(*at)?;
    *at += 1;
    if word == "(" { let r = either(w, at, ok)?; *at += 1; return (w.get(*at - 1) == Some(&")")).then_some(r); }
    if matches!(word, ")" | "OR" | "AND" | "WITH") { return None; }
    if w.get(*at) != Some(&"WITH") { return Some(ok(word)); }
    *at += 2;
    Some(ok(&format!("{word} WITH {}", w.get(*at - 1)?)))
}

/// 부품 폴더에서 라이선스 글을 모은다. 부품이 또 다른 곳에서 가져온 코드의 글은 안쪽 폴더에 들어 있다.
fn files(dir: &Path, inside: &str, out: &mut Vec<(String, String)>) -> std::io::Result<()> {
    let mut list = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    list.sort_by_key(|e| e.file_name());
    for e in list {
        let name = format!("{inside}{}", e.file_name().to_string_lossy());
        if e.path().is_dir() { files(&e.path(), &format!("{name}/"), out)?; }
        else if is_notice(&name) { out.push((name, String::from_utf8_lossy(&std::fs::read(e.path())?).into_owned())); }
    }
    Ok(())
}
fn starts(path: &str, words: &[&str]) -> bool { let name = path.rsplit('/').next().unwrap_or("").to_lowercase(); !name.ends_with(".rs") && words.iter().any(|w| name.starts_with(w)) }
fn is_notice(path: &str) -> bool { starts(path, &["license", "licence", "unlicense", "copying", "copyright", "notice", "third"]) }
/// 부품 자신의 라이선스 글인가(안쪽 폴더의 것은 남의 코드의 글이다).
fn is_license(path: &str) -> bool { !path.contains('/') && starts(path, &["license", "licence", "unlicense", "copying"]) }
/// 소스 맨 앞의 주석(/* … */)에 적힌 고지. 줄마다 붙은 별표는 뗀다.
fn comment(source: &str) -> Option<String> {
    let text = source.trim_start().strip_prefix("/*")?.split_once("*/")?.0;
    let text = text.lines().map(|l| l.strip_prefix(" * ").or(l.strip_prefix(" *")).unwrap_or(l)).collect::<Vec<_>>().join("\n");
    text.to_lowercase().contains("copyright (c)").then(|| text.trim().into())
}
/// 라이선스 글을 함께 싣지 않은 부품에는, 부품 정보에 적힌 라이선스의 표준 글을 만든 사람 이름과 함께 채운다.
fn standard(p: &Part) -> Result<String, String> {
    let who = if let Some((_, owner)) = OWNERS.iter().find(|o| o.0 == p.name) { owner.to_string() } else if p.authors.is_empty() { format!("the contributors of {}", if p.repo.is_empty() { &p.name } else { &p.repo }) } else { p.authors.clone() };
    let known = [("MIT", include_str!("texts/mit.txt")), ("BSD-3-Clause", include_str!("texts/bsd-3-clause.txt"))];
    let (_, text) = known.iter().find(|(id, _)| usable(&p.license, &|x| x == *id)).ok_or(format!("{} {}에는 라이선스 글이 없고, {}의 표준 글도 준비되어 있지 않습니다. tools/notices/src/texts에 더해 주세요.", p.name, p.version, p.license))?;
    Ok(format!("Copyright (c) {who}\n\n{text}"))
}
/// 줄바꿈이나 들여쓰기만 다른 글은 같은 글로 본다.
fn add(texts: &mut Vec<Text>, user: String, text: String) {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let key = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match texts.iter_mut().find(|t| t.key == key) {
        Some(t) => t.users.push(user),
        None => texts.push(Text { key, text: text.trim_start_matches('\n').trim_end().into(), users: vec![user] }),
    }
}

/// Rust에 딸려 오는 표준 라이브러리도 앱에 들어간다. 그 고지는 Rust를 설치한 폴더에 HTML로 들어 있다. (앞부분 글, 부품별 글)
fn rust() -> Result<(String, Vec<(String, String)>), String> {
    let path = Path::new(run("rustc", &["--print", "sysroot"])?.trim()).join("share/doc/rust/COPYRIGHT-library.html");
    let html = std::fs::read_to_string(&path).map_err(|e| format!("Rust 표준 라이브러리의 고지를 읽지 못했습니다({}): {e}\nRust는 https://rustup.rs 로 설치해 주세요.", path.display()))?;
    let (head, texts) = library(&html).ok_or("Rust 표준 라이브러리 고지의 모양이 달라졌습니다. tools/notices의 library()를 고쳐 주세요.")?;
    let own = Part { name: "Rust 표준 라이브러리 / Rust standard library".into(), version: String::new(), license: "MIT OR Apache-2.0".into(), authors: "The Rust Project Developers (see https://thanks.rust-lang.org)".into(), repo: String::new(), dir: PathBuf::new() };
    // Rust가 주는 고지에 이 부품의 글이 빠져 있다. 글은 rust-toolchain.toml에 적힌 판의 library/compiler-builtins/LICENSE.txt다.
    let built = ("Rust 표준 라이브러리의 compiler-builtins (LICENSE.txt)".to_string(), include_str!("texts/compiler-builtins.txt").to_string());
    Ok((head, [vec![(own.name.clone(), standard(&own)?), built], texts].concat()))
}
fn library(html: &str) -> Option<(String, Vec<(String, String)>)> {
    let (head, rest) = html.split_once("<h2 id=\"in-tree-files\">")?.1.split_once("<h2 id=\"out-of-tree-dependencies\">")?;
    let (mut lines, mut texts) = (vec![], vec![]);
    for part in rest.split("<h3>").skip(1) {
        let (name, body) = part.split_once("</h3>")?;
        let name = name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        lines.push(format!("{name}: {} ({})", plain(body.split_once("<b>License:</b>")?.1.split_once("</p>")?.0), plain(body.split_once("<b>URL:</b>")?.1.split_once("</p>")?.0)));
        for file in body.split("<summary>").skip(1) {
            let (title, text) = file.split_once("</summary>")?;
            texts.push((format!("Rust 표준 라이브러리의 {name} ({})", plain(title)), entities(text.split_once("<pre>")?.1.split_once("</pre>")?.0)));
        }
    }
    (!texts.is_empty()).then(|| (format!("{}\n\n{}", plain(head.split_once("</h2>").map_or(head, |h| h.1)), lines.join("\n")), texts))
}
/// HTML에서 글만 남긴다.
fn plain(html: &str) -> String {
    let text: String = html.split('<').enumerate().map(|(i, s)| if i == 0 { s } else { s.split_once('>').map_or("", |s| s.1) }).collect();
    entities(&text).lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}
fn entities(s: &str) -> String { [("&#34;", "\""), ("&#39;", "'"), ("&#60;", "<"), ("&#62;", ">"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&#38;", "&"), ("&amp;", "&")].iter().fold(s.to_string(), |s, (from, to)| s.replace(from, to)) }

fn page(target: &str, parts: &[Part], marked: &[String], rust: &str, texts: &[Text]) -> String {
    let mut o = format!("DuoCut에 들어 있는 다른 사람의 코드와 라이선스\nThird-party software in DuoCut\n\n\
        DuoCut에는 아래에 적은 공개 코드가 함께 들어 있습니다. 각 코드의 권리는 만든 분들에게 있고, 이 글에 실은 라이선스에 따라 나눕니다.\n\
        DuoCut contains the open-source software listed below. Each component belongs to its authors and is distributed under the licences reproduced in this file.\n\n\
        대상 / Target: {target}\n\n\nDuoCut의 라이선스 / Licence of DuoCut itself\n{LINE}\n\n{}\n\n\n1. 따로 알리는 것 / Special notices\n{LINE}\n", include_str!("../../../LICENSE").trim());
    o += &special(parts);
    o += &format!("\n[Rust 표준 라이브러리 / Rust standard library]\nRust로 만든 모든 프로그램에 들어갑니다. 쓰지 않는 부분의 고지도 함께 실었습니다.\nPart of every program written in Rust. Notices of unused parts are included as well.\n\n{rust}\n");
    o += &format!("\n\n2. 들어 있는 코드 / Components\n{LINE}\n이름 / name, 판 / version, 라이선스 / licence, 주소 / repository\n");
    if !marked.is_empty() { o += "* 라이선스 글을 함께 싣지 않은 코드입니다. 그 코드의 정보에 적힌 라이선스의 표준 글을 대신 실었습니다.\n* This component ships without a licence file; the standard text of the licence named in its metadata is reproduced instead.\n"; }
    let rows: Vec<[String; 4]> = parts.iter().map(|p| [format!("{}{}", p.name, if marked.contains(&p.name) { " *" } else { "" }), p.version.clone(), p.license.clone(), p.repo.clone()]).collect();
    let wide = |i: usize| rows.iter().map(|r| r[i].len()).max().unwrap_or(0);
    let (a, b, c) = (wide(0), wide(1), wide(2).min(40)); // 라이선스가 유난히 긴 한 줄 때문에 표 전체가 넓어지지 않게 한다
    o.push('\n');
    for [name, version, license, repo] in &rows { o += format!("{name:a$}  {version:b$}  {license:c$}  {repo}").trim_end(); o.push('\n'); }
    o += "\n\n3. 라이선스 글 / Licence texts\n";
    for t in texts { o += &format!("{LINE}\n{}\n{LINE}\n\n{}\n\n\n", wrap(&t.users), t.text); }
    o
}
/// 정해진 문장이나 원본 주소를 따로 알려야 하는 것들.
fn special(parts: &[Part]) -> String {
    let mut o = String::new();
    for p in parts {
        let needs = |id: &str| !usable(&p.license, &|x| x != id && ALLOWED.contains(&x));
        // image의 라이선스 표기에는 없지만 그 안의 JPEG 코드도 IJG의 것을 옮긴 것이다. 조건 전체는 3번에 실린다(INSIDE).
        if needs("IJG") || p.name == "image" { o += &format!("\n[{} {}]\nThis software is based in part on the work of the Independent JPEG Group.\n", p.name, p.version); }
        if needs("MPL-2.0") { o += &format!("\n[{} {}]\nMozilla Public License 2.0에 따라 나누는 코드이며, 고치지 않고 그대로 썼습니다. 원본은 아래 주소에서 받을 수 있습니다.\nDistributed under the Mozilla Public License 2.0 and used unmodified. The source code form is available at:\n  https://crates.io/crates/{}/{}\n  {}\n", p.name, p.version, p.name, p.version, p.repo); }
        // 두 부품의 소스 일부는 Deno에서 가져온 것이라고 소스 맨 앞에 적혀 있다. 라이선스 파일에는 그 말이 없다.
        if ["tauri", "tauri-plugin-fs"].contains(&p.name.as_str()) { o += &format!("\n[{} {}]\nCopyright 2018-2023 the Deno authors. All rights reserved. MIT license.\n\n{}", p.name, p.version, include_str!("texts/mit.txt")); }
        // 소스 파일 하나의 맨 앞에만 이름이 적혀 있는 분들이다. 조건은 3번에 실린 그 부품의 라이선스 글과 같다.
        for (name, line) in [("rustls-webpki", "Copyright 2022 Rafael Fernández López. (src/subject_name/mod.rs)\nCopyright 2023 Daniel McCarney. (src/crl/mod.rs)"), ("brotli-decompressor", "Copyright 2013 Google Inc. All Rights Reserved. (src/context.rs)")] {
            if p.name == name { o += &format!("\n[{} {}]\n{line}\n", p.name, p.version); }
        }
        // 윈도우에서 화면을 그리는 WebView2를 찾아 주는 마이크로소프트의 코드가 이 부품에 섞여 앱에 들어가는데, 부품에는 그 글이 없다.
        if p.name == "webview2-com-sys" { o += &format!("\n[Microsoft Edge WebView2 Loader ({} {})]\n글의 출처 / Text taken from: https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47/License\n\n{}", p.name, p.version, include_str!("texts/webview2.txt")); }
    }
    o
}
fn wrap(users: &[String]) -> String {
    let (mut o, mut width) = (String::new(), 0);
    for (i, u) in users.iter().enumerate() {
        if i > 0 { o.push(','); if width + u.chars().count() > 110 { o.push('\n'); width = 0; } else { o.push(' '); } }
        o += u;
        width += u.chars().count() + 2;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn part(name: &str, license: &str, authors: &str) -> Part { Part { name: name.into(), version: "1.0.0".into(), license: license.into(), authors: authors.into(), repo: "https://example.com/a".into(), dir: PathBuf::new() } }
    fn allowed(e: &str) -> bool { usable(e, &|x| ALLOWED.contains(&x)) }

    #[test]
    fn 라이선스_표기를_읽는다() {
        for ok in ["MIT", "MIT OR Apache-2.0", "MIT/Apache-2.0", "Apache-2.0 / MIT", "(MIT OR Apache-2.0) AND IJG", "GPL-3.0-only OR MIT", "Apache-2.0 WITH LLVM-exception OR GPL-2.0-only", "MIT OR GPL-2.0-only AND ISC"] { assert!(allowed(ok), "{ok}"); }
        for no in ["", "GPL-3.0-only", "MIT AND GPL-3.0-only", "(MIT OR GPL-3.0-only) AND LGPL-2.1-only", "GPL-2.0-only WITH LLVM-exception", "MIT OR", "(MIT", "MIT)", "MIT Apache-2.0", "OR", "WITH", "MIT WITH", "()"] { assert!(!allowed(no), "{no}"); }
    }
    #[test]
    fn 부품_목록을_읽는다() {
        let got = names("duocut v0.1.0 (/x/app)\nserde v1.0.2\nserde v1.0.2 (*)\n\ntoml v1.2.3+spec-1.1.0\n");
        assert_eq!(got.into_iter().collect::<Vec<_>>(), [("duocut", "0.1.0"), ("serde", "1.0.2"), ("toml", "1.2.3+spec-1.1.0")].map(|(a, b)| (a.to_string(), b.to_string())));
    }
    #[test]
    fn 라이선스_파일을_알아본다() {
        for yes in ["LICENSE", "license-mit", "LICENSE.spdx", "COPYING", "UNLICENSE", "a/b/LICENSE-UNICODE", "THIRD_PARTY", "NOTICE.md"] { assert!(is_notice(yes), "{yes}"); }
        for no in ["src/notices.rs", "src/copying.rs", "README.md", "licenses/readme.md"] { assert!(!is_notice(no), "{no}"); }
        assert!(is_license("LICENSE-APACHE") && !is_license("vendor/LICENSE") && !is_license("COPYRIGHT"));
    }
    #[test]
    fn 소스에만_적힌_고지를_읽는다() {
        assert_eq!(comment("/* Copyright (c) 2010 Kim.\n * All rights reserved.\n *\n *    1. Keep this.\n */\n\nfn a() {} /* b */").unwrap(), "Copyright (c) 2010 Kim.\nAll rights reserved.\n\n   1. Keep this.");
        assert_eq!(comment("\n/*\nBy Lee\n\n    Copyright (C) 1994 Lee\n*/").unwrap(), "By Lee\n\n    Copyright (C) 1994 Lee");
        for none in ["", "//! Copyright (c) Kim", "/* 끝나지 않는 Copyright (c)", "/* 다른 말 */ fn a() {} // Copyright (c) Kim"] { assert_eq!(comment(none), None, "{none}"); }
    }
    #[test]
    fn 글이_없으면_표준_글을_채우고_모르면_멈춘다() {
        assert!(standard(&part("a", "Zlib OR Apache-2.0 OR MIT", "Kim, Lee")).unwrap().starts_with("Copyright (c) Kim, Lee\n\nPermission is hereby granted"));
        assert!(standard(&part("b", "BSD-3-Clause", "")).unwrap().starts_with("Copyright (c) the contributors of https://example.com/a\n\nRedistribution"));
        assert!(standard(&part("c", "MIT AND ISC", "")).unwrap_err().contains("c 1.0.0"));
        assert!(standard(&part("alloc-stdlib", "BSD-3-Clause", "Kim")).unwrap().starts_with("Copyright (c) 2016 Dropbox, Inc.\n"));
    }
    #[test]
    fn 줄바꿈만_다른_글은_묶는다() {
        let mut t = vec![];
        for (u, s) in [("a", "\u{feff}\r\n  Hello\r\n  world\r\n"), ("b", "Hello world"), ("c", "Hello there")] { add(&mut t, u.into(), s.into()); }
        assert_eq!(t.iter().map(|t| (t.users.join("+"), t.text.as_str())).collect::<Vec<_>>(), [("a+b".to_string(), "  Hello\n  world"), ("c".to_string(), "Hello there")]);
    }
    #[test]
    fn 표준_라이브러리_고지를_읽는다() {
        let html = "<h2 id=\"in-tree-files\">In-tree</h2>\n<div style=\"x\"><p>\n<b>License:</b> MIT</p></div>\n<h2 id=\"out-of-tree-dependencies\">Out</h2>\n<h3>\u{1f4e6} cc-1.2.0</h3><p><b>URL:</b> <a href=\"https://e.x/cc\">https://e.x/cc</a></p><p><b>Authors:</b> A &#60;a@b&#62;</p><p><b>License:</b> MIT OR Apache-2.0</p><details><summary><code>LICENSE-MIT</code></summary><pre>\n&#34;Text&#34; &amp;lt; end\n</pre></details>";
        let (head, texts) = library(html).unwrap();
        assert_eq!(head, "License: MIT\n\ncc-1.2.0: MIT OR Apache-2.0 (https://e.x/cc)");
        assert_eq!(texts, [("Rust 표준 라이브러리의 cc-1.2.0 (LICENSE-MIT)".to_string(), "\n\"Text\" &lt; end\n".to_string())]);
        assert!(library("<html>다른 모양</html>").is_none());
    }
    #[test]
    fn 따로_알릴_것을_빠뜨리지_않는다() {
        let s = special(&[part("jpeg-encoder", "(MIT OR Apache-2.0) AND IJG", ""), part("option-ext", "MPL-2.0", ""), part("webview2-com-sys", "MIT", ""), part("image", "MIT OR Apache-2.0", ""), part("free", "MIT OR MPL-2.0", ""), part("tauri", "MIT", "")]);
        assert!(s.matches("based in part on the work of the Independent JPEG Group").count() == 2 && s.contains("https://crates.io/crates/option-ext/1.0.0") && s.contains("Copyright (C) Microsoft Corporation") && s.contains("the Deno authors") && !s.contains("[free"));
    }
}
