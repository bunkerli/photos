import Foundation
import Observation
import BunkerliKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// How a vault is opened: with the password, as a new account, from the remembered session, or
/// read-only from a mirror with its recovery phrase.
public enum VaultOpening: Sendable {
    case signIn(server: String, username: String, password: String)
    case register(server: String, username: String, password: String, inviteCode: String?)
    case recover(server: String, username: String, phrase: String, newPassword: String)
    case resume(Credentials)
    case mirror(MirrorDestinationInfo, phrase: String)
}

public enum VaultPhase { case signedOut, signingIn, opening, ready }

/// What each app's core object (`KeepApp`, `PhotosApp`) offers the shared lifecycle.
public protocol VaultApp: AnyObject, Sendable {
    func core() -> VaultCore
    func setSecretVault(vault: SecretVault)
    /// Asks the server for changes and applies them; whether any were.
    func refreshFromServer() async throws -> Bool
}

/// The app's own part of opening and closing a vault, called by `VaultLifecycle`.
@MainActor
public protocol VaultHost<App>: AnyObject {
    associatedtype App: VaultApp
    /// The vault is open and adopted: set up the app's state and start its jobs.
    func vaultOpened(_ app: App) async
    /// The vault is about to close (sign out, switching user): drop the app's state of it.
    func vaultClosing()
    /// A refresh from the server finished, with whether anything changed.
    func vaultRefreshed(_ app: App, _ result: Result<Bool, Error>) async
    /// A first sign-in on this device (not a restore) finished.
    func vaultSignedIn() async
    /// Signing out, before the vault closes.
    func vaultSigningOut(_ app: App?)
    /// Reads the app's own work in progress while status is read; whether there is any, for the
    /// sync ring.
    func readWork(_ app: App) -> Bool
}

public extension VaultHost {
    func vaultSignedIn() async {}
    func vaultSigningOut(_ app: App?) {}
    func readWork(_ app: App) -> Bool { false }
}

/// Opening, closing and following a vault, the same in every app: signing in, the remembered
/// accounts, the power and network monitors, the importers' Keychain item and sync status. The app's model holds one and adds its domain through `VaultHost`.
@MainActor
@Observable
public final class VaultLifecycle<App: VaultApp>: SignInHost {
    /// The core, dialogs, sync status and device settings every shared screen reads.
    public let session = SessionModel()
    public private(set) var phase: VaultPhase = .signedOut
    public var error: String? { didSet { if let error { Log.error(error) } } }
    public private(set) var app: App?
    @ObservationIgnored public weak var host: (any VaultHost<App>)?

    @ObservationIgnored private let secretsAccount: String
    @ObservationIgnored private let make: @Sendable (VaultOpening, String) async throws -> App
    @ObservationIgnored private let thumbnailer = ImageThumbnailer()
    @ObservationIgnored private var refreshTask: Task<Void, Never>?
    @ObservationIgnored private var statusTask: Task<Void, Never>?
    @ObservationIgnored private var statusAgain = false
    @ObservationIgnored private var power: PowerMonitor?
    @ObservationIgnored private var network: NetworkMonitor?
    @ObservationIgnored private var syncSince: Date?
    @ObservationIgnored private var ringTask: Task<Void, Never>?
    @ObservationIgnored private var front: FrontMonitor?
    @ObservationIgnored private var mirrorReads: MirrorReads?
    @ObservationIgnored private var restoring: Task<Void, Never>?
    @ObservationIgnored private var leftovers: Task<Void, Never>?
    /// How far a mirror opened with its recovery phrase has been read.
    public private(set) var mirrorConnection: MirrorConnection = .ready

    /// `make` opens the app's core object; `secretsAccount` is the Keychain item its importers use.
    public init(secretsAccount: String, make: @escaping @Sendable (VaultOpening, String) async throws -> App) {
        self.secretsAccount = secretsAccount
        self.make = make
        session.signOutAction = { [weak self] in self?.signOut() }
    }

