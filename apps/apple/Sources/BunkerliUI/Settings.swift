import BunkerliKit
import SwiftUI

public struct SettingsSwitchRow: View {
    public let title: String
    public var subtitle: String? = nil
    @Binding public var value: Bool

    public init(title: String, subtitle: String? = nil, value: Binding<Bool>) {
        self.title = title
        self.subtitle = subtitle
        self._value = value
    }

    public var body: some View {
        HStack(alignment: .center, spacing: 16) {
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.app(size: 15))
                if let subtitle { Text(subtitle).font(Theme.Text.caption).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true) }
            }
            Spacer(minLength: 12)
            Toggle("", isOn: $value).labelsHidden().toggleStyle(.switch).controlSize(.small)
        }
        .padding(.vertical, 12)
    }
}

private struct UsageRow: View {
    let title: String
    let used: Int64?
    let limit: Int64?

    var body: some View {
        let loaded = used != nil && limit != nil
        HStack(spacing: 12) {
            Text(title).font(.app(size: 15)).frame(width: 112, alignment: .leading)
            VStack(alignment: .leading, spacing: 4) {
                UsageMeter(used: used, limit: limit)
                HStack {
                    Text(loaded ? "\(formatBytes(used)) of \(formatBytes(limit))" : " ").font(.app(size: 12, design: .monospaced)).foregroundStyle(Theme.inkDim)
                    Spacer()
                    if loaded, used! >= limit! { Text("Full").font(Theme.Text.caption).foregroundStyle(Theme.alert) }
                }
            }
        }
        .padding(.vertical, 12)
    }
}

/// One row of the More group at the end of Settings.
public struct SettingsAction: Identifiable {
    public let label: String
    public let symbol: String
    public let run: () -> Void

    public init(label: String, symbol: String, run: @escaping () -> Void) {
        self.label = label
        self.symbol = symbol
        self.run = run
    }

    public var id: String { label }
}

/// Preferences for this device, grouped by what they affect (`SettingsScreen`): the account, the
/// app's own groups, power, this device (the app's rows, then the cache), then More (the app's
/// actions, then signing out).
/// "1.2.0 (418) · 3fa9c21": the version, the build and, in a release build, its commit.
let appVersion: String = {
    let info = Bundle.main.infoDictionary ?? [:]
    let base = "\(info["CFBundleShortVersionString"] as? String ?? "?") (\(info["CFBundleVersion"] as? String ?? "?"))"
    guard let commit = info["BunkerliCommit"] as? String, !commit.isEmpty, !commit.hasPrefix("$(") else { return base }
    return "\(base) · \(commit.prefix(7))"
}()

public struct SettingsScreen<AppGroups: View, DeviceRows: View>: View {
    public let model: SessionModel
    /// "1,234 photos and videos", "1,234 files": read off the main thread.
    public let itemCount: @Sendable () -> String?
    public var actions: [SettingsAction] = []
    /// Whether to list the switch for the question asked before a big archive is uploaded (only
    /// an app that uploads files people pick has that question).
    public var showArchiveWarning = false
    @ViewBuilder public let appGroups: () -> AppGroups
    @ViewBuilder public let deviceRows: () -> DeviceRows
    @State private var usage: AccountUsageInfo?
    @State private var usageError: String?
    @State private var cache: CacheUsage?
    @State private var itemLabel: String?
    @State private var clearing = false

    public init(model: SessionModel, itemCount: @escaping @Sendable () -> String?, actions: [SettingsAction] = [], showArchiveWarning: Bool = false, @ViewBuilder appGroups: @escaping () -> AppGroups, @ViewBuilder deviceRows: @escaping () -> DeviceRows) {
        self.model = model
        self.itemCount = itemCount
        self.actions = actions
        self.showArchiveWarning = showArchiveWarning
        self.appGroups = appGroups
        self.deviceRows = deviceRows
    }

    private func binding(_ keyPath: WritableKeyPath<DeviceSettingsInfo, Bool>) -> Binding<Bool> {
        Binding(get: { model.deviceSettings[keyPath: keyPath] }, set: { v in model.updateDeviceSettings { $0[keyPath: keyPath] = v } })
    }

