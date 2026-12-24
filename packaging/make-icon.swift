// 앱 아이콘을 그려 app/icons의 세 파일(icon.png, AppIcon.icns, icon.ico)을 다시 만든다. 맥에서:
//   swift packaging/make-icon.swift [다른 폴더]
// 뜻: 화면(흰 판) + 얼굴(동그라미) 두 영상을, 아래 타임라인에서 잘라 붙인다.
import AppKit

let S: CGFloat = 1024
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: Int(S), height: Int(S), bitsPerComponent: 8, bytesPerRow: 0, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> CGColor { CGColor(colorSpace: cs, components: [r / 255, g / 255, b / 255, a])! }
func gradient(_ a: CGColor, _ b: CGColor, from: CGPoint, to: CGPoint) {
    ctx.drawLinearGradient(CGGradient(colorsSpace: cs, colors: [a, b] as CFArray, locations: [0, 1])!, start: from, end: to, options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
}
func rounded(_ r: CGRect, _ radius: CGFloat) -> CGPath { CGPath(roundedRect: r, cornerWidth: radius, cornerHeight: radius, transform: nil) }

// 바탕: 맥 아이콘 격자(1024 안의 824 둥근 사각형)
let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -10), blur: 24, color: rgb(0, 0, 0, 0.3))
ctx.addPath(rounded(tile, 186)); ctx.setFillColor(rgb(80, 70, 230)); ctx.fillPath()
ctx.restoreGState()
ctx.saveGState()
ctx.addPath(rounded(tile, 186)); ctx.clip()
gradient(rgb(64, 88, 255), rgb(176, 78, 246), from: CGPoint(x: 100, y: 924), to: CGPoint(x: 924, y: 100))
// 위쪽에 은은한 빛
gradient(rgb(255, 255, 255, 0.22), rgb(255, 255, 255, 0), from: CGPoint(x: 512, y: 924), to: CGPoint(x: 512, y: 520))
ctx.restoreGState()

// 화면
let screen = CGRect(x: 236, y: 430, width: 552, height: 336)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 30, color: rgb(20, 10, 80, 0.35))
ctx.addPath(rounded(screen, 54)); ctx.setFillColor(rgb(255, 255, 255)); ctx.fillPath()
ctx.restoreGState()
// 재생 세모
ctx.saveGState()
let c = CGPoint(x: screen.midX - 36, y: screen.midY + 6), r: CGFloat = 78
let tri = CGMutablePath()
tri.move(to: CGPoint(x: c.x - r * 0.5, y: c.y + r)); tri.addLine(to: CGPoint(x: c.x + r, y: c.y)); tri.addLine(to: CGPoint(x: c.x - r * 0.5, y: c.y - r)); tri.closeSubpath()
ctx.addPath(tri); ctx.setLineJoin(.round); ctx.setLineWidth(34); ctx.replacePathWithStrokedPath(); ctx.addPath(tri); ctx.clip()
gradient(rgb(64, 88, 255), rgb(176, 78, 246), from: CGPoint(x: c.x - r, y: c.y + r), to: CGPoint(x: c.x + r, y: c.y - r))
ctx.restoreGState()

// 얼굴: 화면 오른쪽 아래에 겹친 동그라미
let face = CGRect(x: 618, y: 372, width: 232, height: 232)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -8), blur: 22, color: rgb(20, 10, 80, 0.4))
ctx.addEllipse(in: face); ctx.setFillColor(rgb(255, 255, 255)); ctx.fillPath()
ctx.restoreGState()
ctx.saveGState()
ctx.addEllipse(in: face.insetBy(dx: 16, dy: 16)); ctx.clip()
gradient(rgb(255, 176, 72), rgb(255, 92, 138), from: CGPoint(x: face.minX, y: face.maxY), to: CGPoint(x: face.maxX, y: face.minY))
ctx.setFillColor(rgb(255, 255, 255, 0.95))
ctx.addEllipse(in: CGRect(x: face.midX - 40, y: face.midY + 2, width: 80, height: 80)); ctx.fillPath()                // 머리
ctx.addEllipse(in: CGRect(x: face.midX - 82, y: face.minY - 76, width: 164, height: 150)); ctx.fillPath()             // 어깨
ctx.restoreGState()

