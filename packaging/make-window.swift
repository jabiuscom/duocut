// 맥용 디스크 이미지(DMG)를 열었을 때 보이는 창을 만든다. packaging/dmg의 두 파일을 다시 쓴다. 맥에서:
//   swift packaging/make-window.swift [다른 폴더]
// window.tiff: 바탕 그림(보통 화면과 촘촘한 화면용이 함께 들어 있다)
// layout: 창 크기와 아이콘 자리. 이미지 안에서는 .DS_Store라는 이름이 된다. Finder를 움직이지 않고 그 파일의 모양대로 바로 쓴다.
import AppKit

let folder = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "packaging/dmg"
let volume = "DuoCut", hidden = ".background", picture = "window.tiff"
let size = CGSize(width: 660, height: 430), icon = 112.0
let app = CGPoint(x: 180, y: 168), applications = CGPoint(x: 480, y: 168)   // 아이콘의 한가운데

// 바탕 그림. Finder는 아이콘 이름을 밝은 화면에서는 검게, 어두운 화면에서는 희게 쓴다. 둘 다 읽히는 중간 밝기를 골랐다.
func draw(_ scale: CGFloat) -> NSBitmapImageRep {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width * scale), pixelsHigh: Int(size.height * scale), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = size
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    func color(_ hex: Int, _ a: CGFloat = 1) -> NSColor { NSColor(deviceRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: a) }
    func text(_ s: String, _ y: CGFloat, _ pt: CGFloat, _ weight: NSFont.Weight, _ c: NSColor) {
        let line = NSMutableAttributedString(string: s, attributes: [.font: NSFont.systemFont(ofSize: pt, weight: weight), .foregroundColor: c])
        line.draw(at: CGPoint(x: (size.width - line.size().width) / 2, y: size.height - y - line.size().height))   // y는 위에서부터
    }
    color(0x4c7d82).setFill(); CGRect(origin: .zero, size: size).fill()
    let strip = CGRect(x: 0, y: 0, width: size.width, height: 126)
    color(0x0e0e10).setFill(); strip.fill()
    color(0x2fe3d6).setFill(); CGRect(x: 0, y: strip.maxY, width: size.width, height: 2).fill()
    text("DuoCut을 오른쪽 폴더로 끌어 놓으세요", 34, 17, .semibold, .white)
    // 화살표
    let y = size.height - app.y, p = NSBezierPath()
    p.lineWidth = 7; p.lineCapStyle = .round; p.lineJoinStyle = .round
    p.move(to: CGPoint(x: 282, y: y)); p.line(to: CGPoint(x: 374, y: y))
    p.move(to: CGPoint(x: 352, y: y + 22)); p.line(to: CGPoint(x: 376, y: y)); p.line(to: CGPoint(x: 352, y: y - 22))
    color(0xffffff, 0.92).setStroke(); p.stroke()
    text("처음 한 번은 맥이 열지 못하게 막습니다. 정식 서명이 아직 없어서입니다.", 320, 13, .semibold, .white)
    text("한 번 열어 본 다음, 시스템 설정 > 개인정보 보호 및 보안에서 맨 아래의 ‘그래도 열기’를 누르세요.", 344, 13, .regular, color(0xffffff, 0.86))
    text("First launch: open it once, then System Settings > Privacy & Security > Open Anyway.", 378, 11.5, .regular, color(0xffffff, 0.62))
    NSGraphicsContext.restoreGraphicsState()
    return rep
}

// 여기부터는 .DS_Store. 숫자는 모두 큰 자리부터 적는다.
func be(_ v: Int, _ bytes: Int) -> Data { Data((0..<bytes).reversed().map { UInt8(truncatingIfNeeded: v >> ($0 * 8)) }) }
func utf16(_ s: String) -> Data { Data(s.utf16.flatMap { [UInt8($0 >> 8), UInt8($0 & 255)] }) }
func plist(_ v: [String: Any]) -> Data { try! PropertyListSerialization.data(fromPropertyList: v, format: .binary, options: 0) }

/// 바탕 그림의 자리(별칭). 이미지를 새로 만들 때마다 번호와 날짜는 바뀌므로 비워 두고, 볼륨 이름과 경로로만 찾게 한다.
func alias() -> Data {
    func name(_ s: String, _ room: Int) -> Data { Data([UInt8(s.utf8.count)]) + s.utf8 + Data(count: room - 1 - s.utf8.count) }
    func tag(_ t: Int, _ d: Data) -> Data { be(t, 2) + be(d.count, 2) + d + Data(count: d.count % 2) }
    var d = be(2, 2) + be(0, 2) + name(volume, 28) + be(0, 4) + Data("H+".utf8) + be(0, 2)   // 판 2, 파일, 볼륨 이름과 날짜, 파일 시스템, 붙박이 디스크
    d += be(0, 4) + name(picture, 64) + be(0, 4) + be(0, 4) + Data(count: 8)   // 윗폴더 번호, 파일 이름과 번호, 날짜, 종류
    d += be(0xffff, 2) + be(0xffff, 2) + be(0, 4) + be(0, 2) + Data(count: 10)
    d += tag(0, Data(hidden.utf8)) + tag(2, Data("\(volume):\(hidden):\(picture)".utf8))
    d += tag(14, be(picture.utf16.count, 2) + utf16(picture)) + tag(15, be(volume.utf16.count, 2) + utf16(volume))
    d += tag(18, Data("/\(hidden)/\(picture)".utf8)) + tag(19, Data("/Volumes/\(volume)".utf8)) + be(0xffff, 2) + be(0, 2)
    return be(0, 4) + be(d.count + 6, 2) + d
}

