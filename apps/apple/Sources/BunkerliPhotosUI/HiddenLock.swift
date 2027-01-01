import BunkerliUI

/// The Hidden library, and History's hidden changes, show only after Touch ID (or the device's
/// password). One confirmation covers both and stays good for ten minutes, so coming straight back
/// doesn't ask again (`hidden_lock.dart`).
@MainActor
enum HiddenLock {
    private static let owner = OwnerLock()

    static func lock() { owner.lock() }

    static func confirm(_ reason: String) async -> Bool { await owner.confirm(reason) }
}
