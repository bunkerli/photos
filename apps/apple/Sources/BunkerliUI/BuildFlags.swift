import Foundation

/// What this build carries, from the app's Info.plist, which the build fills in from
/// `Local.xcconfig` (`make_app.sh`, the Xcode projects): face recognition (`BunkerliFaceRecognition`),
/// photo search (`BunkerliSemanticSearch`), share links (`BunkerliShareLinks`, which open in a web
/// viewer that is not part of the public tree) and the server the sign-in screen uses unless asked for
/// another (`BunkerliDefaultServer`). Without `Local.xcconfig`, as on GitHub, all three features are left
/// out and there is no default server.
public enum BuildFlags {
    public static let faceRecognition = flag("BunkerliFaceRecognition")
    public static let semanticSearch = flag("BunkerliSemanticSearch")
    public static let shareLinks = flag("BunkerliShareLinks")
    public static let defaultServer: String? = {
        let value = (Bundle.main.object(forInfoDictionaryKey: "BunkerliDefaultServer") as? String)?.trimmingCharacters(in: .whitespaces) ?? ""
        if value.isEmpty { return nil }
        return value.contains("://") ? value : "https://\(value)"
    }()

    private static func flag(_ key: String) -> Bool {
        switch Bundle.main.object(forInfoDictionaryKey: key) {
        case let value as Bool: value
        case let value as String: ["yes", "true", "1"].contains(value.lowercased())
        default: false
        }
    }
}
