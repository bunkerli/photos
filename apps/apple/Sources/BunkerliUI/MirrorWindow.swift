import BunkerliKit
import SwiftUI

/// Hears the core pause a mirror window's reads and asks the user whether to go on.
public final class MirrorReads: MirrorReadsListener, @unchecked Sendable {
    private weak var session: SessionModel?

    @MainActor
    public init(session: SessionModel) { self.session = session }

    public func paused(requests: UInt64) {
        Task { @MainActor [weak session] in
            guard let session, let core = session.core else { return }
            let go = await session.confirm(title: "Still reading from the mirror",
                                           message: "\(requests.formatted()) requests so far. Each one is billed by the store and takes a moment.",
                                           confirmLabel: "Keep going", cancelLabel: "Stop")
            if go { await core.continueMirrorReads() } else { await core.stopMirrorReads() }
        }
    }
}

public extension SessionModel {
    /// Asks before something estimated at `cost` when it is a lot, and lets that many requests go
    /// without pausing. True to go ahead; always true outside a window onto a mirror.
    func approveMirrorCost(_ cost: MirrorCostInfo) async -> Bool {
        guard isMirror, let core else { return true }
        if cost.needsAsking {
            let ok = await confirm(title: "Read from the mirror?",
                                   message: "This reads about \(cost.requests.formatted()) objects (\(formatBytes(Int64(cost.bytes)))) from the mirror. Object stores charge per request and each one takes a moment.",
                                   confirmLabel: "Continue")
            guard ok else { return false }
        }
        let requests = cost.requests
        await core.allowMirrorReads(requests: requests)
        return true
    }
}

/// How a window onto a mirror gets there: what connecting costs, the user's go-ahead when that is
/// a lot, the app opened onto the mirror, then its newest head.
public enum MirrorConnection: Equatable {
    case checking
    case connecting
    case reading
    case ready
    case failed(String)
}

/// The bar along the bottom of a window onto a mirror; with `close`, a Close button at its end
/// (the phone, where the mirror covers the app).
public struct ReadOnlyFooter: View {
    public let shown: Bool
    public let note: String?
    public let close: (() -> Void)?

    public init(shown: Bool, note: String? = nil, close: (() -> Void)? = nil) {
        self.shown = shown
        self.note = note
        self.close = close
    }

    public var body: some View {
        if shown {
            HStack(spacing: Theme.Space.sm) {
                Image(systemName: "lock.fill").font(.app(size: 11))
                Text(note.map { "Read-only · \($0)" } ?? "Read-only").font(Theme.Text.caption).lineLimit(1).truncationMode(.middle)
            }
            .foregroundStyle(Theme.inkDim)
            .frame(maxWidth: .infinity)
            .overlay(alignment: .trailing) {
                if let close {
                    Button("Close", action: close).buttonStyle(.plain).font(Theme.Text.caption).foregroundStyle(Theme.cipher)
                        .padding(.trailing, Theme.Space.lg)
                }
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, Theme.Space.sm)
            .background(.regularMaterial)
            .overlay(alignment: .top) { Rectangle().fill(Theme.hairlineStrong).frame(height: 1) }
            .accessibilityElement(children: .combine)
        }
    }
}

/// Connects a window to mirror `slot` for the app `main` has open: asks `ask` (the window's own
/// session, for its dialogs) before an expensive connect, opens it with `open`, hands it to
/// `adopt`, then reads the newest head. Reports each stage through `stage`.
@MainActor
public func connectToMirror<App: VaultApp>(main: App, slot: String, ask: SessionModel, open: @escaping @Sendable (App, String) async throws -> App,
                                            adopt: (App) async -> Void, stage: (MirrorConnection) -> Void) async {
    stage(.checking)
    let mainCore = main.core()
    do {
        let cost = try await mainCore.mirrorConnectCost(slot: slot)
        if Task.isCancelled { return }
        if cost.needsAsking {
            let ok = await ask.confirm(title: "Connect to the mirror?",
                                       message: "Connecting reads about \(cost.requests.formatted()) objects from the mirror first. Object stores charge per request.",
                                       confirmLabel: "Connect")
            guard ok else { stage(.failed("Not connected")); return }
        }
        stage(.connecting)
        let app = try await open(main, slot)
        if Task.isCancelled { app.core().closeMirror(); return }
        await adopt(app)
        stage(.reading)
        let core = app.core()
        ask.mirrorInfo = core.mirrorBrowseInfo()
        _ = try await core.readNewestMirrorHead()
        ask.mirrorInfo = core.mirrorBrowseInfo()
        _ = try await core.showNewestMirror()
        ask.mirrorInfo = core.mirrorBrowseInfo()
        stage(.ready)
    } catch {
        stage(.failed(SessionModel.describe(error)))
    }
}

/// What the read-only bar adds while a window is `connection`: the version it still shows when
/// the mirror has a newer one being read.
public func mirrorReadingNote(_ connection: MirrorConnection, _ info: MirrorBrowseInfo?) -> String? {
    guard connection == .reading, let info else { return nil }
    guard let newest = info.newest else { return info.head == nil ? nil : "Checking for a newer version…" }
    guard info.behind else { return info.head == nil ? "Reading version \(newest.formatted())…" : nil }
    let shown = info.head.map { head in "version \(head.formatted())\(info.shownAt.map { " (read \(formatClockAndDate($0)))" } ?? "")" } ?? "an earlier copy"
    return "Showing \(shown) · Reading version \(newest.formatted())…"
}

/// A mirror's slot, as the item a full-screen cover is presented for.
public struct MirrorSlot: Identifiable {
    public let id: String
    public init(_ id: String) { self.id = id }
}
