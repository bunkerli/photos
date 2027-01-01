import Foundation
import LocalAuthentication

/// Asks for Touch ID / Face ID (or the device's password) before something locked is shown. One
/// confirmation stays good for `grace`, so coming straight back doesn't ask again; `lock()` ends it.
@MainActor
public final class OwnerLock {
    public let grace: TimeInterval
    private var confirmedAt: Date?

    public init(grace: TimeInterval = 10 * 60) {
        self.grace = grace
    }

    public func lock() { confirmedAt = nil }

    /// Whether the person has confirmed who they are. A device with no password or biometrics set
    /// up can't be asked, so it opens there.
    public func confirm(_ reason: String) async -> Bool {
        if let at = confirmedAt, Date().timeIntervalSince(at) < grace { return true }
        confirmedAt = nil
        let context = LAContext()
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else { return error?.code == LAError.passcodeNotSet.rawValue }
        do {
            let ok = try await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
            if ok { confirmedAt = Date() }
            return ok
        } catch {
            return false
        }
    }
}
