//! 영상으로 된 레이어(모션 그래픽 같은 것)가 많아도 모두 나오는지, 그림 띠와 장면이 제대로 나오는지 진짜 엔진으로 본다.
use duocut_core::{Kind, Place, Project, Proposal};
use duocut_engine::{Engine, Native};

fn plain(color: &str, len: f64) -> Project {
    let mut p = Project::new(&Native.blank(color).unwrap(), None, len, 0.0);
    p.canvas = Some(vec![320, 180]);
    p
}
/// 저장한 장면의 한가운데 밝기
fn middle(p: &Project, t: f64, dir: &std::path::Path) -> u8 {
    let f = dir.join("장면.png");
    Native.snapshot(p, t, None, &f.to_string_lossy()).unwrap();
    let i = image::open(&f).unwrap().to_luma8();
    i.get_pixel(i.width() / 2, i.height() / 2).0[0]
}

#[test]
fn 영상_레이어가_열한_개여도_모두_나온다() {
    let dir = std::env::temp_dir().join(format!("duocut-layers-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Native.home(&dir.to_string_lossy());   // 빈 화면 파일을 여기에 만든다
    let white = dir.join("하양.mp4").to_string_lossy().to_string();
    Native.export(&plain("#FFFFFF", 2.0), &white, &|_| ()).unwrap();
    assert!(Native.strip(&white, 12).unwrap().iter().all(|s| s.starts_with("data:image/jpeg;base64,")), "그림 띠에 빈칸이 있다");

    let mut p = plain("#000000", 24.0);
    let layer = |a: f64, b: f64| Proposal { path: Some(white.clone()), scale: Some(1.0), place: Some(Place::Center), ..Proposal::manual(Kind::Image, a, b) };
    // 0.7초짜리를 1.7초마다 열하나. 뒤에서부터 넣는다. 자른 곳도 하나 둔다.
    p.proposals = (0..11).rev().map(|i| layer(i as f64 * 1.7, i as f64 * 1.7 + 0.7)).collect();
    p.proposals.push(Proposal::manual(Kind::Cut, 7.7, 8.2));
    for i in 0..11 {
        let t = i as f64 * 1.7;
        assert!(middle(&p, t + 0.35, &dir) > 230, "{i}번째 레이어가 안 보인다");
        assert!(middle(&p, t + 1.1, &dir) < 20, "{i}번째 레이어가 끝난 뒤에도 보인다");
    }
    // 나타나는 시간을 0으로 하면 첫 장부터 마지막 장까지 그대로 보인다.
    p.proposals = vec![layer(3.0, 4.0)];
    assert!(middle(&p, 3.0, &dir) < 20 && middle(&p, 3.0 + 29.0 / 30.0, &dir) < 120, "그대로 두면 서서히 나타나고 사라진다");
    p.proposals[0].fade = Some(0.0);
    assert!([3.0, 3.5, 3.0 + 29.0 / 30.0].iter().all(|t| middle(&p, *t, &dir) > 230) && middle(&p, 4.0, &dir) < 20, "바로 나타나고 바로 사라진다");
    std::fs::remove_dir_all(&dir).unwrap();
}
