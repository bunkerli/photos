import BunkerliKit
import SwiftUI

/// What the Sync screen reads of the core (`MirrorHub`, the activity registry): the account's
/// mirrors and the background work, read again off the main thread whenever the core says they
/// changed.
@MainActor
@Observable
public final class SyncModel {
    @ObservationIgnored private weak var model: SessionModel?
    private(set) var mirrors: [MirrorInfo] = []
    private(set) var activities: [ActivityInfo] = []
    @ObservationIgnored private var watchers = 0
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false
    @ObservationIgnored private var throttle: Task<Void, Never>?
    @ObservationIgnored private var held = false

    public init(model: SessionModel) {
        self.model = model
    }

    /// A screen that shows mirrors or activity appeared: follow the core while any does.
    public func appear() {
        guard let app = model?.core else { return }
        watchers += 1
        if watchers == 1 {
            let watcher = LibraryWatcher { [weak self] in Task { @MainActor in self?.changed() } }
            app.watchMirrors(listener: watcher)
            app.watchActivities(listener: watcher)
            Task(priority: .userInitiated) { await app.mirrorsRefresh() }
        }
        reload()
    }

    public func disappear() {
        watchers = max(0, watchers - 1)
        if watchers == 0 {
            model?.core?.unwatchMirrors()
            model?.core?.unwatchActivities()
            throttle?.cancel()
            throttle = nil
            held = false
        }
    }

