//! mp4와 mov에서 윈도우가 잘못 알려 주는 것을 직접 읽는다(windows.rs).
//! - 트랙마다 적힌 "언제 시작하고, 앞을 얼마나 건너뛰는지". 옛 윈도우는 이 값을 거꾸로 쓴다.
//! - 앞을 잘라 냈지만 파일에는 남아 있는 장면들의 시간. 새 윈도우는 이 값을 뭉뚱그려 적는다.
//! - 조각으로 저장된 파일(OBS의 Fragmented MP4 등)의 길이. 윈도우는 0이라고 한다.
//!
//! 이 파일들은 "크기(4바이트) + 이름(4글자) + 내용"인 상자가 상자 안에 든 모양이다. 영상이 담긴 큰 상자는 건너뛰고 필요한 상자만 읽는다.
use std::{fs::File, io::{Read, Seek, SeekFrom}};

/// 트랙 하나의 앞부분. wait: 이만큼 기다렸다가 시작한다. skip: 담긴 것의 앞을 이만큼 건너뛴다. 둘 다 초.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edit { pub wait: f64, pub skip: f64 }

/// mp4나 mov인지. 이 파일들은 정해진 이름의 상자로 시작한다.
pub fn boxed(path: &str) -> bool {
    let mut b = [0u8; 8];
    File::open(path).and_then(|mut f| f.read_exact(&mut b)).is_ok() && [b"ftyp", b"moov", b"mdat", b"wide", b"free", b"skip"].iter().any(|k| b[4..] == k[..])
}

/// 파일에 적힌 차례로 (영상 트랙들, 소리 트랙들). 읽지 못한 트랙은 0으로 둔다(고칠 것이 없는 것으로 친다).
/// 조각으로 저장된 파일이면 비어 있다. 그런 파일은 옛 윈도우도 시간을 제대로 읽는다(재어 봤다).
pub fn edits(path: &str) -> (Vec<Edit>, Vec<Edit>) {
    let mut out = (vec![], vec![]);
    let Ok(mut f) = File::open(path) else { return out };
    let end = f.metadata().map_or(0, |m| m.len());
    let Some(moov) = list(&mut f, 0, end).into_iter().find(|b| &b.name == b"moov") else { return out };
    let inside = list(&mut f, moov.from, moov.to);
    if inside.iter().any(|b| &b.name == b"mvex") { return out; }
    let whole = inside.iter().find(|b| &b.name == b"mvhd").map_or(0, |b| scale(&mut f, b));
    for t in inside.iter().filter(|b| &b.name == b"trak") {
        let (mut own, mut kind, mut edit) = (0, [0u8; 4], (0u64, 0i64));
        for b in list(&mut f, t.from, t.to) {
            for c in if [b"edts", b"mdia"].contains(&&b.name) { list(&mut f, b.from, b.to) } else { vec![] } {
                match &c.name {
                    b"elst" => edit = first(&mut f, &c),
                    b"mdhd" => own = scale(&mut f, &c),
                    b"hdlr" => { let _ = read(&mut f, c.from + 8, &mut kind); }
                    _ => {}
                }
            }
        }
        let secs = |n: f64, unit: u32| if unit == 0 { 0.0 } else { n / unit as f64 };
        let e = Edit { wait: secs(edit.0 as f64, whole), skip: secs(edit.1 as f64, own) };
        match &kind { b"vide" => out.0.push(e), b"soun" => out.1.push(e), _ => {} }
    }
    out
}

