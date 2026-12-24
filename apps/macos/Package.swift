// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "PostTimetable",
    platforms: [.macOS(.v14)],
    targets: [
        // Scheduling, posting, storage and sign-in. It has no code for the screen.
        .target(name: "Core"),
        // The app itself.
        .executableTarget(name: "PostTimetable", dependencies: ["Core"], path: "Sources/App"),
        // For tests only: the engine with the same web interface as the Linux app.
        .executableTarget(name: "TestHost", dependencies: ["Core"]),
    ]
)
