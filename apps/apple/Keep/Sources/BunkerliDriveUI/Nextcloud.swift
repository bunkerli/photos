import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// The screen of the import that `owner` names (Keep has Nextcloud).
struct KeepImportRoute: View {
    let model: KeepModel
    let owner: String

    var body: some View {
        switch owner {
        case "nextcloud": NextcloudImportScreen(model: model)
        default: ImportScreen(model: model.session, owner: owner, idleTitle: owner) { EmptyView() }
        }
    }
}

/// Imports files from a Nextcloud account into `Files/Nextcloud` (`NextcloudImportScreen`).
/// Signing in happens in the browser (Login Flow v2), which gives Bunkerli Drive an app password of
/// its own; then a folder (or everything) is picked and imported. The run belongs to the core, so
/// it keeps going after leaving this screen and carries on after the app is closed.
struct NextcloudImportScreen: View {
    enum Listing: Equatable { case loading, loaded([NextcloudEntryInfo]), failed(String) }

    let model: KeepModel
    @State private var connected: Bool?
    @State private var account: String?
    @State private var server = ""
    @State private var connecting: WorkTicket?
    @State private var loginUrl: URL?
    @State private var connectError: String?
    @State private var folder: [String] = []
    @State private var listing: Listing = .loading
    @State private var excluded: Set<String> = []

    var body: some View {
        let app = model.app
        ImportScreen(
            model: model.session, owner: "nextcloud", idleTitle: "Nextcloud", busyTitle: "Nextcloud",
            form: { form },
            scrollForm: false,
            footer: connected == nil ? nil : AnyView(connected == true ? AnyView(browseFooter) : AnyView(connectFooter)),
            actions: connected == true ? AnyView(MacIconButton(symbol: "rectangle.portrait.and.arrow.right", label: "Disconnect from Nextcloud") { Task { await disconnect() } }) : nil,
            extraStats: [("Into", "Files/" + withinFiles(app?.nextcloudDestination() ?? []).joined(separator: "/"))],
            doneExtra: sharedSkipped(app),
            showLabel: "Show in Files",
            onShow: { if let app { model.showFolder(app.nextcloudDestination()) } },
            onDone: { model.pop() }
        )
        .task { await start() }
        .onDisappear { connecting?.cancel() }
    }

    private func sharedSkipped(_ app: KeepApp?) -> AnyView? {
        guard let skipped = app?.nextcloudSharedSkipped(), !skipped.isEmpty else { return nil }
        return AnyView(VStack(alignment: .leading, spacing: 0) {
            ImportLabel("Shared with you, left out")
            ForEach(skipped, id: \.self) { Text($0).font(Theme.Text.data) }
        })
    }

    @ViewBuilder
    private var form: some View {
        switch connected {
        case nil: Color.clear
        case false?: connectView
        case true?: browseView
        }
    }

    private func start() async {
        guard let app = model.app else { return }
        let state = await (app.nextcloudConnected(), app.nextcloudAccount())
        connected = state.0
        account = state.1
        if state.0 { await open([]) }
    }

    // MARK: connecting

