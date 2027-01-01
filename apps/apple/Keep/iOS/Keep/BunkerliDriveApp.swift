import BunkerliDriveUI
import SwiftUI

@main
struct BunkerliDrivePhoneApp: App {
    private let phone = KeepPhone()

    var body: some Scene {
        WindowGroup { KeepPhoneRoot(phone) }
    }
}
