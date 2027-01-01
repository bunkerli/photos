import BunkerliKit
import BunkerliUI
import SwiftUI

/// Photos' Settings: the shared page with the library, People, search and viewer groups, device
/// backup on the phone, the licence agreement and Acknowledgements.
struct PhotoSettingsScreen: View {
    let model: PhotosModel

    private func binding(_ keyPath: WritableKeyPath<DeviceSettingsInfo, Bool>) -> Binding<Bool> {
        Binding(get: { model.deviceSettings[keyPath: keyPath] }, set: { v in model.updateDeviceSettings { $0[keyPath: keyPath] = v } })
    }

    var body: some View {
        let app = model.app
        SettingsScreen(model: model.session, itemCount: {
            guard let n = app.map({ Int($0.itemCount()) }) else { return nil }
            return formatCount(n) + " " + (n == 1 ? "photo or video" : "photos and videos")
        }, actions: [
            SettingsAction(label: "Licence agreement", symbol: "checkmark.seal") { model.push(.eula) },
            SettingsAction(label: "Acknowledgements", symbol: "doc.text") { model.push(.acknowledgements) },
        ]) {
            ItemGroup("Library") {
                SettingsSwitchRow(title: "Show Hidden library", value: binding(\.showHiddenLibrary))
            }
            if BuildFlags.faceRecognition { PeopleSettingsGroup(model: model) }
            if BuildFlags.semanticSearch { PhotoSearchSettingsGroup(model: model) }
            ItemGroup("Viewer") {
                SettingsSwitchRow(title: "Enable HDR", value: Binding(get: { !model.deviceSettings.disableHdr }, set: { on in model.updateDeviceSettings { $0.disableHdr = !on } }))
            }
        } deviceRows: {
            #if os(iOS)
            DeviceBackupRows(model: model)
            #endif
        }
    }
}