    private var connectView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.lg) {
                Text("Bunkerli Drive signs in through your browser: you log in to Nextcloud there and allow access, and Nextcloud gives Bunkerli Drive a password of its own that you can revoke any time. Your Nextcloud password never reaches Bunkerli Drive.")
                    .font(Theme.Text.body).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
                AppTextField(text: $server, placeholder: "Nextcloud address, e.g. cloud.example.com", plain: true) { if connecting == nil { Task { await connect() } } }
                if let connectError { Text(connectError).font(Theme.Text.caption).foregroundStyle(Theme.alert) }
            }
            .pageBox()
        }
    }

    @ViewBuilder
    private var connectFooter: some View {
        if connecting == nil {
            PillButton(label: "Connect", fullWidth: isPhone) { Task { await connect() } }
        } else {
            HStack(spacing: Theme.Space.md) {
                Text("Waiting for you to allow access in the browser…").font(Theme.Text.row)
                if let loginUrl { PillButton(label: "Open the browser again", kind: .secondary) { openURL(loginUrl) } }
                PillButton(label: "Cancel", kind: .tertiary) { cancelConnect() }
            }
        }
    }

    private func connect() async {
        guard let app = model.app else { return }
        let address = server.trimmingCharacters(in: .whitespaces)
        if address.isEmpty { connectError = "Enter your Nextcloud’s address."; return }
        let ticket = WorkTicket()
        connecting = ticket
        connectError = nil
        do {
            let url = try await app.nextcloudStartLogin(server: address)
            guard connecting === ticket else { return }
            loginUrl = URL(string: url)
            if let loginUrl { openURL(loginUrl) }
            _ = try await app.nextcloudFinishLogin(ticket: ticket)
            guard connecting === ticket else { return }
            connecting = nil
            loginUrl = nil
            connected = true
            account = await app.nextcloudAccount()
            await open([])
        } catch {
            guard connecting === ticket else { return }
            connecting = nil
            loginUrl = nil
            if case ApiError.Cancelled = error { return }
            let text = SessionModel.describe(error)
            connectError = text.hasPrefix("Couldn") ? text : "Couldn’t connect: \(text)"
        }
    }

    private func cancelConnect() {
        connecting?.cancel()
        connecting = nil
        loginUrl = nil
    }

    private func disconnect() async {
        guard let app = model.app else { return }
        let ok = await model.confirm(title: "Disconnect from Nextcloud?",
                                     message: "Bunkerli Drive’s access to \(account ?? "your account") is revoked. Files already imported stay in Bunkerli Drive.",
                                     confirmLabel: "Disconnect", destructive: true)
        guard ok else { return }
        try? await app.nextcloudDisconnect()
        connected = false
        account = nil
        listing = .loading
        folder = []
        excluded = []
    }

    private func openURL(_ url: URL) {
        #if os(macOS)
        NSWorkspace.shared.open(url)
        #else
        UIApplication.shared.open(url)
        #endif
    }

    // MARK: browsing

    private static func key(_ path: [String]) -> String { path.joined(separator: "/") }

    /// The exclusions that apply to importing `folder`: those inside it.
    private var leftOut: [String] {
        let prefix = folder.isEmpty ? "" : Self.key(folder) + "/"
        return excluded.filter { $0.hasPrefix(prefix) }.sorted()
    }

    /// Whether `path` is imported whole (true), left out (false) or only partly (nil).
    private func includedState(_ path: [String]) -> Bool? {
        let key = Self.key(path)
        if excluded.contains(key) { return false }
        return excluded.contains { $0.hasPrefix(key + "/") } ? nil : true
    }

    private func include(_ path: [String]) {
        let key = Self.key(path)
        excluded.remove(key)
        excluded = excluded.filter { !$0.hasPrefix(key + "/") }
    }

    private func toggleFolder(_ path: [String]) {
        let wasIncluded = includedState(path) == true
        include(path)
        if wasIncluded { excluded.insert(Self.key(path)) }
    }

    private var importable: [NextcloudEntryInfo] {
        guard case .loaded(let entries) = listing else { return [] }
        return entries.filter { $0.isDir && !$0.sharedWithMe }
    }

    private var allState: Bool? {
        let states = Set(importable.map { includedState($0.path) })
        return states.count == 1 ? states.first! : nil
    }

    private func toggleAll() {
        let everything = allState == true
        for entry in importable {
            include(entry.path)
            if everything { excluded.insert(Self.key(entry.path)) }
        }
    }

    private func open(_ path: [String]) async {
        guard let app = model.app else { return }
        folder = path
        listing = .loading
        do {
            let entries = try await app.nextcloudList(folder: path)
            guard folder == path else { return }
            listing = .loaded(entries)
        } catch {
            guard folder == path else { return }
            listing = .failed(SessionModel.describe(error))
        }
    }

    private func openLater(_ path: [String]) {
        Task { await open(path) }
    }

    private var browseView: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let account { Text(account.replacingOccurrences(of: "@", with: " on ")).font(Theme.Text.caption).padding(.horizontal, Theme.Space.xxl).padding(.top, Theme.Space.xxl).padding(.bottom, Theme.Space.md) }
            HStack(spacing: Theme.Space.sm) {
                if !folder.isEmpty {
                    MacIconButton(symbol: "arrow.up", label: "Up to the enclosing folder") { Task { await open(Array(folder.dropLast())) } }
                }
                Text(folder.isEmpty ? "All files" : folder.joined(separator: " / ")).font(Theme.Text.row).lineLimit(1)
            }
            .padding(.horizontal, Theme.Space.xxl)
            if importable.count > 1 {
                HStack(spacing: Theme.Space.sm) {
                    FolderCheck(state: allState, label: allState == true ? "Leave out all folders" : "Include all folders", toggle: toggleAll)
                    Text("All folders").font(Theme.Text.caption)
                }
                .padding(.horizontal, Theme.Space.xxl - 6)
            }
            Spacer().frame(height: Theme.Space.sm)
            switch listing {
            case .loading: Color.clear
            case .failed(let error): MessageState(text: error)
            case .loaded(let entries) where entries.isEmpty: MessageState(symbol: "folder", text: "This folder is empty")
            case .loaded(let entries):
                List {
                    ForEach(entries, id: \.path) { entry in
                        let canImport = entry.isDir && !entry.sharedWithMe
                        EntryRow(entry: entry, included: canImport ? includedState(entry.path) : true,
                                 toggle: canImport ? { toggleFolder(entry.path) } : nil,
                                 open: canImport ? { openLater(entry.path) } : nil)
                            .listRowInsets(EdgeInsets(top: 0, leading: Theme.Space.xxl - 6, bottom: 0, trailing: Theme.Space.xxl))
                            .listRowBackground(Color.clear)
                    }
                }
                .listStyle(.plain).scrollContentBackground(.hidden)
            }
        }
    }

    private var browseFooter: some View {
        HStack(spacing: Theme.Space.sm) {
            if !leftOut.isEmpty {
                PillButton(label: "\(leftOut.count) folder\(leftOut.count == 1 ? "" : "s") left out · Include all", kind: .tertiary) { excluded.subtract(leftOut) }
            }
            PillButton(label: folder.isEmpty ? "Import everything" : "Import “\(folder.last!)”", enabled: { if case .loaded = listing { true } else { false } }()) { Task { await begin() } }
        }
    }

    private func begin() async {
        guard let app = model.app else { return }
        let what = folder.isEmpty ? "everything in Nextcloud" : "“\(folder.last!)”"
        let into = (["Nextcloud"] + (folder.last.map { [$0] } ?? [])).joined(separator: "/")
        let count = leftOut.count
        let ok = await model.confirm(title: "Import \(what)?",
                                     message: "Its files are copied into Files/\(into), keeping their folders, as one version. \(count == 0 ? "" : "\(count) folder\(count == 1 ? " is" : "s are") left out. ")Files others shared with you are left out. It keeps going while you use the rest of Bunkerli Drive, and carries on where it left off if the app is closed.",
                                     confirmLabel: "Import")
        guard ok else { return }
        let (source, left) = (folder, leftOut.map { $0.split(separator: "/").map(String.init) })
        do {
            try await app.nextcloudBegin(source: source, excluded: left)
            excluded = []
            model.imports.reload()
        } catch {
            model.toast(SessionModel.describe(error))
        }
    }
}