    public private(set) var accounts = SessionStore.accounts()
    public var currentAccount: String { session.vaultId }

    // MARK: signing in

    public var signingIn: Bool { phase == .signingIn }
    public var signInError: String? {
        get { error }
        set { error = newValue }
    }
    public var hasAccounts: Bool { !accounts.isEmpty }

    /// Signs in, or makes the account first when `create` is set.
    public func signIn(server: String, username: String, password: String, create: Bool = false, inviteCode: String? = nil) async {
        phase = .signingIn
        error = nil
        await open(create ? .register(server: server, username: username, password: password, inviteCode: inviteCode) : .signIn(server: server, username: username, password: password))
        guard phase == .ready else { return }
        if create { await session.offerRecoveryPhrase(password: password) }
        await host?.vaultSignedIn()
    }

    /// Gets back into an account with its recovery phrase, setting a new password.
    public func recover(server: String, username: String, phrase: String, newPassword: String) async {
        phase = .signingIn
        error = nil
        await open(.recover(server: server, username: username, phrase: phrase, newPassword: newPassword))
        guard phase == .ready else { return }
        session.toast("Password changed. Your recovery phrase still works.")
        await host?.vaultSignedIn()
    }

    /// Opens a mirror read-only with its storage details and the recovery phrase, without an
    /// account or the server. Nothing is remembered; closing it deletes what it kept.
    public func openMirror(_ destination: MirrorDestinationInfo, phrase: String) async {
        phase = .signingIn
        error = nil
        deleteLeftovers()
        await leftovers?.value
        let make: @Sendable (VaultOpening, String) async throws -> App = self.make
        let dir = AppIdentity.current.dataDirectory
        do {
            let app = try await Task.detached(priority: .userInitiated) { try await make(.mirror(destination, phrase: phrase), dir) }.value
            mirrorConnection = .reading
            session.mirrorInfo = app.core().mirrorBrowseInfo()
            await adoptMirror(app)
            await readMirror(app)
        } catch {
            self.error = SessionModel.describeStore(error)
            phase = .signedOut
        }
    }

    private func readMirror(_ app: App) async {
        let core = app.core()
        do {
            _ = try await core.showNewestMirror()
        } catch {
            guard self.app === app else { return }
            closeMirror()
            self.error = SessionModel.describeStore(error)
            return
        }
        guard self.app === app else { return }
        session.mirrorInfo = core.mirrorBrowseInfo()
        mirrorConnection = .ready
        await refresh()
    }

    /// Closes a mirror opened with its recovery phrase and deletes what it kept on this device.
    public func closeMirror() {
        let core = app?.core()
        close()
        Task {
            do { try await core?.deleteSignedOut() } catch { Log.error("deleting the closed mirror: \(SessionModel.describe(error))") }
        }
    }

    /// Opens the account this device stayed signed in to, if there is one. A second call while
    /// it opens waits for the same opening.
    public func restore() async {
        Log.launch("restore start") // LAUNCHDBG
        if let restoring {
            await restoring.value
            return
        }
        deleteLeftovers()
        guard phase == .signedOut, let credentials = SessionStore.load() else { return }
        Log.launch("credentials loaded") // LAUNCHDBG
        phase = .opening
        error = nil
        let making = make(.resume(credentials))
        let opening = Task { await open(making) }
        restoring = opening
        await opening.value
        restoring = nil
    }

    /// The open vault's core for a processing window, opening the remembered account first when
    /// the system launched the app for the window; nil while someone is signing in or nobody is
    /// remembered.
    public func coreForBackground() async -> VaultCore? {
        await restore()
        return phase == .ready ? accountCore : nil
    }

    /// The open vault's core, nil when it is a mirror (no background work).
    public var accountCore: VaultCore? { session.isMirror ? nil : app?.core() }

