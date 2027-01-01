import FileProvider
import Foundation
import BunkerliFinder
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Every remembered account as a location in Finder and the Files app (`FilesBridge`): checked
/// and added at launch and when someone signs in, connected again when the app comes back if it
/// was switched off or ejected, told to look when the open vault changes, removed on sign-out. The extension opens
/// each vault itself, so the locations keep working with the app closed or another account open.
@MainActor
@Observable
final class FinderLocation {
    /// The open account's location: `ready`, `reset` (it would not start and was added again),
    /// `userDisabled` (switched off in System Settings; only the user can turn it back on),
    /// `serviceStuck` (macOS's file provider service ran out of open files and must be restarted)
    /// or `failed`; nil before it is added.
    private(set) var status: String? { didSet { tellShareExtension() } }
    @ObservationIgnored private var signaller: WorkingSetSignal?
    @ObservationIgnored private var domain: NSFileProviderDomain?

    @ObservationIgnored private var queue: Task<Void, Never>?
    /// Whether the locations were last added (true) or taken away (false) for this device's
    /// "Show in Files / Finder" setting; nil before launch has looked.
    @ObservationIgnored private var shown: Bool?

    /// At launch, before any vault opens: adds the location of every remembered account if
    /// needed, removes those of accounts no longer remembered and connects them again; with
    /// "Show in Files / Finder" off, removes them all.
    func ensure() async {
        await serially {
            guard FinderDomain.showsLocations else {
                await Self.removeDevLocations()
                return
            }
            let wanted = await Self.wanted()
            self.shown = wanted
            guard wanted else {
                await Self.removeStale(keeping: [])
                return
            }
            let all = Self.rememberedDomains()
            await Self.removeStale(keeping: all)
            for domain in all {
                let result = await Self.enable(domain)
                if domain.identifier == self.domain?.identifier { self.status = result }
                if result != "ready" { finderLog.warning("Finder location \(domain.identifier.rawValue, privacy: .public): \(result, privacy: .public)") }
            }
        }
    }

    /// The open vault: its location is added if needed and signalled on its changes.
    func attach(app: KeepApp) async {
        guard FinderDomain.showsLocations else { return }
        let credentials = app.core().credentials()
        let active = FinderDomain.domain(vaultId: credentials.vaultId, username: credentials.username)
        domain = active
        await serially {
            guard await Self.wanted() else { return }
            let signal = WorkingSetSignal(domain: active)
            self.signaller = signal
            app.watchFinder(listener: signal)
            let result = await Self.enable(active)
            self.status = result
            switch result {
            case "failed", "userDisabled", "reset", "serviceStuck": finderLog.warning("Finder location: \(result, privacy: .public)")
            default: finderLog.info("Finder location: \(result, privacy: .public)")
            }
        }
    }

    /// When the app comes to the front: adds every remembered account's location again if it was
    /// removed from the sidebar or disconnected meanwhile.
    func recheck() async {
        await serially {
            guard FinderDomain.showsLocations, await Self.wanted() else { return }
            for domain in Self.rememberedDomains() {
                let open = domain.identifier == self.domain?.identifier
                let state = await Self.check(domain)
                if open && state == "userDisabled" {
                    self.status = state
                } else if state == "missing" || state == "disconnected" || (open && state != "ok") {
                    let result = await Self.enable(domain)
                    if open { self.status = result }
                } else if open && self.status == "userDisabled" {
                    self.status = "ready"
                }
            }
        }
    }

    /// "Show in Files / Finder" was switched: on adds every remembered account's location and
    /// signals the open one; off takes them all away.
    func setShown(_ on: Bool, app: KeepApp?) async {
        guard FinderDomain.showsLocations, on != shown else { return }
        shown = on
        if on {
            await ensure()
            if let app { await attach(app: app) }
            return
        }
        app?.unwatchFinder()
        signaller = nil
        status = nil
        await serially {
            finderLog.info("Show in Finder / Files off: removing the locations")
            await Self.removeStale(keeping: [])
        }
    }

    /// The share extension saves straight into the open account's location while there is one
    /// (`ShareViewController`).
    private func tellShareExtension() {
        #if os(iOS)
        let usable = status == "ready" || status == "reset"
        let location = usable ? domain.map { ["id": $0.identifier.rawValue, "name": $0.displayName] } : nil
        UserDefaults(suiteName: SharedContainer.group)?.set(location, forKey: "share.filesLocation")
        #endif
    }

    private static func wanted() async -> Bool {
        let dir = AppIdentity.current.dataDirectory
        return await deviceSettingsAt(dataDir: dir).filesLocation
    }

    private func serially(_ work: @escaping @MainActor () async -> Void) async {
        let previous = queue
        let next = Task { @MainActor in
            await previous?.value
            await work()
        }
        queue = next
        await next.value
    }

    private static func rememberedDomains() -> [NSFileProviderDomain] {
        SessionStore.accounts().map { FinderDomain.domain(vaultId: $0.vaultId, username: $0.username) }
    }