/// 앞을 잘라 낸 영상의 첫 장면들. 잘라 낸 장면도 파일에는 남아 있고(뒤의 장면을 풀 때 쓴다), 그 앞의 키프레임부터 풀려 나온다.
/// 그 키프레임부터 보이는 차례로 장면마다 진짜 시간(초, 잘라 낸 장면은 0보다 작다)을 늘어놓고, 처음으로 제대로 보이는 장면에서 끝낸다.
/// 다음 키프레임의 시간도 함께 준다(없으면 무한대). 거기서부터 풀면 이 장면들은 나오지 않는다. 잘라 낸 장면이 없으면 None.
pub fn head(path: &str, index: usize) -> Option<(Vec<f64>, f64)> {
    let mut f = File::open(path).ok()?;
    let end = f.metadata().ok()?.len();
    let moov = list(&mut f, 0, end).into_iter().find(|b| &b.name == b"moov")?;
    let track = list(&mut f, moov.from, moov.to).into_iter().filter(|b| &b.name == b"trak").filter_map(|t| {
        let inside = list(&mut f, t.from, t.to);
        let mdia = inside.iter().find(|b| &b.name == b"mdia")?;
        let parts = list(&mut f, mdia.from, mdia.to);
        let mut kind = [0u8; 4];
        read(&mut f, parts.iter().find(|b| &b.name == b"hdlr")?.from + 8, &mut kind).ok()?;
        (&kind == b"vide").then_some((inside, parts))
    }).nth(index)?;
    let within = |f: &mut File, from: &[Box], name: &[u8; 4]| from.iter().find(|b| &b.name == name).map(|b| list(f, b.from, b.to)).unwrap_or_default();
    let skip = within(&mut f, &track.0, b"edts").iter().find(|b| &b.name == b"elst").map(|b| first(&mut f, b))?;
    // 비워 두었다가 시작하는 트랙은 윈도우가 제대로 읽는다(재어 봤다).
    if skip.0 > 0 || skip.1 <= 0 { return None; }
    let (skip, unit) = (skip.1, track.1.iter().find(|b| &b.name == b"mdhd").map(|b| scale(&mut f, b)).filter(|u| *u > 0)? as f64);
    let minf = within(&mut f, &track.1, b"minf");
    let stbl = within(&mut f, &minf, b"stbl");
    // 표 하나: 앞의 8바이트(판, 줄 수) 뒤에 숫자가 이어진다. 앞쪽만 있으면 되니 1MB까지만 읽는다.
    let mut table = |name: &[u8; 4]| { let b = stbl.iter().find(|b| &b.name == name)?; let mut v = vec![0u8; (b.to - b.from).min(1 << 20) as usize]; read(&mut f, b.from, &mut v).ok()?; Some(v) };
    let numbers = |v: &[u8]| v.get(8..).unwrap_or(&[]).chunks_exact(4).map(|c| four(c, 0)).collect::<Vec<_>>();
    // 장면마다: 푸는 시간(간격을 더해 간다)과, 보이는 시간이 거기서 얼마나 떨어졌는지. 둘 다 "몇 장이 이 값"으로 묶여 있다.
    let runs = |v: Vec<u32>| v.chunks_exact(2).flat_map(|c| std::iter::repeat_n(c[1], c[0] as usize)).collect::<Vec<_>>();
    let few = |v: Vec<u32>| { let mut n = 0u64; v.chunks_exact(2).take_while(|c| { let on = n < 1 << 17; n += c[0] as u64; on }).flat_map(|c| [c[0].min(1 << 17), c[1]]).collect::<Vec<_>>() };
    let (steps, shifts, keys) = (runs(few(numbers(&table(b"stts")?))), runs(few(numbers(&table(b"ctts").unwrap_or_default()))), numbers(&table(b"stss")?));
    let mut at = 0i64;
    let shown: Vec<i64> = steps.iter().enumerate().map(|(i, s)| { let t = at + shifts.get(i).map_or(0, |d| *d as i32 as i64); at += *s as i64; t - skip }).collect();
    let keys: Vec<(usize, i64)> = keys.iter().filter_map(|k| { let i = (*k as usize).checked_sub(1)?; Some((i, *shown.get(i)?)) }).collect();
    let from = keys.iter().rposition(|k| k.1 <= 0)?;
    let next = keys.get(from + 1).copied().unwrap_or((shown.len(), i64::MAX));
    let mut group = shown[keys[from].0..next.0].to_vec();
    group.sort_unstable();
    let hidden = group.iter().take_while(|t| **t < 0).count();
    if hidden == 0 { return None; }
    group.truncate(hidden + 1);
    Some((group.iter().map(|t| *t as f64 / unit).collect(), if next.1 == i64::MAX { f64::INFINITY } else { next.1 as f64 / unit }))
}