    /// "Add user": closes this account, keeps it remembered, and shows sign-in.
    public func addAccount() { close() }

    /// Closes this account, keeps it remembered, and opens another remembered one.
    public func switchAccount(to id: String) async {
        guard id != session.vaultId, let credentials = SessionStore.load(id) else { return }
        close()
        phase = .opening
        error = nil
        await open(.resume(credentials))
    }

    /// Forgets the account, closes the vault and deletes its data on this device. The other app
    /// closes the vault too, once it sees it signed out.
    public func signOut() {
        if session.isMirror { return closeMirror() }
        let core = app?.core()
        SessionStore.remove(session.vaultId)
        closeSignedOut()
        Task {
            do { try await core?.deleteSignedOut() } catch {
                Log.error("deleting the signed-out vault: \(SessionModel.describe(error))")
                session.toast("Signed out. Some of its data could not be deleted yet; that is tried again when the app next opens.")
            }
        }
    }

    private func closeSignedOut() {
        accounts = SessionStore.accounts()
        host?.vaultSigningOut(app)
        close()
    }

    /// Deletes what is left of accounts signed out and mirrors opened earlier, once per launch.
    private func deleteLeftovers() {
        guard leftovers == nil else { return }
        let (dir, kind) = (AppIdentity.current.dataDirectory, AppIdentity.current.kind)
        leftovers = Task.detached(priority: .utility) {
            await deleteOpenedMirrors(dataDir: dir, kind: kind)
            await deleteSignedOutLeftovers(dataDir: dir)
        }
    }

    /// Starts opening the core object off the main thread, at once: it does not wait for the
    /// main thread, which is drawing the first frame at launch.
    private func make(_ how: VaultOpening) -> Task<App, Error> {
        let make = make
        let dir = AppIdentity.current.dataDirectory
        return Task.detached(priority: .userInitiated) {
            Log.launch("detached open start") // LAUNCHDBG
            let app = try await make(how, dir)
            Log.launch("core object made") // LAUNCHDBG
            SessionStore.save(app.core().credentials())
            Log.launch("credentials saved") // LAUNCHDBG
            return app
        }
    }

    private func open(_ how: VaultOpening) async { await open(make(how)) }

    private func open(_ making: Task<App, Error>) async {
        do {
            let app = try await making.value
            Log.launch("app made") // LAUNCHDBG
            let core = app.core()
            core.setThumbnailer(thumbnailer: thumbnailer)
            accounts = SessionStore.accounts()
            self.app = app
            session.adopt(core)
            power?.stop()
            power = PowerMonitor(app: core)
            network?.stop()
            network = NetworkMonitor(app: core)
            app.setSecretVault(vault: KeychainSecrets(account: secretsAccount))
            Log.launch("before vaultOpened") // LAUNCHDBG
            await host?.vaultOpened(app)
            phase = .ready
            Log.launch("ready") // LAUNCHDBG
            startFollowing(core)
        } catch {
            self.error = SessionModel.describeSignIn(error)
            phase = .signedOut
        }
    }

    /// Takes over an app opened onto a mirror (`openMirror`): nothing is remembered, nothing is
    /// refreshed from the server and no monitors run; the window's reads are paused for the user
    /// after every so many requests.
    public func adoptMirror(_ app: App) async {
        let core = app.core()
        core.setThumbnailer(thumbnailer: thumbnailer)
        let reads = MirrorReads(session: session)
        mirrorReads = reads
        core.watchMirrorReads(listener: reads)
        self.app = app
        session.adopt(core)
        await host?.vaultOpened(app)
        phase = .ready
    }

    /// Closes the vault (signed out, switching or adding a user); it stays remembered.
    public func close() {
        mirrorReads = nil
        refreshTask?.cancel()
        refreshTask = nil
        statusTask?.cancel()
        statusTask = nil
        ringTask?.cancel()
        ringTask = nil
        front = nil
        session.core?.unwatchStatus()
        power?.stop()
        power = nil
        network?.stop()
        network = nil
        syncSince = nil
        host?.vaultClosing()
        app = nil
        session.close()
        phase = .signedOut
    }

