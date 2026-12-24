// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "DuoEngine",
    platforms: [.macOS(.v13)],
    products: [.library(name: "DuoEngine", type: .static, targets: ["DuoEngine"])],
    targets: [.target(name: "DuoEngine", path: "Sources/DuoEngine")]
)
