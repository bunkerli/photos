import BunkerliUI
#if os(iOS)
import Photos
import BunkerliKit
import SwiftUI

/// Backing up this device's photos as the screens see it (`DeviceBackupController`): read again
/// off the main thread whenever the core says it changed.
@MainActor
@Observable
final class BackupModel {
    @ObservationIgnored private weak var model: PhotosModel?
    @ObservationIgnored private var host: DevicePhotoLibraryHost?
    private(set) var info: DeviceBackupInfo?
    /// The photos the timeline offers to delete from this device (`CleanUpNotice`). An offer made
    /// stays until it is answered, also while backup goes on.
    private(set) var offer: [String]?
    @ObservationIgnored private var offersEnded = 0
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false

    init(model: PhotosModel) {
        self.model = model
    }

    var enabled: Bool { info?.enabled ?? false }

    /// Hands the device's library to the vault just opened and follows backup from then on.
    func start(_ app: PhotosApp) {
        let host = DevicePhotoLibraryHost { app.deviceLibraryChanged() }
        self.host = host
        let auth = DevicePhotoLibraryHost.authorization
        app.watchDeviceBackup(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.reload() } })
        Task(priority: .utility) { await app.startDeviceBackup(host: host, auth: auth) }
        reload()
    }

    func stop() {
        model?.app?.unwatchDeviceBackup()
        host = nil
        info = nil
        offer = nil
    }

    /// The app came to the front: access may have been changed in Settings, and photos taken
    /// meanwhile are looked for.
    func foreground() {
        guard let app = model?.app else { return }
        let auth = DevicePhotoLibraryHost.authorization
        Task(priority: .utility) {
            await app.setDeviceAccess(auth: auth)
            await app.checkDeviceBackup()
        }
    }

    func reload() {
        guard let app = model?.app else { return }
        if reading { again = true; return }
        reading = true
        Task {
            let ended = offersEnded
            let read = await app.deviceBackup()
            if info != read { info = read }
            if !read.enabled || !read.askToCleanUp { offer = nil }
            // What was read before an offer ended does not know that it has.
            if offer == nil, read.cleanUpDue, ended == offersEnded { offer = read.cleanUpAssets }
            if read.enabled, read.auth == "authorized" || read.auth == "limited" { host?.observe() }
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    /// Turning it on asks for Photos access first; without it, it stays off.
    func setEnabled(_ value: Bool) async {
        guard let app = model?.app else { return }
        let auth = value ? await DevicePhotoLibraryHost.requestAuthorization() : DevicePhotoLibraryHost.authorization
        do {
            try await app.setDeviceBackup(enabled: value, auth: auth)
        } catch {
            model?.toast("Couldn't change backup: \(PhotosModel.describe(error))")
        }
        reload()
    }

    /// Closes the offer, which comes back after a day at the earliest.
    func endOffer() async {
        try? await model?.app?.markCleanUpDismissed()
        offersEnded += 1
        offer = nil
    }

    /// Deletes photos from iOS Photos, which asks the person itself. Being asked that is enough for
    /// a day, so the clean-up offer waits as if it had been answered.
    func deleteFromDevice(_ ids: [String]) async -> Bool {
        guard !ids.isEmpty else { return true }
        let deleted = await DevicePhotoLibraryHost.delete(ids)
        await endOffer()
        return deleted
    }

    func setAskToCleanUp(_ value: Bool) async {
        guard let app = model?.app else { return }
        do { try app.setAskToCleanUp(value: value) } catch { model?.toast("Couldn't save this setting: \(PhotosModel.describe(error))") }
        reload()
    }

    func dismissConflicts() {
        guard let app = model?.app else { return }
        Task(priority: .userInitiated) { await app.dismissBackupConflicts() }
    }

    /// The status line: what backup is doing when there is something to say.
    var detail: String? {
        switch info?.status {
        case "needsPermission": "Waiting on Photos access"
        case "waiting": info?.waitingReason ?? "Waiting for its turn"
        case "syncing": "Backing up now…"
        default: nil
        }
    }

    var statusLine: String {
        switch info?.status {
        case "needsPermission": "Waiting on Photos access"
        case "waiting": info?.waitingReason ?? "Waiting for its turn"
        case "watching": "Watching for new photos"
        case "syncing": "Backing up now…"
        default: "Off"
        }
    }
}

/// Backing up in Settings → This device (`photosDeviceRows`): the switch with what it is doing,
/// whether to offer clean-up, the last pass's problem, and the photos not backed up.
struct DeviceBackupRows: View {
    let model: PhotosModel

    var body: some View {
        let backup = model.backup
        SettingsSwitchRow(title: "Back up this device", subtitle: backup.detail,
                          value: Binding(get: { backup.enabled }, set: { value in Task { await backup.setEnabled(value) } }))
        if backup.enabled {
            SettingsSwitchRow(title: "Ask to clean up local photos",
                              value: Binding(get: { backup.info?.askToCleanUp ?? true }, set: { value in Task { await backup.setAskToCleanUp(value) } }))
        }
        if let error = backup.info?.error {
            Text("The last backup pass had a problem: \(error)").font(.app(size: 12)).foregroundStyle(Theme.alert)
                .fixedSize(horizontal: false, vertical: true).padding(.bottom, Theme.Space.md)
        }
        if let conflicts = backup.info?.conflicts, !conflicts.isEmpty {
            InteractiveItem(action: { model.push(.deviceBackup) }) {
                Text("Not backed up (\(conflicts.count))").font(Theme.Text.row).foregroundStyle(Theme.alert)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 12).contentShape(Rectangle())
            }
        }
    }
}

