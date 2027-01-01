import SwiftUI
import BunkerliKit

#if DEBUG || STORE_DEBUG
/// Debug builds, and release builds made with `STORE_DEBUG` (the install scripts): what the store
/// is doing, as the lists the store reports (what is open or failed, which steps wait for what,
/// the failed operations with their whole reason, the upload batches). Read again whenever the
/// sync status changes, or on Refresh.
struct StoreDiagnosticsPanel: View {
    let model: SessionModel

    private enum Load {
        case loading
        case loaded([StoreDiagnosticsSection])
        case failed(String)
    }

    @State private var load: Load = .loading
    @State private var asked = 0

    private static let clock: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd HH:mm:ss"
        f.locale = Locale(identifier: "en_US_POSIX")
        return f
    }()

    private static func value(_ field: StoreDiagnosticsField) -> String {
        guard let value = field.value else { return "-" }
        if field.key == "oldest" || field.key == "newest", let ms = Double(value) {
            return clock.string(from: Date(timeIntervalSince1970: ms / 1000))
        }
        return value
    }

    private static func line(_ row: [StoreDiagnosticsField]) -> String {
        row.map { "\($0.key) \(value($0))" }.joined(separator: "   ")
    }

    private var status: String { "\(model.pending)/\(model.failed)/\(model.syncActive)/\(asked)" }

    var body: some View {
        ItemGroup("Store (debug)") {
            HStack(spacing: Theme.Space.md) {
                Text(message).font(Theme.Text.data).foregroundStyle(Theme.alert).frame(maxWidth: .infinity, alignment: .leading)
                PillButton(label: "Refresh", kind: .secondary) { asked += 1 }
            }
            .padding(.vertical, Theme.Space.md)
            if case .loaded(let sections) = load {
                ForEach(sections.filter { !$0.rows.isEmpty }, id: \.name) { section in
                    VStack(alignment: .leading, spacing: Theme.Space.xs) {
                        Text(section.name).font(Theme.Text.row)
                        ForEach(Array(section.rows.enumerated()), id: \.offset) { _, row in
                            Text(Self.line(row)).font(Theme.Text.data).foregroundStyle(Theme.inkFaint).textSelection(.enabled)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, Theme.Space.md)
                }
            }
        }
        .task(id: status) { await reload() }
    }

    private var message: String {
        switch load {
        case .loading: "Loading…"
        case .loaded: ""
        case .failed(let error): error
        }
    }

    private func reload() async {
        guard let core = model.core else { return }
        do {
            let sections = try await core.storeDiagnostics()
            guard !Task.isCancelled else { return }
            load = .loaded(sections)
        } catch {
            guard !Task.isCancelled else { return }
            load = .failed(error.localizedDescription)
        }
    }
}
#endif
