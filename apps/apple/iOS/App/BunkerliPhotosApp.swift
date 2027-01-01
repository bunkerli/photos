import BunkerliPhotosUI
import SwiftUI

@main
struct BunkerliPhotosPhoneApp: App {
    private let phone = PhotosPhone()

    var body: some Scene {
        WindowGroup { PhoneRoot(phone) }
    }
}
