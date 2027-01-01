import BunkerliKit
import SwiftUI

/// "Change password" (`showChangePasswordDialog`): the current password and the new one twice,
/// checked before it closes.
public struct ChangePasswordDialog: View {
    public let done: ((current: String, next: String)?) -> Void
    @State private var current = ""
    @State private var next = ""
    @State private var confirm = ""
    @State private var error: String?

    private static var minLength: Int { 8 }

    public init(done: @escaping ((current: String, next: String)?) -> Void) {
        self.done = done
    }

    public var body: some View {
        AppDialog {
            DialogTitle("Change password")
            DialogPadding { AppTextField(text: $current, placeholder: "Current password", autofocus: true, secret: true) }
            DialogPadding { AppTextField(text: $next, placeholder: "New password", secret: true) }
            DialogPadding { AppTextField(text: $confirm, placeholder: "Confirm new password", secret: true, submit: submit) }
            DialogPadding {
                Text(error ?? "Your other devices are signed out and need the new password.")
                    .font(Theme.Text.caption).foregroundStyle(error == nil ? Theme.inkFaint : Theme.alert)
                    .fixedSize(horizontal: false, vertical: true)
            }
            DialogButtons(confirmLabel: "Change", confirm: submit) { done(nil) }
        }
    }

    private func submit() {
        if current.isEmpty {
            error = "Enter your current password."
        } else if next.count < Self.minLength {
            error = "Use at least \(Self.minLength) characters for the new password."
        } else if next != confirm {
            error = "The passwords don't match."
        } else {
            done((current, next))
        }
    }
}

public extension SessionModel {
    /// Asks for the passwords, then changes it (`changeVaultPassword`).
    func changePassword() async {
        guard let core else { return }
        let answer: [String]? = await present { (finish: @escaping ([String]?) -> Void) in ChangePasswordDialog { finish($0.map { [$0.current, $0.next] }) } }
        guard let passwords = answer else { return }
        let (current, next) = (passwords[0], passwords[1])
        do {
            try await core.changePassword(current: current, new: next)
            toast("Password changed.")
        } catch {
            toast(Self.isWrongPassword(error) ? "That isn't your current password." : "Couldn't change password: \(Self.describe(error))")
        }
    }
}

/// Who is signed in, at the foot of a sidebar: opens "Switch user" in place.
public struct SidebarUserRow<Host: SignInHost>: View {
    public let model: SessionModel
    public let vault: Host

    public init(model: SessionModel, vault: Host) {
        self.model = model
        self.vault = vault
    }

    public var body: some View {
        AccountMenu(model: vault) {
            HStack(spacing: 10) {
                Image(systemName: "person.crop.circle").font(.app(size: 20, weight: .light)).frame(width: 22)
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.username).font(.app(size: 13)).lineLimit(1)
                    Text(model.serverName).font(.app(size: 11)).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").font(.app(size: 9, weight: .semibold)).foregroundStyle(.tertiary)
            }
            .padding(.horizontal, 10).padding(.vertical, Theme.Space.xs).frame(minHeight: 44).frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .padding(.horizontal, 8).padding(.bottom, 8).padding(.top, 4)
        .help("Switch user")
    }
}