/// 조각으로 저장된 파일의 길이(초). 조각(moof)마다 적힌 시작 시간과 장면 수로 셈한다. 그런 파일이 아니면 None.
pub fn length(path: &str) -> Option<f64> {
    let mut f = File::open(path).ok()?;
    let end = f.metadata().ok()?.len();
    let all = list(&mut f, 0, end);
    let moov = all.iter().find(|b| &b.name == b"moov")?;
    let inside = list(&mut f, moov.from, moov.to);
    let extra = inside.iter().find(|b| &b.name == b"mvex")?;
    // 트랙마다: 번호, 1초를 몇으로 세는지, 장면 하나의 길이(따로 적지 않은 조각에 쓴다), 앞에서 건너뛸 양, 지금까지의 끝
    struct Track { id: u32, unit: u32, each: u32, skip: i64, end: u64 }
    let mut tracks = vec![];
    for t in inside.iter().filter(|b| &b.name == b"trak") {
        let mut k = Track { id: 0, unit: 0, each: 0, skip: 0, end: 0 };
        for b in list(&mut f, t.from, t.to) {
            match &b.name {
                b"tkhd" => { let mut v = [0u8; 24]; if read(&mut f, b.from, &mut v).is_ok() { k.id = four(&v, if v[0] == 1 { 20 } else { 12 }); } }
                b"edts" => for c in list(&mut f, b.from, b.to).iter().filter(|c| &c.name == b"elst") { k.skip = first(&mut f, c).1; },
                b"mdia" => for c in list(&mut f, b.from, b.to).iter().filter(|c| &c.name == b"mdhd") { k.unit = scale(&mut f, c); },
                _ => {}
            }
        }
        tracks.push(k);
    }
    for b in list(&mut f, extra.from, extra.to).iter().filter(|b| &b.name == b"trex") {
        let mut v = [0u8; 16];
        if read(&mut f, b.from, &mut v).is_ok() { if let Some(k) = tracks.iter_mut().find(|k| k.id == four(&v, 4)) { k.each = four(&v, 12); } }
    }
    for moof in all.iter().filter(|b| &b.name == b"moof") {
        for traf in list(&mut f, moof.from, moof.to).iter().filter(|b| &b.name == b"traf") {
            let parts = list(&mut f, traf.from, traf.to);
            // tfhd: 트랙 번호 뒤에, 표시된 것만 차례로 온다(파일 안의 자리 8바이트, 설명 번호 4바이트, 장면 하나의 길이 4바이트, …).
            let mut h = [0u8; 24];
            let Some(b) = parts.iter().find(|b| &b.name == b"tfhd") else { continue };
            if read(&mut f, b.from, &mut h[..((b.to - b.from) as usize).min(24)]).is_err() { continue; }
            let (flags, mut i) = (four(&h, 0), 8);
            let Some(k) = tracks.iter_mut().find(|k| k.id == four(&h, 4)) else { continue };
            if flags & 1 != 0 { i += 8; }
            if flags & 2 != 0 { i += 4; }
            let each = if flags & 8 != 0 { four(&h, i) } else { k.each };
            let mut at = k.end;
            if let Some(b) = parts.iter().find(|b| &b.name == b"tfdt") {
                let mut v = [0u8; 12];
                if read(&mut f, b.from, &mut v[..((b.to - b.from) as usize).min(12)]).is_ok() { at = if v[0] == 1 { (four(&v, 4) as u64) << 32 | four(&v, 8) as u64 } else { four(&v, 4) as u64 }; }
            }
            // trun: 장면 수 뒤에, 표시된 것만 온다. 장면마다 길이가 따로 적혀 있으면 모두 더한다.
            for b in parts.iter().filter(|b| &b.name == b"trun") {
                let Ok(size) = usize::try_from(b.to - b.from) else { continue };
                let mut v = vec![0u8; size.min(16 << 20)];
                if size < 8 || read(&mut f, b.from, &mut v).is_err() { continue; }
                let (flags, count) = (four(&v, 0), four(&v, 4) as usize);
                let from = 8 + [1, 4].iter().filter(|x| flags & **x != 0).count() * 4;
                let step = [0x100, 0x200, 0x400, 0x800].iter().filter(|x| flags & **x != 0).count() * 4;
                at = at.saturating_add(if flags & 0x100 != 0 { v.get(from..).unwrap_or(&[]).chunks_exact(step).take(count).map(|c| four(c, 0) as u64).sum() } else { count as u64 * each as u64 });
            }
            k.end = k.end.max(at);
        }
    }
    tracks.iter().filter(|k| k.unit > 0).map(|k| (k.end as f64 - k.skip as f64) / k.unit as f64).reduce(f64::max).filter(|s| *s > 0.0)
}