/// A tick box: ticked when included, a dash when only some of what is inside is, empty when left
/// out (`_FolderCheck`).
private struct FolderCheck: View {
    let state: Bool?
    let label: String
    let toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            Image(systemName: state == true ? "checkmark.circle.fill" : state == nil ? "minus.circle.fill" : "circle")
                .font(.app(size: 18)).foregroundStyle(state == false ? Theme.hairlineStrong : Theme.cipher)
                .frame(width: 34, height: 34).contentShape(Rectangle())
        }
        .buttonStyle(.plain).help(label).accessibilityLabel(label)
    }
}

private struct EntryRow: View {
    let entry: NextcloudEntryInfo
    let included: Bool?
    let toggle: (() -> Void)?
    let open: (() -> Void)?

    var body: some View {
        let detail = entry.sharedWithMe ? "Shared with you · not imported" : formatBytes(Int64(entry.size))
        let faded = entry.sharedWithMe || included == false
        HStack(spacing: Theme.Space.sm) {
            if let toggle {
                FolderCheck(state: included, label: included == false ? "Include “\(entry.name)”" : "Leave out “\(entry.name)”", toggle: toggle)
            } else {
                Spacer().frame(width: 34)
            }
            HStack(spacing: Theme.Space.md) {
                Image(systemName: entry.isDir ? "folder" : "doc").font(.app(size: 17))
                    .foregroundStyle(faded ? Theme.inkFaint : entry.isDir ? folderColor : Theme.inkDim)
                Text(entry.name).font(Theme.Text.body).foregroundStyle(faded ? Theme.inkFaint : Color.primary).lineLimit(1)
                Spacer(minLength: Theme.Space.sm)
                Text(detail).font(Theme.Text.data).foregroundStyle(Theme.inkDim)
                if open != nil { Image(systemName: "chevron.right").font(.app(size: 12)).foregroundStyle(Theme.inkFaint) }
            }
            .padding(.vertical, Theme.Space.md)
            .contentShape(Rectangle())
            .onTapGesture { open?() }
            .help(open == nil ? "" : "Open “\(entry.name)”")
            .accessibilityLabel(open == nil ? "\(entry.name), \(detail)" : "Folder \(entry.name), \(detail)")
        }
    }
}
