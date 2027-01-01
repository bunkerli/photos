import SwiftUI

/// One point of the welcome: its symbol centred on the title and blurb, with an optional control
/// (the Photos backup switch) on the right.
public struct WelcomePoint<Trailing: View>: View {
    let symbol: String
    let title: String
    let text: String?
    let trailing: Trailing

    public init(symbol: String, title: String, text: String? = nil, @ViewBuilder trailing: () -> Trailing = { EmptyView() }) {
        self.symbol = symbol
        self.title = title
        self.text = text
        self.trailing = trailing()
    }

    public var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.md) {
            Image(systemName: symbol).font(.app(size: 17)).foregroundStyle(Theme.cipher).frame(width: 22, scaledWith: .app(size: 17))
            VStack(alignment: .leading, spacing: 0) {
                Text(title).font(Theme.Text.row.weight(.medium))
                if let text { Text(text).font(Theme.Text.row).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            trailing
        }
        .accessibilityElement(children: .combine)
    }
}

/// The brief "how this app works" shown once, right after a first sign-in (`showWelcomeDialog`):
/// "Welcome to Bunkerli Drive" or "Bunkerli Photos", the shared points about files or photos, any
/// app-specific points (`extra`), then "Let's go".
public struct WelcomeDialog<Extra: View>: View {
    /// "file" or "photo".
    let noun: String
    let busy: Bool
    let extra: Extra
    let done: (Bool?) -> Void

    public init(noun: String, busy: Bool = false, @ViewBuilder extra: () -> Extra = { EmptyView() }, done: @escaping (Bool?) -> Void) {
        self.noun = noun
        self.busy = busy
        self.extra = extra()
        self.done = done
    }

    public var body: some View {
        AppDialog(width: 400) {
            DialogTitle("Welcome to \(AppIdentity.current.name)")
            DialogPadding {
                VStack(alignment: .leading, spacing: Theme.Space.lg) {
                    WelcomePoint(symbol: "lock.icloud", title: "Experimental", text: "Bunkerli aims to encrypt your \(noun)s on this device and sync them to your others. It hasn't been reviewed and may lose or expose data.")
                    WelcomePoint(symbol: "externaldrive", title: "Keep your own copy", text: "Don't rely on Bunkerli as a backup. Keep complete copies of your \(noun)s somewhere else.")
                    extra
                }
            }
            DialogPadding { PillButton(label: busy ? "Saving…" : "Let's go", enabled: !busy, fullWidth: true) { done(true) } }
        }
    }
}