fn four(v: &[u8], i: usize) -> u32 { v.get(i..i + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) }
/// 상자 하나: 이름과, 내용이 시작하고 끝나는 자리.
struct Box { name: [u8; 4], from: u64, to: u64 }
fn read(f: &mut File, at: u64, b: &mut [u8]) -> std::io::Result<()> { f.seek(SeekFrom::Start(at))?; f.read_exact(b) }
/// from부터 to까지에 나란히 놓인 상자들. 깨진 상자를 만나면 거기서 멈춘다.
fn list(f: &mut File, from: u64, to: u64) -> Vec<Box> {
    let (mut out, mut at) = (vec![], from);
    while at + 8 <= to && out.len() < 1_000_000 {
        let mut b = [0u8; 16];
        if read(f, at, &mut b[..8]).is_err() { break; }
        let (small, name) = (u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64, [b[4], b[5], b[6], b[7]]);
        // 크기가 1이면 진짜 크기가 뒤의 8바이트에 있고(4GB가 넘는 상자), 0이면 끝까지다.
        let (head, size) = match small {
            0 => (8, to - at),
            1 => { if read(f, at + 8, &mut b[8..]).is_err() { break; } (16, u64::from_be_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]])) }
            n => (8, n),
        };
        if size < head || size > to - at { break; }
        out.push(Box { name, from: at + head, to: at + size });
        at += size;
    }
    out
}
/// mvhd나 mdhd에 적힌, 1초를 몇으로 나누어 세는지. 새 판(1)은 앞의 날짜 두 칸이 두 배로 길다.
fn scale(f: &mut File, b: &Box) -> u32 {
    let mut v = [0u8; 24];
    if read(f, b.from, &mut v).is_err() { return 0; }
    four(&v, if v[0] == 1 { 20 } else { 12 })
}
/// 편집 목록의 앞부분: (기다리는 시간, 건너뛸 시간). 시작할 자리가 -1인 줄은 "그만큼 비워 둔다"는 뜻이다.
fn first(f: &mut File, b: &Box) -> (u64, i64) {
    let mut h = [0u8; 8];
    if read(f, b.from, &mut h).is_err() { return (0, 0); }
    let (long, count) = (h[0] == 1, four(&h, 4).min(64) as u64);
    let step = if long { 20 } else { 12 };
    let mut wait = 0u64;
    for i in 0..count {
        let (at, mut v) = (b.from + 8 + i * step, [0u8; 16]);
        if at + step > b.to || read(f, at, &mut v[..if long { 16 } else { 8 }]).is_err() { break; }
        let (length, start) = if long { ((four(&v, 0) as u64) << 32 | four(&v, 4) as u64, ((four(&v, 8) as u64) << 32 | four(&v, 12) as u64) as i64) } else { (four(&v, 0) as u64, four(&v, 4) as i32 as i64) };
        if start >= 0 { return (wait, start); }
        wait = wait.saturating_add(length);
    }
    (wait, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> String { format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR")) }
    /// 이름과 내용으로 상자를 만든다.
    fn pack(name: &[u8; 4], body: &[&[u8]]) -> Vec<u8> { let b = body.concat(); [&(b.len() as u32 + 8).to_be_bytes()[..], name, &b].concat() }

    #[test]
    fn 진짜_파일의_앞부분을_읽는다() {
        // 시험 영상들은 장면의 순서를 바꿔 담아 앞의 두 장(1/15초)을, 소리는 압축할 때 생긴 앞의 1024개(애플은 2112개)를 건너뛴다.
        let near = |a: &[Edit], skip: &[f64]| a.len() == skip.len() && a.iter().zip(skip).all(|(e, s)| e.wait == 0.0 && (e.skip - s).abs() < 1e-6);
        let (v, a) = edits(&sample("clock.mp4"));
        assert!(near(&v, &[1.0 / 15.0]) && near(&a, &[1024.0 / 48000.0]), "{v:?} {a:?}");
        let (v, a) = edits(&sample("tracks.mov"));
        assert!(near(&v, &[0.2]) && near(&a, &[1024.0 / 48000.0; 3]), "{v:?} {a:?}");
        let (v, a) = edits(&sample("sync.mov"));
        assert!(near(&v, &[]) && near(&a, &[1024.0 / 48000.0, 2112.0 / 48000.0]), "{v:?} {a:?}");
        assert!(boxed(&sample("clock.mp4")) && boxed(&sample("tracks.mov")) && !boxed(&sample("clock.mkv")) && !boxed(&sample("sync.py")) && !boxed(&sample("없는 파일.mp4")));
        assert_eq!(edits(&sample("clock.mkv")), (vec![], vec![]));
    }

    #[test]
    fn 잘라_내고_남은_앞_장면의_진짜_시간을_읽는다() {
        // cut.mp4는 60장에서 앞의 15장(0.5초)을 잘라 낸 것이다. 잘라 낸 장면과 처음 보이는 장면까지 16장.
        let (times, next) = head(&sample("cut.mp4"), 0).unwrap();
        assert_eq!(times.len(), 16, "{times:?}");
        for (i, t) in times.iter().enumerate() { assert!((t - (i as f64 - 15.0) / 30.0).abs() < 0.001, "{i}: {t}"); }
        assert!(next > 0.4, "다음 키프레임 {next}");
        // 장면의 순서만 바꿔 담은 영상, 늦게 시작하는 영상, 조각으로 저장한 영상, 다른 종류의 파일에는 잘라 낸 장면이 없다.
        for whole in ["clock.mp4", "late.mp4", "pieces.mp4", "tracks.mov", "clock.mkv", "sync.mov", "없는 파일.mp4"] { assert_eq!(head(&sample(whole), 0), None, "{whole}"); }
        assert_eq!(head(&sample("cut.mp4"), 1), None);
    }

    #[test]
    fn 조각으로_저장된_파일의_길이를_센다() {
        let secs = length(&sample("pieces.mp4")).unwrap();
        assert!((secs - 2.0).abs() < 0.05, "{secs}");
        assert_eq!(edits(&sample("pieces.mp4")), (vec![], vec![]));
        for whole in ["clock.mp4", "clock.mkv", "tracks.mov", "없는 파일.mp4"] { assert_eq!(length(&sample(whole)), None, "{whole}"); }
    }

    #[test]
    fn 늦게_시작하는_트랙과_긴_숫자도_읽는다() {
        let dir = std::env::temp_dir().join(format!("duocut-boxes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.mp4").to_string_lossy().to_string();
        let mvhd = pack(b"mvhd", &[&[0; 12], &1000u32.to_be_bytes(), &[0; 84]]);
        let hdlr = |kind: &[u8; 4]| pack(b"hdlr", &[&[0; 8], kind, &[0; 12]]);
        // 영상: 0.4초 비우고 앞의 0.1초를 건너뛴다(짧은 숫자).
        let video = pack(b"trak", &[&pack(b"tkhd", &[&[0; 84]]),
            &pack(b"edts", &[&pack(b"elst", &[&[0; 4], &2u32.to_be_bytes(), &400u32.to_be_bytes(), &(-1i32).to_be_bytes(), &[0, 1, 0, 0], &3000u32.to_be_bytes(), &60u32.to_be_bytes(), &[0, 1, 0, 0]])]),
            &pack(b"mdia", &[&pack(b"mdhd", &[&[0; 12], &600u32.to_be_bytes(), &[0; 8]]), &hdlr(b"vide")])]);
        // 시간 표시용 트랙은 세지 않는다.
        let other = pack(b"trak", &[&pack(b"mdia", &[&hdlr(b"tmcd")])]);
        // 소리: 긴 숫자로 적힌 0.5초 건너뛰기.
        let audio = pack(b"trak", &[
            &pack(b"edts", &[&pack(b"elst", &[&[1, 0, 0, 0], &1u32.to_be_bytes(), &5000u64.to_be_bytes(), &24000i64.to_be_bytes(), &[0, 1, 0, 0]])]),
            &pack(b"mdia", &[&hdlr(b"soun"), &pack(b"mdhd", &[&[1, 0, 0, 0], &[0; 16], &48000u32.to_be_bytes(), &[0; 12]])])]);
        let moov = pack(b"moov", &[&mvhd, &video, &other, &audio]);
        // 앞에 크기를 8바이트로 적은 큰 상자가 있어도 건너뛴다.
        let wide = [&1u32.to_be_bytes()[..], b"mdat", &24u64.to_be_bytes(), &[7; 8]].concat();
        std::fs::write(&path, [&pack(b"ftyp", &[b"isom"])[..], &wide, &moov].concat()).unwrap();
        assert_eq!(edits(&path), (vec![Edit { wait: 0.4, skip: 0.1 }], vec![Edit { wait: 0.0, skip: 0.5 }]));
        // 잘리거나 깨진 파일에서도 멈추지 않는다.
        let whole = std::fs::read(&path).unwrap();
        for n in (0..whole.len()).step_by(7) {
            std::fs::write(&path, &whole[..n]).unwrap();
            (edits(&path), head(&path, 0));
            let mut bad = whole.clone();
            bad[n] ^= 0xFF;
            std::fs::write(&path, &bad).unwrap();
            (edits(&path), head(&path, 0));
        }
        let cut = std::fs::read(sample("cut.mp4")).unwrap();
        let moov = cut.windows(4).position(|w| w == b"moov").unwrap();
        for n in (moov..cut.len()).step_by(3) {
            let mut bad = cut.clone();
            bad[n] ^= 0xFF;
            std::fs::write(&path, &bad).unwrap();
            head(&path, 0);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