// 타임라인: 가운데가 잘려 나간 막대
ctx.setFillColor(rgb(255, 255, 255, 0.95))
ctx.addPath(rounded(CGRect(x: 236, y: 262, width: 210, height: 62), 31)); ctx.fillPath()
ctx.addPath(rounded(CGRect(x: 600, y: 262, width: 188, height: 62), 31)); ctx.fillPath()
ctx.setFillColor(rgb(255, 255, 255, 0.35))
ctx.addPath(rounded(CGRect(x: 470, y: 262, width: 106, height: 62), 31)); ctx.fillPath()

// 크기별로 줄이고 맥 아이콘으로 묶는 일은 맥에 들어 있는 sips와 iconutil이 한다.
let out = CommandLine.arguments.count > 1 ? URL(fileURLWithPath: CommandLine.arguments[1]) : URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../app/icons").standardized
let set = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).iconset")
func run(_ tool: String, _ args: String...) throws {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/\(tool)"); p.arguments = args; p.standardOutput = FileHandle.nullDevice
    try p.run(); p.waitUntilExit()
    if p.terminationStatus != 0 { fatalError("\(tool)이(가) 실패했습니다") }
}
func sized(_ n: Int) -> URL { set.appendingPathComponent(n == 1024 ? "icon_512x512@2x.png" : "icon_\(n)x\(n).png") }
for d in [out, set] { try FileManager.default.createDirectory(at: d, withIntermediateDirectories: true) }
try NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .png, properties: [:])!.write(to: sized(1024))
for n in [16, 32, 64, 128, 256, 512] { try run("sips", "-z", "\(n)", "\(n)", sized(1024).path, "--out", sized(n).path) }
try FileManager.default.moveItem(at: sized(64), to: set.appendingPathComponent("icon_32x32@2x.png"))
for n in [16, 128, 256] { try FileManager.default.copyItem(at: sized(n * 2), to: set.appendingPathComponent("icon_\(n)x\(n)@2x.png")) }
try run("iconutil", "-c", "icns", "-o", out.appendingPathComponent("AppIcon.icns").path, set.path)
try Data(contentsOf: sized(512)).write(to: out.appendingPathComponent("icon.png"))

// 윈도우 아이콘은 256짜리 그림 한 장을 압축하지 않고 넣는다(압축한 그림을 읽지 못하는 옛 도구가 있다). 줄은 아래에서 위로, 색은 파랑·초록·빨강·투명 순서다.
let small = NSBitmapImageRep(data: try Data(contentsOf: sized(256)))!, n = small.pixelsWide
func le(_ v: Int, _ bytes: Int) -> [UInt8] { (0..<bytes).map { UInt8(v >> ($0 * 8) & 255) } }
var ico = le(0, 2) + le(1, 2) + le(1, 2) + [0, 0, 0, 0] + le(1, 2) + le(32, 2) + le(40 + n * n * 4 + n * n / 8, 4) + le(22, 4)
ico += le(40, 4) + le(n, 4) + le(n * 2, 4) + le(1, 2) + le(32, 2) + le(0, 4) + le(n * n * 4, 4) + le(0, 16)
for y in (0..<n).reversed() { for x in 0..<n { let p = small.bitmapData! + y * small.bytesPerRow + x * 4; ico += [p[2], p[1], p[0], p[3]] } }
try Data(ico + [UInt8](repeating: 0, count: n * n / 8)).write(to: out.appendingPathComponent("icon.ico"))
try FileManager.default.removeItem(at: set)
print("아이콘을 만들었습니다: \(out.path)")