/// 한 칸: 파일 이름, 무엇인지(네 글자), 값
func record(_ file: String, _ what: String, _ kind: String, _ value: Data) -> (String, String, Data) {
    (file, what, be(file.utf16.count, 4) + utf16(file) + Data(what.utf8) + Data(kind.utf8) + (kind == "blob" ? be(value.count, 4) : Data()) + value)
}
func place(_ file: String, _ p: CGPoint) -> (String, String, Data) { record(file, "Iloc", "blob", be(Int(p.x), 4) + be(Int(p.y), 4) + be(0xffff_ffff, 4) + be(0xffff_0000, 4)) }

func layout() -> Data {
    let window = plist(["WindowBounds": "{{200, 160}, {\(Int(size.width)), \(Int(size.height) + 28)}}", "ShowStatusBar": false, "ShowToolbar": false, "ShowTabView": false, "ShowPathbar": false, "ShowSidebar": false, "ContainerShowSidebar": false, "PreviewPaneVisibility": false, "SidebarWidth": 0])
    let view = plist(["viewOptionsVersion": 1, "backgroundType": 2, "backgroundImageAlias": alias(), "backgroundColorRed": 1.0, "backgroundColorGreen": 1.0, "backgroundColorBlue": 1.0, "iconSize": icon, "textSize": 13.0, "gridSpacing": 100.0, "gridOffsetX": 0.0, "gridOffsetY": 0.0, "arrangeBy": "none", "labelOnBottom": true, "showIconPreview": true, "showItemInfo": false, "scrollPositionX": 0.0, "scrollPositionY": 0.0])
    // 숨은 폴더는 숨은 파일을 보는 사람에게도 창 밖에 있게 한다.
    let all = [record(".", "bwsp", "blob", window), record(".", "icvp", "blob", view), record(".", "vSrn", "long", be(1, 4)), place(hidden, CGPoint(x: 180, y: 900)), place(".DS_Store", CGPoint(x: 480, y: 900)), place("Applications", applications), place("DuoCut.app", app)]
        .sorted { ($0.0.lowercased(), $0.1) < ($1.0.lowercased(), $1.1) }
    let leaf = be(0, 4) + be(all.count, 4) + all.reduce(Data()) { $0 + $1.2 }
    // 덩어리 셋: 0 = 차례표(root), 1 = 나무의 정보(DSDB), 2 = 잎 하나. 자리는 저마다의 크기(2의 거듭제곱)로 나누어떨어지는 곳이다.
    let head = be(2, 4) + be(0, 4) + be(all.count, 4) + be(1, 4) + be(0x1000, 4)
    precondition(leaf.count <= 4096)
    let at = [(2048, 11), (64, 5), (4096, 12)]   // (자리, 크기의 지수)
    var root = be(3, 4) + be(0, 4)
    for i in 0..<256 { root += be(i < 3 ? at[i].0 | at[i].1 : 0, 4) }
    root += be(1, 4) + Data([4]) + Data("DSDB".utf8) + be(1, 4)
    // 비어 있는 자리의 목록(크기마다). 전체는 2의 31제곱이고, 위의 셋과 맨 앞 32바이트를 뺀 나머지다.
    var free = [[Int]](repeating: [], count: 32)
    free[5] = [32, 96]; free[7] = [128]; free[8] = [256]; free[9] = [512]; free[10] = [1024]
    for i in 13..<31 { free[i] = [1 << i] }
    for f in free { root += be(f.count, 4) + f.reduce(Data()) { $0 + be($1, 4) } }
    precondition(root.count <= 2048)
    var body = Data(count: 8192)
    func put(_ d: Data, _ at: Int) { body.replaceSubrange(at..<at + d.count, with: d) }
    put(Data("Bud1".utf8) + be(2048, 4) + be(2048, 4) + be(2048, 4) + be(0x100c, 4) + be(0x87, 4) + be(0x200b, 4) + be(0, 4), 0)
    put(root, 2048); put(head, 64); put(leaf, 4096)
    return be(1, 4) + body
}

try! FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
let image = NSImage(size: size)
for s in [1.0, 2.0] { image.addRepresentation(draw(s)) }
try! image.tiffRepresentation(using: .lzw, factor: 0)!.write(to: URL(fileURLWithPath: "\(folder)/\(picture)"))
try! layout().write(to: URL(fileURLWithPath: "\(folder)/layout"))
print("만들었습니다: \(folder)/\(picture), \(folder)/layout")