    // MARK: status

    /// Reads the sync status off the main thread. Calls that come while a read runs, or right after
    /// one, make one more.
    public func updateStatus() {
        guard let app, let core = session.core else { return }
        if statusTask != nil {
            statusAgain = true
            return
        }
        statusTask = Task { [weak self] in
            repeat {
                self?.statusAgain = false
                let status = await Task.detached(priority: .userInitiated) { core.syncStatus() }.value
                let (notice, signedOut) = (await core.takeMergeNotice(), await core.signedOut())
                guard let self, !Task.isCancelled else { return }
                guard self.app === app else { break }
                if signedOut { return self.closeSignedOut() }
                self.show(status, notice, app)
                try? await Task.sleep(for: Self.betweenReads)
            } while self?.statusAgain == true
            if !Task.isCancelled { self?.statusTask = nil }
        }
    }

    /// An upload of many files says the status changed far more often than anyone can read it.
    private static var betweenReads: Duration { .milliseconds(200) }
    /// How long changes are on their way before the ring turns, so quick ones never show it.
    private static var ringDelay: TimeInterval { 2 }

    private func show(_ status: SyncStatus, _ notice: String?, _ app: App) {
        session.pending = Int(status.pending)
        session.failed = Int(status.failed)
        session.online = status.online
        session.uploadsAllowed = status.uploadsAllowed
        if session.storageFull != status.storageFull { session.storageFull = status.storageFull }
        if session.firstCatchUp != status.firstCatchUp { session.firstCatchUp = status.firstCatchUp }
        let working = host?.readWork(app) ?? false
        if status.pending > 0 || working {
            let since = syncSince ?? Date()
            if syncSince == nil {
                syncSince = since
                ringTask = Task { [weak self] in
                    try? await Task.sleep(for: .seconds(Self.ringDelay))
                    if !Task.isCancelled { self?.updateStatus() }
                }
            }
            session.syncActive = Date().timeIntervalSince(since) >= Self.ringDelay
        } else {
            ringTask?.cancel()
            syncSince = nil
            session.syncActive = false
        }
        if let notice { session.toast(notice) }
    }

    /// Asks the server for changes, then reads status.
    public func refresh() async {
        guard let app else { return }
        let result: Result<Bool, Error>
        do {
            result = .success(try await app.refreshFromServer())
        } catch {
            result = .failure(error)
        }
        guard self.app === app else { return }
        await host?.vaultRefreshed(app, result)
        updateStatus()
    }

    /// The core says when the status changed and asks the server for other devices' changes itself,
    /// at once when the app comes to the front and rarely while it is not.
    private func startFollowing(_ core: VaultCore) {
        core.watchStatus(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.updateStatus() } })
        front = FrontMonitor { core.setActive(active: $0) }
        updateStatus()
        refreshTask?.cancel()
        refreshTask = Task { [weak self] in await self?.refresh() }
    }
}

/// Says when the app comes to the front and when it leaves it (on the phone, goes to the background).
@MainActor
private final class FrontMonitor {
    private var observers: [NSObjectProtocol] = []

    init(_ changed: @escaping @MainActor (Bool) -> Void) {
        #if os(macOS)
        let names = [(NSApplication.didBecomeActiveNotification, true), (NSApplication.didResignActiveNotification, false)]
        changed(NSApplication.shared.isActive)
        #else
        let names = [(UIApplication.didBecomeActiveNotification, true), (UIApplication.didEnterBackgroundNotification, false)]
        changed(UIApplication.shared.applicationState != .background)
        #endif
        observers = names.map { name, front in
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in MainActor.assumeIsolated { changed(front) } }
        }
    }

    deinit { observers.forEach(NotificationCenter.default.removeObserver) }
}
