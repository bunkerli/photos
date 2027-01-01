// swift-tools-version: 6.0
import PackageDescription

// Bunkerli Drive for macOS and iOS, over BunkerliKit and BunkerliUI from the package in `..`. Keep's
// screens are BunkerliDriveUI; the macOS app and its Finder extension are the executables here, the
// iOS app and its extensions the targets in iOS/BunkerliDrive.xcodeproj. Keep links its own core
// (BunkerliDriveCore: bunkerli-keep-api, which carries bunkerli-api), never Photos' BunkerliCore.
let package = Package(
    name: "BunkerliDrive",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "BunkerliDriveKit", targets: ["BunkerliDriveKit"]),
        .library(name: "BunkerliDriveUI", targets: ["BunkerliDriveUI"]),
        .library(name: "BunkerliFinder", targets: ["BunkerliFinder"]),
        .executable(name: "BunkerliDriveFinder", targets: ["BunkerliDriveFinder"]),
        .executable(name: "BunkerliDriveFinderUI", targets: ["BunkerliDriveFinderUI"]),
        .executable(name: "BunkerliDrive", targets: ["BunkerliDrive"]),
    ],
    dependencies: [
        .package(path: ".."),
    ],
    targets: [
        // The C header of Keep's bindings (`build_kit.sh`).
        .target(name: "bunkerli_keep_apiFFI", path: "Sources/bunkerli_keep_apiFFI"),
        // Keep's Rust core (`build_kit.sh`): macOS, iOS and iOS simulator slices.
        .binaryTarget(name: "BunkerliDriveCore", path: "lib/BunkerliDriveCore.xcframework"),
        .target(
            name: "BunkerliDriveKit",
            dependencies: [.product(name: "BunkerliKit", package: "apple"), "bunkerli_keep_apiFFI", "BunkerliDriveCore"],
            path: "Sources/BunkerliDriveKit",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // Keep's File Provider extension (Finder, the Files app), shared by macOS and iOS.
        .target(
            name: "BunkerliFinder",
            dependencies: ["BunkerliDriveKit", .product(name: "BunkerliKit", package: "apple"), .product(name: "BunkerliUI", package: "apple")],
            path: "Sources/BunkerliFinder",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        // The macOS extension's executable, wrapped as an .appex inside Keep by `make_app.sh`.
        .executableTarget(
            name: "BunkerliDriveFinder",
            dependencies: ["BunkerliFinder"],
            path: "Sources/BunkerliDriveFinder",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Xlinker", "-e", "-Xlinker", "_NSExtensionMain"]),
                .unsafeFlags(["-Xlinker", "-platform_version", "-Xlinker", "macos", "-Xlinker", "14.0", "-Xlinker", "27.0"], .when(platforms: [.macOS])),
            ]
        ),
        // What Finder shows from its "Sign In" banner (macOS), wrapped beside the extension.
        .executableTarget(
            name: "BunkerliDriveFinderUI",
            path: "Sources/BunkerliDriveFinderUI",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Xlinker", "-e", "-Xlinker", "_NSExtensionMain"]),
                .unsafeFlags(["-Xlinker", "-platform_version", "-Xlinker", "macos", "-Xlinker", "14.0", "-Xlinker", "27.0"], .when(platforms: [.macOS])),
            ]
        ),
        .target(
            name: "BunkerliDriveUI",
            dependencies: ["BunkerliDriveKit", .product(name: "BunkerliKit", package: "apple"), .product(name: "BunkerliUI", package: "apple"), "BunkerliFinder"],
            path: "Sources/BunkerliDriveUI",
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .executableTarget(
            name: "BunkerliDrive",
            dependencies: ["BunkerliDriveUI"],
            path: "Sources/BunkerliDrive",
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: [
                .unsafeFlags(["-Xlinker", "-platform_version", "-Xlinker", "macos", "-Xlinker", "14.0", "-Xlinker", "27.0"], .when(platforms: [.macOS])),
            ]
        ),
    ]
)
