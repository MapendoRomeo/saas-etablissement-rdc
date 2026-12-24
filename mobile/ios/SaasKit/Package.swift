// swift-tools-version: 5.10
// Logique pure de l'application iOS : aucune dépendance externe, Foundation seulement.
// Se compile et se teste donc aussi sous Linux (voir mobile/ios/README.md).
import PackageDescription

let package = Package(
    name: "SaasKit",
    platforms: [.iOS(.v16), .macOS(.v13)],
    products: [
        .library(name: "SaasKit", targets: ["SaasKit"]),
    ],
    targets: [
        .target(
            name: "SaasKit",
            swiftSettings: [.enableExperimentalFeature("StrictConcurrency")]
        ),
        .testTarget(name: "SaasKitTests", dependencies: ["SaasKit"]),
    ]
)
