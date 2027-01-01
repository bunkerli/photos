import BunkerliKit
import SwiftUI

/// The account's storage as a thin bar, in the alert colour once it is full.
public struct UsageMeter: View {
    let used: Int64?
    let limit: Int64?

    public init(used: Int64?, limit: Int64?) {
        self.used = used
        self.limit = limit
    }

    private var fraction: Double {
        guard let used, let limit else { return 0 }
        return min(max(Double(used) / Double(max(limit, 1)), 0), 1)
    }

    public var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.hairline)
                Capsule().fill(fraction >= 1 ? Theme.alert : Theme.cipher).frame(width: g.size.width * fraction)
            }
        }
        .frame(height: 4)
    }
}

/// An upload that would pass the storage limit: nothing was queued.
struct StorageShortfallDialog: View {
    let shortfall: UploadShortfall
    let noun: String
    let done: (Bool?) -> Void

    var body: some View {
        AppDialog {
            DialogTitle("Not enough space")
            DialogPadding {
                VStack(alignment: .leading, spacing: Theme.Space.sm) {
                    Text("\(shortfall.files) \(noun)\(shortfall.files == 1 ? "" : "s") need \(formatBytes(shortfall.needed)). \(formatBytes(shortfall.left)) is left.")
                        .font(Theme.Text.row).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
                    UsageMeter(used: shortfall.used, limit: shortfall.limit)
                    Text("\(formatBytes(shortfall.used)) of \(formatBytes(shortfall.limit))").font(.app(size: 12, design: .monospaced)).foregroundStyle(Theme.inkDim)
                }
            }
            DialogPadding { PillButton(label: "OK", fullWidth: true) { done(true) } }
        }
    }
}

public extension SessionModel {
    /// Whether the files at `paths` fit in what the account has left; when they do not, says so
    /// and the caller uploads nothing.
    func hasRoom(for paths: [String], noun: String) async -> Bool {
        guard let core, !paths.isEmpty else { return true }
        guard let shortfall = await core.uploadShortfall(paths: paths) else { return true }
        _ = await present { (done: @escaping (Bool?) -> Void) in StorageShortfallDialog(shortfall: shortfall, noun: noun, done: done) }
        return false
    }
}

/// A notice at the top of a screen's content (the design system's inline banner): an icon, a
/// title, one line, and a trailing link or a close button.
public struct InlineNotice: View {
    let title: String
    let text: String
    var actionLabel: String?
    var action: (() -> Void)?
    var dismiss: (() -> Void)?

    public init(title: String, text: String, actionLabel: String? = nil, action: (() -> Void)? = nil, dismiss: (() -> Void)? = nil) {
        self.title = title
        self.text = text
        self.actionLabel = actionLabel
        self.action = action
        self.dismiss = dismiss
    }

    public var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.md) {
            Image(systemName: "externaldrive.badge.exclamationmark").font(.app(size: 17)).foregroundStyle(Theme.alert).frame(width: 22)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(Theme.Text.row)
                Text(text).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
            }
            Spacer(minLength: 0)
            if let actionLabel, let action {
                Button(actionLabel, action: action).buttonStyle(.plain).font(Theme.Text.row).foregroundStyle(Theme.cipher)
            }
            if let dismiss {
                Button(action: dismiss) {
                    Image(systemName: "xmark").font(.app(size: 13, weight: .semibold)).foregroundStyle(Theme.inkDim).frame(width: 28, height: 28).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Dismiss")
                #if os(macOS)
                .help("Dismiss")
                #endif
            }
        }
        .padding(.horizontal, Theme.Space.md).padding(.vertical, Theme.Space.sm + 2)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.m).strokeBorder(Theme.hairlineStrong))
        .accessibilityElement(children: .contain)
    }
}

/// The notice on a screen fed by a background job that stopped because the account's storage is
/// full. It reads the core again when sync's state moves, and its close button hides it until the
/// vault's head moves on.
public struct StorageJobNotice: View {
    let session: SessionModel
    let job: BackgroundJob
    let text: String
    @State private var shown = false

    public init(session: SessionModel, job: BackgroundJob, text: String) {
        self.session = session
        self.job = job
        self.text = text
    }

    private struct Key: Hashable {
        let full: Bool
        let idle: Bool
    }

    public var body: some View {
        VStack(spacing: 0) {
            if shown {
                InlineNotice(title: "Vault full", text: text, dismiss: dismiss)
            }
        }
        .task(id: Key(full: session.storageFull, idle: session.pending == 0)) {
            guard let core = session.core else { return }
            let job = job
            let show = await core.storageNotice(job: job)
            if !Task.isCancelled { shown = show }
        }
    }

    private func dismiss() {
        shown = false
        guard let core = session.core else { return }
        let job = job
        Task(priority: .utility) { await core.dismissStorageNotice(job: job) }
    }
}

public extension View {
    /// Pins `notice` under a `Screen`'s header, over the top of its content. Apply it to the
    /// screen, not its content.
    func underHeaderNotice<Notice: View>(@ViewBuilder _ notice: () -> Notice) -> some View {
        overlay(alignment: .top) {
            notice()
                .padding(.horizontal, Theme.Space.lg)
                #if os(macOS)
                .padding(.top, Theme.headerHeight + Theme.Space.sm)
                #else
                .padding(.top, Theme.Space.sm)
                #endif
        }
    }

    /// `StorageJobNotice` pinned under the screen's header.
    func storageJobNotice(session: SessionModel, job: BackgroundJob, text: String) -> some View {
        underHeaderNotice { StorageJobNotice(session: session, job: job, text: text) }
    }
}