    /// The core said something changed: read now, then at most once more per gap while changes
    /// keep coming (a running scan reports every photo).
    private func changed() {
        if throttle != nil { held = true; return }
        reload()
        throttle = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            guard let self, !Task.isCancelled else { return }
            throttle = nil
            if held {
                held = false
                changed()
            }
        }
    }

    /// Reads everything again; changes that arrive meanwhile are read in one more pass.
    public func reload() {
        guard let app = model?.core else { return }
        if reading { again = true; return }
        reading = true
        Task {
            let read = await (app.mirrors(), app.activities())
            if mirrors != read.0 { mirrors = read.0 }
            if activities != read.1 { activities = read.1 }
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    public func mirror(_ slot: String) -> MirrorInfo? { mirrors.first { $0.slot == slot } }

    /// The one activity the Sync screen shows: foreground work first (the job started last, so
    /// indexing History for the open screen wins over a background job), then incoming changes,
    /// then outgoing changes.
    public var shown: ActivityInfo? {
        if let job = activities.last(where: { $0.kind == "job" && $0.state == "running" }) { return job }
        for kind in ["syncDownload", "syncUpload"] {
            if let running = activities.first(where: { $0.kind == kind && $0.state == "running" }) { return running }
        }
        return nil
    }

    public func pause(_ slot: String) { act("Couldn't pause the mirror") { try await $0.mirrorPause(slot: slot) } }
    public func resume(_ slot: String) { act("Couldn't resume the mirror") { try await $0.mirrorResume(slot: slot) } }
    public func mirrorNow() { model?.core?.mirrorNow() }
    public func runNow(_ id: String) { model?.core?.activityRunNow(id: id) }
    public func stop(_ id: String) { model?.core?.activityStop(id: id) }

    private func act(_ failure: String, _ work: @escaping @Sendable (VaultCore) async throws -> Void) {
        guard let app = model?.core else { return }
        model?.attempt(failure) { try await work(app) }
    }

    public func remove(_ mirror: MirrorInfo) async -> Bool {
        guard let model, let app = model.core else { return false }
        let confirmed = await model.confirm(
            title: "Remove the mirror?",
            message: "Every device forgets \(mirror.label ?? "this mirror") and stops copying to it. What is already there stays there. To stop for now and pick up later, use Pause.",
            confirmLabel: "Remove mirror", destructive: true)
        guard confirmed else { return false }
        do {
            try await app.mirrorRemove(slot: mirror.slot)
            reload()
            return true
        } catch {
            Log.error("mirror: \(SessionModel.describe(error))")
            model.toast("Couldn't remove the mirror")
            return false
        }
    }
}

/// "3:42 PM, Sep 18", with the year when it is not this one (`formatClockAndDate`).
public func formatClockAndDate(_ milliseconds: Int64) -> String {
    let date = Date(timeIntervalSince1970: TimeInterval(milliseconds) / 1000)
    let sameYear = Calendar.current.component(.year, from: date) == Calendar.current.component(.year, from: Date())
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = sameYear ? "h:mm a, MMM d" : "h:mm a, MMM d, yyyy"
    return f.string(from: date)
}

/// A thin bar showing `value` (0 to 1), or a segment sliding along it while that is nil, with the
/// optional `detail` at the left and the percentage at the right (`AppProgressBar`).
public struct AppProgressBar: View {
    public let value: Double?
    public var detail: String? = nil
    public var label = "Progress"

    public init(value: Double?, detail: String? = nil, label: String = "Progress") {
        self.value = value
        self.detail = detail
        self.label = label
    }

    public var body: some View {
        VStack(spacing: Theme.Space.xs) {
            GeometryReader { g in
                ZStack(alignment: .leading) {
                    Capsule().fill(Theme.hairline)
                    if let value {
                        Capsule().fill(Theme.cipher).frame(width: g.size.width * min(max(value, 0), 1))
                    } else {
                        TimelineView(.animation) { context in
                            let t = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.4) / 1.4
                            let width = g.size.width * 0.35
                            Capsule().fill(Theme.cipher).frame(width: width).offset(x: (g.size.width + width) * t - width)
                        }
                    }
                }
                .clipShape(Capsule())
            }
            .frame(height: 4)
            if detail != nil || value != nil {
                HStack {
                    if let detail { Text(detail) }
                    Spacer(minLength: 0)
                    if let value { Text("\(Int((min(max(value, 0), 1) * 100).rounded()))%") }
                }
                .font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(value.map { "\(Int(($0 * 100).rounded())) percent" } ?? "In progress")
    }
}

/// A small square icon button on a row (`_IconPill`): 32 pt on the Mac, 44 pt on the phone.
public struct IconPill: View {
    public let symbol: String
    public let label: String
    public var enabled = true
    public let action: () -> Void
    @State private var hover = false

    public var body: some View {
        let side: CGFloat = isPhone ? 44 : 32
        Button(action: action) {
            Image(systemName: symbol).font(.app(size: 15))
                .foregroundStyle(enabled ? Color.primary : Theme.inkFaint)
                .frame(width: side, height: side)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(hover && enabled ? Theme.hairlineStrong : Theme.hairline))
                .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .onHover { hover = $0 }
        .help(label)
        .accessibilityLabel(label)
    }
}

/// The Sync destination (`MirrorsScreen`): this device's mirror switches, the account's mirrors
/// and, in debug builds, what the background work is doing. `appGroups` are the app's own groups.
public struct SyncScreen<AppGroups: View>: View {
    public let model: SessionModel
    @ViewBuilder public let appGroups: () -> AppGroups

    public init(model: SessionModel, @ViewBuilder appGroups: @escaping () -> AppGroups) {
        self.model = model
        self.appGroups = appGroups
    }

    public var body: some View {
        if let target = model.openMirrorForm {
            MirrorFormScreen(model: model, target: target)
        } else {
            SyncList(model: model, appGroups: appGroups)
        }
    }
}

public extension SyncScreen where AppGroups == EmptyView {
    init(model: SessionModel) {
        self.init(model: model) { EmptyView() }
    }
}

private struct SyncList<AppGroups: View>: View {
    let model: SessionModel
    @ViewBuilder let appGroups: () -> AppGroups
    private var sync: SyncModel { model.sync }

    private func binding(_ keyPath: WritableKeyPath<DeviceSettingsInfo, Bool>) -> Binding<Bool> {
        Binding(get: { model.deviceSettings[keyPath: keyPath] }, set: { v in model.updateDeviceSettings { $0[keyPath: keyPath] = v } })
    }

    var body: some View {
        let mirrors = sync.mirrors
        Screen(floating: false) {
            Header(title: "Sync") { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if !mirrors.isEmpty {
                        ItemGroup("This device") {
                            SettingsSwitchRow(title: "Mirror from this device", value: binding(\.mirrorFromDevice))
                            #if os(iOS)
                            SettingsSwitchRow(title: "Also while charging in the background", subtitle: "Lets the remembered key be read while the phone is locked.", value: binding(\.mirrorBackground))
                            #endif
                        }
                    }
                    ItemGroup("Mirrors") {
                        GroupTitleButton(symbol: "plus", label: "Add a mirror") { model.push(.mirrorForm(.add)) }
                    } content: {
                        if mirrors.isEmpty {
                            Text("No mirrors").font(Theme.Text.row).foregroundStyle(Theme.inkDim).padding(.vertical, Theme.Space.md)
                        } else {
                            ForEach(mirrors, id: \.slot) { mirror in
                                InteractiveItem(action: { model.push(.mirrorForm(.change(mirror.slot))) }) {
                                    MirrorPanel(model: model, mirror: mirror)
                                }
                            }
                        }
                    }
                    appGroups()
                    #if DEBUG || STORE_DEBUG
                    ItemGroup("Activity") {
                        if let activity = sync.shown {
                            ActivityRowView(activity: activity, sync: sync)
                        } else {
                            Text("Nothing is happening right now").font(Theme.Text.row).foregroundStyle(Theme.inkDim).padding(.vertical, Theme.Space.md)
                        }
                    }
                    StoreDiagnosticsPanel(model: model)
                    #endif
                }
                .pageBox()
                #if os(iOS)
                .containerRelativeFrame(.horizontal)
                #endif
            }
        }
        .onAppear { sync.appear() }
        .onDisappear { sync.disappear() }
    }
}

/// One mirror: where it is, what it is doing, how far behind it is, and what can be done to it.
private struct MirrorPanel: View {
    let model: SessionModel
    let mirror: MirrorInfo
    @State private var busy = false

    private var current: Bool { mirror.behind?.current ?? false }
    private var behindBy: Bool { mirror.behind.map { !$0.current } ?? false }

    private var headline: String {
        switch mirror.state {
        case "running": "Mirroring…"
        case "waiting": current ? "Up to date" : mirror.note ?? "Waiting"
        case "paused": "Paused"
        case "off": "Off on this device"
        case "error": mirror.note ?? "Something went wrong"
        case "idle": mirror.note ?? (behindBy ? "Behind" : "Up to date")
        default: "Not set up"
        }
    }

    /// What is left to copy, in words: items, size and versions. When the mirror could not be
    /// asked, says so and when it was last seen; when nothing can be said, why.
    private var behindText: String? {
        guard let behind = mirror.behind else {
            if mirror.checkingBehind { return "Checking how far behind…" }
            return mirror.behindNote.map { "Couldn't check the mirror: \($0)" }
        }
        if behind.current { return nil }
        let count = behind.items ?? 0
        var text = "\(count) \(count == 1 ? mirror.itemName : mirror.itemName + "s") · \(formatBytes(Int64(behind.bytes)))"
        if let versions = behind.versions { text += " · \(versions) \(versions == 1 ? "version" : "versions")" }
        text += " behind"
        if behind.cached, let seen = behind.seenAt {
            text += " (as of \(formatClockAndDate(seen)); \(mirror.behindNote ?? "the mirror could not be asked"))"
        } else if mirror.checkingBehind {
            text += "…"
        }
        return text
    }

    private var progressValue: Double? {
        if let done = mirror.indexingDone, let total = mirror.indexingTotal { return Double(done) / Double(max(total, 1)) }
        return mirror.progressDone.flatMap { done in mirror.progressTotal.map { Double(done) / Double(max($0, 1)) } }
    }

    private var progressDetail: String {
        if let done = mirror.indexingDone, let total = mirror.indexingTotal { return "Reading the mirror's index · \(done.formatted()) / \(total.formatted())" }
        return mirror.preparingToUpload ? "Preparing to upload" : "Uploading"
    }

    private var detail: String? {
        if mirror.state == "running" {
            if mirror.indexingTotal != nil { return nil }
            if let done = mirror.progressDone, let total = mirror.progressTotal { return "\(formatBytes(Int64(done))) / \(formatBytes(Int64(total)))" }
            let sent = mirror.sentBytes ?? 0
            return sent == 0 ? nil : "\(formatBytes(Int64(sent))) sent"
        }
        guard let at = mirror.mirroredCommitAt ?? mirror.last?.at else { return nil }
        let when = formatClockAndDate(at)
        let unconfirmed = (mirror.last?.unverified ?? 0) > 0 ? " · the store can't confirm uploads" : ""
        return behindBy ? "Synced up to \(when)\(unconfirmed)" : "\(when)\(unconfirmed)"
    }

    var body: some View {
        let sync = model.sync
        let running = mirror.state == "running"
        let behind = behindText
        let detail = detail
        let actions = model.deviceSettings.mirrorFromDevice && mirror.state != "off"
        HStack(spacing: Theme.Space.md) {
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(mirror.label ?? "Mirror").font(Theme.Text.row).lineLimit(1).truncationMode(.tail)
                Text(headline).font(Theme.Text.caption).foregroundStyle(mirror.state == "error" ? Theme.alert : Theme.inkDim)
                if running {
                    AppProgressBar(value: progressValue, detail: progressDetail, label: "Mirroring progress")
                        .padding(.top, Theme.Space.xs)
                }
                if let behind, !running { Text(behind).font(Theme.Text.caption).foregroundStyle(Theme.inkDim) }
                if let detail { Text(detail).font(Theme.Text.caption).foregroundStyle(Theme.inkDim) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            if actions {
                if mirror.paused {
                    IconPill(symbol: "play.fill", label: "Resume", enabled: !busy) { sync.resume(mirror.slot) }
                } else {
                    if !current { IconPill(symbol: "arrow.clockwise", label: "Mirror now", enabled: !running && !busy) { sync.mirrorNow() } }
                    IconPill(symbol: "pause.fill", label: "Pause", enabled: !busy) { sync.pause(mirror.slot) }
                }
            }
            if let browse = model.browseMirror {
                IconPill(symbol: "externaldrive", label: "Browse mirror", enabled: !busy) { browse(mirror.slot) }
            }
            IconPill(symbol: "pencil", label: "Change", enabled: !busy) { model.push(.mirrorForm(.change(mirror.slot))) }
            IconPill(symbol: "xmark", label: "Remove mirror", enabled: !busy) {
                busy = true
                Task {
                    _ = await sync.remove(mirror)
                    busy = false
                }
            }
        }
        .padding(.vertical, Theme.Space.md)
    }
}

/// One piece of background work (`ActivityRow`): what it is, how far it has got or why it waits,
/// and Stop or Run now.
public struct ActivityRowView: View {
    public let activity: ActivityInfo
    public let sync: SyncModel

    private var fraction: Double? {
        guard let done = activity.progressDone, let total = activity.progressTotal, total > 0 else { return nil }
        return min(max(Double(done) / Double(total), 0), 1)
    }

    private var progressDetail: String? {
        guard let done = activity.progressDone, let total = activity.progressTotal else { return nil }
        if activity.progressUnit == "bytes" { return "\(formatBytes(Int64(done))) / \(formatBytes(Int64(total)))" }
        let unit = activity.progressUnit ?? ""
        return "\(done) / \(total)\(unit.isEmpty ? "" : " \(unit)\(total == 1 ? "" : "s")")"
    }

    private var detail: String? {
        switch activity.state {
        case "queued": activity.waitingFor
        case "failed": activity.error
        case "done": "Done"
        default: nil
        }
    }

    public var body: some View {
        HStack(spacing: Theme.Space.md) {
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(activity.description).font(Theme.Text.row)
                if activity.state == "running" {
                    AppProgressBar(value: fraction, detail: progressDetail, label: activity.description).padding(.top, Theme.Space.xs)
                } else if let detail {
                    Text(detail).font(Theme.Text.data).foregroundStyle(activity.state == "failed" ? Theme.alert : Theme.inkFaint)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            if activity.state == "running", activity.canStop {
                PillButton(label: "Stop", kind: .secondary) { sync.stop(activity.id) }.help("Stop: \(activity.description)")
            }
            if activity.state == "queued" || activity.state == "failed", activity.canRunNow {
                PillButton(label: activity.state == "failed" ? "Try again" : "Run now", kind: .secondary) { sync.runNow(activity.id) }.help("Run now: \(activity.description)")
            }
        }
        .padding(.vertical, Theme.Space.md)
    }
}