/// Back up this device (`DeviceBackupScreen`): one switch, and a line that says exactly what
/// state backup is in, since there is nothing else to look at once it is on.
struct DeviceBackupScreen: View {
    let model: PhotosModel

    var body: some View {
        let backup = model.backup
        Screen {
            Header(title: "Back up this device") { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    Text("New photos and videos from this device's library are encrypted and uploaded in the background when the system allows it. Don't rely on this as your only copy.")
                        .font(Theme.Text.body).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
                    HStack {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Back up automatically").font(Theme.Text.row)
                            Text(backup.statusLine).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
                        }
                        Spacer()
                        Toggle("Back up automatically", isOn: Binding(get: { backup.enabled }, set: { value in Task { await backup.setEnabled(value) } }))
                            .labelsHidden().toggleStyle(.switch)
                    }
                    .padding(.vertical, Theme.Space.md)
                    .padding(.top, Theme.Space.xl)
                    if backup.info?.auth == "denied" {
                        note("Photos access was denied, so nothing is being backed up. Turn it on for Bunkerli Photos in this device's system settings, then switch this back on.", font: Theme.Text.body, color: Theme.alert)
                    }
                    if backup.info?.auth == "limited" {
                        note("Only a limited selection of photos is shared with Bunkerli Photos. To back up everything, allow full access in this device's system settings.", font: Theme.Text.caption, color: Theme.inkFaint)
                    }
                    if let info = backup.info, info.found > 0 || info.status == "syncing" {
                        Text("\(info.found) on this device · \(info.imported) imported\(info.skipped == 0 ? "" : " · \(info.skipped) already there")\(info.failed == 0 ? "" : " · \(info.failed) failed")")
                            .font(Theme.Text.data).foregroundStyle(Theme.inkDim).padding(.top, Theme.Space.lg)
                    }
                    if let conflicts = backup.info?.conflicts, !conflicts.isEmpty {
                        Text("Not backed up (\(conflicts.count))").font(Theme.Text.row).foregroundStyle(Theme.alert).padding(.top, Theme.Space.xl)
                        Text("These are already in your vault, but with different details, so they were left alone rather than added a second time.")
                            .font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).fixedSize(horizontal: false, vertical: true).padding(.top, Theme.Space.xs)
                        ForEach(conflicts, id: \.assetId) { conflict in
                            Text(conflict.message).font(Theme.Text.caption).fixedSize(horizontal: false, vertical: true).padding(.top, Theme.Space.sm)
                        }
                        PillButton(label: "Dismiss", kind: .secondary) { backup.dismissConflicts() }.padding(.top, Theme.Space.md)
                    }
                    if let error = backup.info?.error {
                        note("The last backup pass had a problem: \(error)", font: Theme.Text.body, color: Theme.alert)
                    }
                }
                .padding(.horizontal, Theme.Space.lg)
                .padding(.vertical, Theme.Space.md)
                .frame(maxWidth: 520, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
        }
    }

    private func note(_ text: String, font: AppFont, color: Color) -> some View {
        Text(text).font(font).foregroundStyle(color).fixedSize(horizontal: false, vertical: true).padding(.top, Theme.Space.md)
    }
}

/// The timeline's offer to delete photos backed up from this device (`CleanUpNotice`). It looks
/// once the device is up to date and shows when enough qualify, at most once a day.
struct CleanUpNotice: View {
    let model: PhotosModel
    @State private var deleting = false

    var body: some View {
        if let offer = model.backup.offer { card(offer.count) }
    }

    private func card(_ count: Int) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            HStack(alignment: .top, spacing: Theme.Space.md) {
                Image(systemName: "photo").font(.app(size: 18)).foregroundStyle(Theme.inkDim).frame(width: 20, scaledWith: .app(size: 18))
                VStack(alignment: .leading, spacing: 2) {
                    Text("Free up space on this device?").font(Theme.Text.row)
                    Text("\(count) photos are backed up and still in iOS Photos.").font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
            }
            HStack(spacing: Theme.Space.sm) {
                PillButton(label: "Not now", kind: .secondary, enabled: !deleting) { Task { await model.backup.endOffer() } }
                PillButton(label: "Never", kind: .tertiary, enabled: !deleting) { Task { await never() } }
                Spacer()
                PillButton(label: deleting ? "Deleting…" : "Delete \(count)", kind: .destructive, enabled: !deleting) { Task { await delete() } }
                    .accessibilityIdentifier("cleanUp.delete")
            }
        }
        .padding(Theme.Space.lg)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.m).strokeBorder(Theme.hairlineStrong))
        .padding(.horizontal, Theme.Space.lg)
        .padding(.bottom, Theme.Space.lg)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.updatesFrequently)
        .accessibilityIdentifier("cleanUp.notice")
    }

    private func never() async {
        await model.backup.endOffer()
        await model.backup.setAskToCleanUp(false)
    }

    private func delete() async {
        guard model.backup.offer != nil, !deleting, let app = model.app else { return }
        deleting = true
        let ids = await app.findCleanUpAssets()
        var confirmed = false
        if !ids.isEmpty {
            confirmed = await model.confirm(
                title: "Delete \(ids.count) from this device?",
                message: "They stay in your vault. iOS keeps them in Recently Deleted for 30 days.",
                confirmLabel: "Delete",
                destructive: true
            )
        }
        guard confirmed else {
            deleting = false
            return
        }
        let deleted = await model.backup.deleteFromDevice(ids)
        deleting = false
        if !deleted { model.toast("The photos were left on this device.") }
    }
}
#endif