    /// Signed out of the open account: its location goes, and with it what macOS keeps for it.
    func disable(app: KeepApp?) async {
        app?.unwatchFinder()
        signaller = nil
        status = nil
        guard let domain else { return }
        self.domain = nil
        finderLog.info("signed out: removing the Finder location")
        try? await NSFileProviderManager.remove(domain)
    }

    /// Drops everything Finder has for the location and adds it again, so it shows the vault as
    /// it is. `reset`, `serviceStuck` or `failed`.
    func reset() async -> String {
        guard let domain else { return "failed" }
        let result: String
        do {
            try await Self.removeAndAdd(domain)
            result = "reset"
        } catch {
            result = Self.isOutOfFiles(error) ? "serviceStuck" : "failed"
            finderLog.error("resetting the Finder location failed: \(String(describing: error), privacy: .public)")
        }
        if result != "failed" { status = result == "reset" ? "ready" : result }
        return result
    }

    /// Where a switched-off location is turned back on: System Settings at the extensions on
    /// macOS, the Files app on iOS.
    func openSettings() {
        #if os(macOS)
        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension")!)
        #else
        UIApplication.shared.open(URL(string: "shareddocuments://")!)
        #endif
    }

    private static func enable(_ domain: NSFileProviderDomain) async -> String {
        let existing = (try? await NSFileProviderManager.domains())?.first { $0.identifier == domain.identifier }
        if let existing, existing.displayName != domain.displayName {
            finderLog.info("renaming the Finder location \(domain.identifier.rawValue, privacy: .public)")
            do { try await removeAndAdd(domain) } catch { return isOutOfFiles(error) ? "serviceStuck" : "failed" }
            return "ready"
        }
        let userDisabled = existing.map { !$0.userEnabled } ?? false
        do {
            try await NSFileProviderManager.add(domain)
        } catch where isAlreadyAdded(error) {
        } catch {
            return isOutOfFiles(error) ? "serviceStuck" : "failed"
        }
        #if os(macOS)
        if let manager = NSFileProviderManager(for: domain) {
            do { try await manager.reconnect() } catch where existing == nil {
                return (try? await removeAndAdd(domain)) != nil ? "reset" : "failed"
            } catch {}
        }
        #endif
        if userDisabled { return "userDisabled" }
        do {
            try await NSFileProviderManager(for: domain)?.signalEnumerator(for: .workingSet)
            return "ready"
        } catch {
            if isOutOfFiles(error) { return "serviceStuck" }
            return (try? await removeAndAdd(domain)) != nil ? "reset" : "failed"
        }
    }

    /// Removes this run's locations that are not in `keeping`: accounts forgotten while the app
    /// was closed, and the single location earlier builds added.
    private static func removeStale(keeping: [NSFileProviderDomain]) async {
        let keep = Set(keeping.map(\.identifier))
        for stale in (try? await NSFileProviderManager.domains()) ?? [] where FinderDomain.isOwn(stale) && !keep.contains(stale.identifier) {
            finderLog.info("removing the Finder location \(stale.identifier.rawValue, privacy: .public)")
            try? await NSFileProviderManager.remove(stale)
        }
    }

    /// A Debug build or dev run: takes away the locations such runs added before they stopped
    /// adding them, where macOS lets this build see them.
    private static func removeDevLocations() async {
        for leftover in (try? await NSFileProviderManager.domains()) ?? [] where FinderDomain.isDev(leftover) {
            finderLog.info("removing the dev Finder location \(leftover.identifier.rawValue, privacy: .public)")
            try? await NSFileProviderManager.remove(leftover)
        }
    }

    private static func check(_ domain: NSFileProviderDomain) async -> String {
        guard let existing = (try? await NSFileProviderManager.domains())?.first(where: { $0.identifier == domain.identifier }) else { return "missing" }
        if !existing.userEnabled { return "userDisabled" }
        #if os(macOS)
        if existing.isDisconnected { return "disconnected" }
        #endif
        return "ok"
    }

    /// On macOS, changes Finder has not handed over yet are kept (macOS moves them to a folder it
    /// names, logged); iOS has no such mode.
    private static func removeAndAdd(_ domain: NSFileProviderDomain) async throws {
        #if os(macOS)
        let preserved = try? await NSFileProviderManager.remove(domain, mode: .preserveDirtyUserData)
        if let preserved { finderLog.notice("macOS kept changes not yet synced at \(preserved.path, privacy: .public)") }
        #else
        try? await NSFileProviderManager.remove(domain)
        #endif
        try await NSFileProviderManager.add(domain)
        try? await NSFileProviderManager(for: domain)?.signalEnumerator(for: .workingSet)
    }

    private static func isAlreadyAdded(_ error: Error) -> Bool {
        let e = error as NSError
        return e.domain == NSCocoaErrorDomain && e.code == NSFileWriteFileExistsError
    }

    /// "Too many open files" from `fileproviderd` itself: only restarting the service helps.
    private static func isOutOfFiles(_ error: Error) -> Bool {
        var current: NSError? = error as NSError
        while let e = current {
            if e.domain == NSPOSIXErrorDomain && e.code == Int(EMFILE) { return true }
            current = e.userInfo[NSUnderlyingErrorKey] as? NSError
        }
        return false
    }
}
