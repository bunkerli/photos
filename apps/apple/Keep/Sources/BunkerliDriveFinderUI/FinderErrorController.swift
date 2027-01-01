#if os(macOS)
import AppKit
import FileProvider
import FileProviderUI

/// What Finder shows from its "Sign In" banner when the extension cannot open the vault (signed
/// out, the session refused, the log tampered with): one line and a button that opens Keep,
/// which asks to sign in when it needs to.
final class FinderErrorController: FPUIActionExtensionViewController {
    override func prepare(forError error: Error) {
        let ns = error as NSError
        let text: String
        switch (ns.domain, ns.code) {
        case (NSFileProviderErrorDomain, NSFileProviderError.notAuthenticated.rawValue): text = "Open Bunkerli Drive and sign in to see your vault in Finder."
        case (NSFileProviderErrorDomain, NSFileProviderError.insufficientQuota.rawValue): text = "Your vault is full. Open Bunkerli Drive to see what takes the room."
        case (NSFileProviderErrorDomain, NSFileProviderError.serverUnreachable.rawValue): text = "The vault can't be reached right now. Changes are kept on this Mac until it can."
        default: text = "Open Bunkerli Drive to use your vault in Finder."
        }
        let label = NSTextField(wrappingLabelWithString: text)
        label.font = .systemFont(ofSize: 13)
        let open = NSButton(title: "Open Bunkerli Drive", target: self, action: #selector(openKeep))
        open.keyEquivalent = "\r"
        let cancel = NSButton(title: "Cancel", target: self, action: #selector(cancelRequest))
        cancel.keyEquivalent = "\u{1b}"
        let buttons = NSStackView(views: [cancel, open])
        let stack = NSStackView(views: [label, buttons])
        stack.orientation = NSUserInterfaceLayoutOrientation.vertical
        stack.alignment = NSLayoutConstraint.Attribute.trailing
        stack.spacing = 16
        stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        stack.translatesAutoresizingMaskIntoConstraints = false
        view = NSView()
        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: view.leadingAnchor), stack.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            stack.topAnchor.constraint(equalTo: view.topAnchor), stack.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            label.widthAnchor.constraint(equalToConstant: 320),
        ])
    }

    override func prepare(forAction actionIdentifier: String, itemIdentifiers: [NSFileProviderItemIdentifier]) {
        extensionContext.completeRequest()
    }

    @objc private func openKeep() {
        NSWorkspace.shared.open(URL(string: "bunkerli-keep://")!)
        extensionContext.completeRequest()
    }

    @objc private func cancelRequest() {
        extensionContext.cancelRequest(withError: NSError(domain: FPUIErrorDomain, code: Int(FPUIExtensionErrorCode.userCancelled.rawValue)))
    }
}
#endif
