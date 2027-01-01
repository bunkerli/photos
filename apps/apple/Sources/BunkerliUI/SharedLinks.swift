import BunkerliKit
import SwiftUI

public extension SessionModel {
    /// Makes a link with `create` and shows it (`showShareLinkSheet`). Only files that have reached
    /// the server can be shared.
    func shareLink(_ target: ShareTargetInfo, defaultTitle: String, create: @escaping @Sendable (NewShareInfo, CancelTicket) throws -> MadeLinkInfo) async {
        let _: Bool? = await present { done in ShareLinkDialog(target: target, defaultTitle: defaultTitle, create: create, done: done) }
    }
}

/// The form for a new link, then the link itself (`ShareLinkDialog`).
private struct ShareLinkDialog: View {
    let target: ShareTargetInfo
    let defaultTitle: String
    let create: @Sendable (NewShareInfo, CancelTicket) throws -> MadeLinkInfo
    let done: (Bool?) -> Void
    @State private var title = ""
    @State private var live = false
    @State private var expiry = 0
    @State private var contributions = false
    @State private var passcodeOn = false
    @State private var passcode = ""
    @State private var busy = false
    @State private var error: String?
    @State private var made: MadeLinkInfo?
    @State private var copied = false
    @State private var ticket = CancelTicket()

    private static let expiries: [(label: String, days: Int?)] = [("Never", nil), ("1 day", 1), ("7 days", 7), ("30 days", 30)]

    var body: some View {
        AppDialog(width: 400) {
            if let made { result(made) } else { form }
        }
        .onAppear { title = defaultTitle }
        .onDisappear { ticket.cancel() }
    }

    @ViewBuilder
    private var form: some View {
        DialogTitle("Share link")
        DialogPadding { AppTextField(text: $title, placeholder: "Name") }
        PanelSegments(title: "Files", options: [PanelSegment(label: "Frozen"), PanelSegment(label: "Live")], selected: live ? 1 : 0) { live = $0 == 1 }
        PanelSegments(title: "Expires", options: Self.expiries.map { PanelSegment(label: $0.label) }, selected: expiry) { expiry = $0 }
        PanelDivider()
        PanelToggle(label: "Let visitors add files", symbol: "square.and.arrow.up", on: contributions) { contributions.toggle() }
        PanelToggle(label: "Passcode", symbol: "lock", on: passcodeOn) { passcodeOn.toggle() }
        if passcodeOn {
            DialogPadding { AppTextField(text: $passcode, placeholder: "Passcode", plain: true) }
        }
        if let error {
            DialogPadding { Text(error).font(Theme.Text.caption).foregroundStyle(Theme.alert).fixedSize(horizontal: false, vertical: true) }
        }
        DialogButtons(confirmLabel: busy ? "Making…" : "Create link", confirm: busy || (passcodeOn && passcode.isEmpty) ? nil : { make() }) { done(nil) }
    }

    @ViewBuilder
    private func result(_ link: MadeLinkInfo) -> some View {
        DialogTitle("Link ready")
        DialogPadding { Text(link.url).font(Theme.Text.data).textSelection(.enabled).fixedSize(horizontal: false, vertical: true) }
        if let code = link.passcode {
            DialogPadding { Text("Passcode: \(code)").font(Theme.Text.caption).foregroundStyle(Theme.inkDim).textSelection(.enabled) }
        }
        DialogButtons(confirmLabel: copied ? "Copied" : "Copy link", confirm: { copyToPasteboard(link.url); copied = true }, cancelLabel: "Done") { done(true) }
    }

    private func make() {
        busy = true
        error = nil
        let trimmed = title.trimmingCharacters(in: .whitespaces)
        let days = Self.expiries[expiry].days
        let request = NewShareInfo(
            target: target, title: trimmed.isEmpty ? defaultTitle : trimmed, live: live, allowContributions: contributions,
            expiresMs: days.map { Int64(Date().addingTimeInterval(Double($0) * 86_400).timeIntervalSince1970 * 1000) },
            passcode: passcodeOn ? passcode : nil)
        let (ticket, create) = (ticket, create)
        Task {
            do {
                made = try await Task.detached(priority: .userInitiated) { try create(request, ticket) }.value
            } catch ApiError.Cancelled {
            } catch {
                self.error = SessionModel.describe(error)
            }
            busy = false
        }
    }
}

