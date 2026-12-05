// swift-tools-version:5.9
import PackageDescription

// The Live Activity's lifecycle decisions (Kit/LiveActivityPolicy.swift,
// Foundation only) as a package so `swift test` checks them on macOS or
// Linux. The same file is compiled into GS26LiveActivityKit by project.yml;
// this package is not part of the app build.
let package = Package(
    name: "LiveActivityCore",
    platforms: [.macOS(.v13), .iOS(.v15)],
    products: [.library(name: "LiveActivityCore", targets: ["LiveActivityCore"])],
    targets: [
        .target(name: "LiveActivityCore", path: "Kit", exclude: ["LiveActivityBridge.swift"],
                sources: ["LiveActivityPolicy.swift"]),
        .testTarget(name: "LiveActivityCoreTests", dependencies: ["LiveActivityCore"],
                    path: "Tests/LiveActivityCoreTests"),
    ]
)
