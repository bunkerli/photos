import BunkerliKit
import BunkerliUI
import SwiftUI

/// A window onto a mirror: the app's own screens over a vault read only from the mirror, with a
/// "Read-only" bar along the bottom. Closing it cancels everything it was reading.
struct PhotosMirrorWindow: View {
    let main: PhotosModel
    let slot: String
    var close: (() -> Void)? = nil
    @State private var model = PhotosModel()
    @State private var connection: MirrorConnection = .checking

    var body: some View {
        ZStack {
            switch connection {
            case .reading, .ready:
                #if os(macOS)
                ShellView(model: model)
                #else
                PhoneShell(model: model)
                #endif
            case .failed(let why):
                MessageState(symbol: "externaldrive.badge.exclamationmark", text: why).frame(maxWidth: .infinity, maxHeight: .infinity).phoneToasts(model.session)
            case .checking, .connecting:
                VStack(spacing: Theme.Space.md) {
                    ProgressView().controlSize(.small)
                    Text("Connecting to the mirror…").font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }.frame(maxWidth: .infinity, maxHeight: .infinity).phoneToasts(model.session)
            }
            DialogHost(model: model.session)
            #if os(macOS)
            ToastHost(model: model.session)
            #endif
        }
        .safeAreaInset(edge: .bottom, spacing: 0) { ReadOnlyFooter(shown: true, note: mirrorReadingNote(connection, model.session.mirrorInfo), close: close) }
        .navigationTitle(model.session.mirrorLabel.isEmpty ? "Mirror" : "Mirror · \(model.session.mirrorLabel)")
        .task(id: slot) {
            guard let app = main.app else { connection = .failed("Sign in first"); return }
            await connectToMirror(main: app, slot: slot, ask: model.session, open: { try await $0.openMirror(slot: $1) },
                                  adopt: { await model.vault.adoptMirror($0) }, stage: { connection = $0 })
        }
        .task(id: connection) {
            if connection == .ready { await model.vault.refresh() }
        }
        .onDisappear { model.vault.close() }
    }
}