    public var body: some View {
        Screen {
            Header(title: "Settings") { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    account
                    if isPhone || showArchiveWarning {
                        ItemGroup("Sync") {
                            if isPhone {
                                SettingsSwitchRow(
                                    title: "Upload only on Wi-Fi",
                                    subtitle: "Keep uploads paused while you're on cellular data. Changes are still saved on this device and go out when Wi-Fi is available.",
                                    value: binding(\.uploadOnlyOnWifi)
                                )
                            }
                            if showArchiveWarning {
                                SettingsSwitchRow(title: "Ask before uploading archives", subtitle: "For big zip, 7z, gz and zstd files, which store poorly.", value: binding(\.warnAboutArchives))
                            }
                        }
                    }
                    appGroups()
                    ItemGroup("Power") {
                        SettingsSwitchRow(
                            title: "Conserve energy on battery",
                            value: binding(\.conserveOnBattery)
                        )
                        if !isPhone {
                        SettingsSwitchRow(
                            title: "Pause sync on hotspots",
                            value: binding(\.pauseSyncOnHotspot)
                        )
                        }
                    }
                    ItemGroup("This device") {
                        SettingsSwitchRow(title: "Download all files to this device", value: .constant(false)).disabled(true)
                        deviceRows()
                        cacheRow
                        limitRow
                    }
                    ItemGroup("More") {
                        ForEach(actions) { action in actionRow(action.label, symbol: action.symbol, action: action.run) }
                        if !model.isMirror {
                            actionRow("Sign out", symbol: "rectangle.portrait.and.arrow.right", destructive: true, id: "settings.signOut") { Task { await signOut() } }
                        }
                    }
                    ItemGroup("About") {
                        HStack {
                            Text("Version").font(Theme.Text.row)
                            Spacer()
                            Text(appVersion).font(.app(size: 13, design: .monospaced)).foregroundStyle(Theme.inkDim).textSelection(.enabled)
                        }
                        .padding(.vertical, 12)
                    }
                }
                .pageBox()
                #if os(iOS)
                .containerRelativeFrame(.horizontal)
                #endif
            }
            #if os(iOS)
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            #endif
        }
        .scrollDismissesKeyboard(.interactively)
        .task { await load() }
    }

    private var account: some View {
        ItemGroup("Account") {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(model.username).font(.app(size: 15))
                    Text(model.serverName.split(separator: ":").first.map(String.init) ?? model.serverName).font(.app(size: 13, design: .monospaced)).foregroundStyle(Theme.inkDim)
                }
                Spacer()
                if let itemLabel { Text(itemLabel).font(.app(size: 13, design: .monospaced)).foregroundStyle(Theme.inkDim) }
            }
            .padding(.vertical, 12)
            if usage == nil, let usageError {
                Text("Could not load your usage: \(usageError)").font(Theme.Text.caption).foregroundStyle(Theme.alert).padding(.vertical, 16)
            } else {
                UsageRow(title: "Storage used", used: usage?.storageUsed, limit: usage?.storageLimit)
                    UsageRow(title: "Traffic used", used: usage?.trafficUsed, limit: usage?.trafficLimit)
            }
            if !model.isMirror { recoveryRow }
        }
    }

    /// "Recovery phrase": when it was made, and making or replacing it.
    private var recoveryRow: some View {
        let made = usage?.recoveryCreatedAt.map { Date(timeIntervalSince1970: TimeInterval($0)) }
        let status = usage == nil ? " " : made.map { "Made \($0.formatted(date: .abbreviated, time: .omitted))" } ?? "Not made yet"
        return InteractiveItem(action: { Task { await makeRecoveryPhrase() } }) {
            HStack(spacing: 12) {
                Image(systemName: "key").frame(width: 20)
                VStack(alignment: .leading, spacing: 3) {
                    Text("Recovery phrase").font(.app(size: 15))
                    Text(status).font(Theme.Text.caption).foregroundStyle(made == nil && usage != nil ? Theme.alert : Theme.inkDim)
                }
                Spacer()
                Text(made == nil ? "Make" : "Replace").font(.app(size: 13)).foregroundStyle(Theme.cipher)
            }
            .padding(.vertical, 12)
        }
        .help("Recovery phrase")
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("settings.recovery")
    }

    private var cacheRow: some View {
        let limit = model.deviceSettings.previewCacheLimit
        let size = clearing ? "Clearing…" : cache.map { "\(formatBytes(Int64($0.bytes)))\(limit == 0 ? "" : " of \(formatBytes(limit))") · \($0.files) \($0.files == 1 ? "file" : "files")" } ?? "Calculating…"
        return HStack {
            Text("Thumbnail and preview cache").font(.app(size: 15))
            Spacer()
            Text(size).font(.app(size: 13, design: .monospaced)).foregroundStyle(Theme.inkDim)
            PillButton(label: "Clear", kind: .secondary, enabled: !clearing && (cache?.files ?? 0) > 0) { Task { await clear() } }
                .help("Clear the thumbnail and preview cache")
        }
        .padding(.vertical, 10)
    }

    private var limitRow: some View {
        let limit = model.deviceSettings.previewCacheLimit
        return HStack(spacing: Theme.Space.sm) {
            Text("Timeline cache limit").font(.app(size: 15))
            Spacer()
            NumberField(value: limit == 0 ? 0 : max(1, (limit + (1 << 29)) >> 30), range: 0...1024, label: "Timeline cache limit in GB", zeroPlaceholder: "No limit") { gb in
                model.updateDeviceSettings { $0.previewCacheLimit = gb << 30 }
            }
            Text("GB").font(Theme.Text.body).foregroundStyle(Theme.inkDim)
        }
        .padding(.vertical, 8)
    }

    private func actionRow(_ label: String, symbol: String, destructive: Bool = false, id: String? = nil, action: @escaping () -> Void) -> some View {
        InteractiveItem(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).frame(width: 20)
                Text(label).font(.app(size: 15))
                Spacer()
            }
            .foregroundStyle(destructive ? Theme.alert : Color.primary)
            .padding(.vertical, 12)
        }
        .help(label)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(id ?? "")
    }

    private func load() async {
        guard let app = model.core else { return }
        let itemCount = itemCount
        async let counted = Task.detached(priority: .utility) { itemCount() }.value
        async let cached = app.cacheUsage()
        async let fetched = app.accountUsage()
        itemLabel = await counted
        cache = await cached
        do { usage = try await fetched } catch { usageError = SessionModel.describe(error) }
    }

    private func makeRecoveryPhrase() async {
        guard let app = model.core, await model.makeRecoveryPhrase(replacing: usage?.recoveryCreatedAt != nil) else { return }
        if let fetched = try? await app.accountUsage() { usage = fetched }
    }

    private func clear() async {
        guard let app = model.core else { return }
        clearing = true
        defer { clearing = false }
        do { try await app.clearCache() } catch { model.toast("Could not clear it: \(SessionModel.describe(error))") }
        cache = await app.cacheUsage()
    }

    /// Signs out, which deletes the open vault's data on this device. Changes that haven't reached
    /// the server yet are lost with it, so the confirmation says how many there are.
    private func signOut() async {
        guard model.core != nil else { return }
        let pending = model.pending
        let ok = await model.confirm(
            title: "Sign out?",
            message: "Signs out of Bunkerli Photos and Bunkerli Drive on this device and deletes this vault’s data here: its cache, files kept offline and downloads\(pending == 0 ? "" : ", and \(pending == 1 ? "1 change that hasn’t" : "\(pending) changes that haven’t") reached the server yet, which will be lost"). Everything on the server stays, and is there again when you sign in.",
            confirmLabel: pending == 0 ? "Delete and sign out" : "Sign out and lose changes",
            destructive: true
        )
        if ok { model.signOut() }
    }
}

public func formatCount(_ n: Int) -> String {
    let f = NumberFormatter()
    f.numberStyle = .decimal
    f.groupingSeparator = ","
    f.usesGroupingSeparator = true
    return f.string(from: NSNumber(value: n)) ?? "\(n)"
}