/// The links this account has made: copy one, update it now, or stop sharing (`SharesScreen`).
public struct SharedLinksScreen: View {
    public let model: SessionModel
    @State private var links: [SharedLinkInfo]?
    @State private var failed = false
    @State private var busy: String?
    @State private var updating: CancelTicket?

    public init(model: SessionModel) {
        self.model = model
    }

    public var body: some View {
        Screen {
            Header(title: "Shared links") { EmptyView() }
        } content: {
            if let links {
                if links.isEmpty {
                    MessageState(text: "No links yet")
                } else {
                    ScrollView {
                        ItemGroup {
                            ForEach(links, id: \.id) { link in
                                InteractiveItem(action: { Task { await act(on: link) } }) { row(link) }
                            }
                        }
                        .pageBox()
                    }
                }
            } else if failed {
                MessageState(text: "Links could not be loaded.")
            } else {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .task { await load() }
        .onDisappear { updating?.cancel() }
    }

    private func row(_ link: SharedLinkInfo) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 0) {
                Text(link.title).font(Theme.Text.row)
                Text(busy == link.id ? "Updating…" : detail(link)).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
            }
            Spacer(minLength: 0)
            Image(systemName: "ellipsis").font(.app(size: 14)).foregroundStyle(Theme.inkFaint)
        }
        .padding(.vertical, Theme.Space.md)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Link actions")
    }

    private func detail(_ link: SharedLinkInfo) -> String {
        var parts = [link.live ? "Live" : "Frozen", "\(link.memberCount) file\(link.memberCount == 1 ? "" : "s")"]
        if link.allowsContributions { parts.append("visitors can add files") }
        if link.inboxCount > 0 { parts.append("\(link.inboxCount) waiting") }
        if link.expired { parts.append("expired") }
        return parts.joined(separator: " · ")
    }

    private func load() async {
        guard let app = model.core else { return }
        if links == nil, let known = app.knownSharedLinks() { links = known }
        do {
            links = try await app.sharedLinks()
            failed = false
        } catch is CancellationError {
        } catch {
            Log.error("shared links: \(SessionModel.describe(error))")
            failed = true
        }
    }

    private func act(on link: SharedLinkInfo) async {
        let choice = await model.chooseAction([
            SheetAction(key: "copy", label: "Copy link", symbol: "square.and.arrow.up"),
            SheetAction(key: "update", label: "Update now", symbol: "arrow.clockwise"),
            SheetAction(key: "stop", label: "Stop sharing", symbol: "trash", destructive: true, separatorBefore: true),
        ])
        guard let choice, let app = model.core else { return }
        let id = link.id
        switch choice {
        case "copy":
            if let url = try? await app.sharedLinkUrl(id: id) {
                copyToPasteboard(url)
                model.toast("Link copied")
            } else {
                model.toast("Could not copy the link")
            }
        case "update":
            busy = id
            let ticket = CancelTicket()
            updating = ticket
            do {
                try await app.sharedLinkUpdate(id: id, ticket: ticket)
            } catch ApiError.Cancelled {
            } catch {
                Log.error("shared link update: \(SessionModel.describe(error))")
                model.toast("Could not update the link")
            }
            busy = nil
            updating = nil
            await load()
        case "stop":
            guard await model.confirm(title: "Stop sharing", message: "Anyone with the link loses access.", confirmLabel: "Stop sharing", destructive: true) else { return }
            do {
                try await app.sharedLinkStop(id: id)
            } catch {
                model.toast("Couldn't stop sharing. The link still works: \(SessionModel.describe(error))")
            }
            await load()
        default:
            break
        }
    }
}
