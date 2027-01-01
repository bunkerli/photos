import BunkerliUI
import BunkerliKit
import SwiftUI

/// The Photos welcome: the shared points, then (where this device can offer it) the device
/// backup switch. It saves at once and is never turned on for the person.
private struct PhotosWelcomeDialog: View {
    let model: PhotosModel
    let done: (Bool?) -> Void
    /// Whether the account has room for a backup of this device; it is not offered when full.
    enum Room { case loading, room, full }

    @State private var backupOn = false
    @State private var busy = false
    @State private var error: String?
    @State private var room = Room.loading

    var body: some View {
        WelcomeDialog(noun: "photo", busy: busy, extra: {
            #if os(iOS)
            if room == .room {
                WelcomePoint(symbol: "iphone", title: "Automatically back up this device?") {
                    Toggle("", isOn: Binding(get: { backupOn }, set: { value in change(value) }))
                        .labelsHidden().toggleStyle(.switch).controlSize(.small).disabled(busy)
                        .accessibilityIdentifier("welcome.backup")
                }
            }
            if let error {
                Text(error).font(Theme.Text.row).foregroundStyle(Theme.alert).fixedSize(horizontal: false, vertical: true)
            }
            #elseif os(macOS)
            WelcomePoint(symbol: "square.and.arrow.down.on.square", title: "Add your photos", text: "Drag and drop photos, or go to Imports.")
            #endif
        }, done: done)
        #if os(iOS)
        .onAppear { backupOn = model.backup.enabled }
        .task {
            guard let core = model.session.core else { return }
            let full = await core.vaultFull()
            if !Task.isCancelled { room = full && !backupOn ? .full : .room }
        }
        #endif
    }

    #if os(iOS)
    private func change(_ value: Bool) {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            await model.backup.setEnabled(value)
            if let app = model.app {
                let read = await app.deviceBackup()
                backupOn = read.enabled
                if value, !read.enabled {
                    error = read.auth == "unavailable" ? "Device backup is unavailable on this device." : "Allow Photos access in system settings to enable device backup."
                }
            }
            busy = false
        }
    }
    #endif
}

/// After the welcome, face recognition, only if it is off now (`WelcomeSetupDialog`). It saves at
/// once and is never turned on for the person.
private struct SetupDialog: View {
    let model: PhotosModel
    let done: (Bool?) -> Void
    @State private var recognitionOn = false
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        AppDialog(width: 420) {
            DialogTitle("Set up Photos")
            DialogPadding {
                ItemGroup {
                    SettingsSwitchRow(title: "Enable facial recognition?", value: Binding(get: { recognitionOn }, set: { value in change(value) }))
                }
                .disabled(busy)
                if let error {
                    Text(error).font(Theme.Text.row).foregroundStyle(Theme.alert).fixedSize(horizontal: false, vertical: true)
                }
            }
            DialogPadding { PillButton(label: busy ? "Saving…" : "Get started", enabled: !busy, fullWidth: true) { done(true) } }
        }
    }

    private func change(_ value: Bool) {
        guard !busy else { return }
        busy = true
        error = nil
        Task {
            if await model.people.setEnabled(value) {
                recognitionOn = value
            } else {
                error = "Couldn't save this setting. Try again."
            }
            busy = false
        }
    }
}

extension PhotosModel {
    /// Shown once per device after a first sign-in (not with `--no-welcome`, for the screenshot
    /// tests). The flag is set before the first dialog opens, so quitting with it open does not
    /// bring it back.
    func showWelcomeIfNew() async {
        guard let app, !deviceSettings.welcomedPhotos, !DevArgs.all.contains("--no-welcome") else { return }
        updateDeviceSettings { $0.welcomedPhotos = true }
        let next: Bool? = await present { done in PhotosWelcomeDialog(model: self, done: done) }
        guard next == true, BuildFlags.faceRecognition else { return }
        let recognitionOff = await !app.peopleStatus().enabled
        guard recognitionOff else { return }
        let _: Bool? = await present(dismissible: false) { done in SetupDialog(model: self, done: done) }
    }
}
