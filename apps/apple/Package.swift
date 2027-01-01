// swift-tools-version: 6.0
import PackageDescription

// Bunkerli Photos for macOS and iOS. What every app shares is BunkerliUI over BunkerliKit (the Rust
// core's Swift bindings); Photos' own screens are BunkerliPhotosUI. The macOS app is the executable
// here, the iOS app the target in iOS/BunkerliPhotos.xcodeproj. BunkerliKit only declares the core's
// C interface: each app links the core it is built with (Photos: BunkerliCore), so an app whose
// core carries more than bunkerli-api can reuse BunkerliKit and BunkerliUI from its own package.
let package = Package(
    name: "Bunkerli",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "BunkerliKit", targets: ["BunkerliKit"]),
        .library(name: "BunkerliUI", targets: ["BunkerliUI"]),
        .library(name: "BunkerliPhotosUI", targets: ["BunkerliPhotosUI"]),
        .executable(name: "BunkerliPhotos", targets: ["BunkerliPhotos"]),
    ],
    dependencies: [
        .package(url: "https://github.com/masicai/onnxruntime-swift-package-manager", exact: "1.28.1"),
    ],
    targets: [
        // The C header of the bindings (`build_kit.sh`).
        .target(name: "bunkerli_apiFFI", path: "Sources/bunkerli_apiFFI"),
        // The Rust core (`build_kit.sh`): macOS, iOS and iOS simulator slices of bunkerli-api.
        .binaryTarget(name: "BunkerliCore", path: "lib/BunkerliCore.xcframework"),
        .target(
            name: "BunkerliKit",
            dependencies: ["bunkerli_apiFFI"],
            path: "Sources/BunkerliKit",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .linkedFramework("SystemConfiguration"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("Security"),
            ]
        ),
        // What every app shares: the session, chrome, dialogs, Sync, History, Settings, links.
        .target(
            name: "BunkerliUI",
            dependencies: ["BunkerliKit"],
            path: "Sources/BunkerliUI",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .target(
            name: "BunkerliPhotosUI",
            dependencies: ["BunkerliKit", "BunkerliUI", "BunkerliCore", .product(name: "onnxruntime", package: "onnxruntime-swift-package-manager")],
            path: "Sources/BunkerliPhotosUI",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .executableTarget(
            name: "BunkerliPhotos",
            dependencies: ["BunkerliPhotosUI"],
            path: "Sources/BunkerliPhotos",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Xlinker", "-platform_version", "-Xlinker", "macos", "-Xlinker", "14.0", "-Xlinker", "27.0"], .when(platforms: [.macOS])),
            ]
        ),
        // Swift Testing over the logic that needs no window: formatting, sorting, view models
        // (`swift test`). What needs the UI is in tests/ui.
        .testTarget(
            name: "BunkerliLogicTests",
            dependencies: ["BunkerliUI", "BunkerliPhotosUI", "BunkerliCore"],
            path: "Tests/BunkerliLogicTests",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
    ]
)
