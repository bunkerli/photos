import BunkerliUI
import BunkerliKit
import SwiftUI

/// Imports an Immich library into the open vault (`ImmichImportScreen`): connect, then choose what
/// to bring in. Safe to run again: whatever is already imported is recognised and skipped. The run
/// belongs to the core, so leaving this screen leaves it going.
struct ImmichImportScreen: View {
    let model: PhotosModel
    @State private var url = ""
    @State private var apiKey = ""
    @State private var email = ""
    @State private var password = ""
    @State private var pin = ""
    @State private var authMode = 0
    @State private var timeline = true
    @State private var archived = true
    @State private var albums = true
    @State private var hidden = false
    @State private var workers = 10
    @State private var albumList: [ImmichAlbumInfo]?
    @State private var albumError: String?
    @State private var picked: Set<String> = []
    @State private var error: String?
    @State private var checking = false
    @State private var step = 0
    @State private var who: String?
    @State private var loadingAlbums: Task<Void, Never>?
    @State private var retryError: String?

    private var imports: ImportsModel { model.imports }
    private var host: String { host(of: url.trimmingCharacters(in: .whitespaces)) }

    private func host(of server: String) -> String {
        let rest = server.components(separatedBy: "://").last ?? server
        let name = rest.split(whereSeparator: { "/:?#".contains($0) }).first.map(String.init) ?? ""
        return name.isEmpty ? server : name
    }

    private var wantsLocked: Bool { authMode == 1 && !pin.trimmingCharacters(in: .whitespaces).isEmpty }
    private var albumsWanted: Bool { albums && (albumList == nil || !picked.isEmpty) }
    private var allEligibleOn: Bool { timeline && archived && albums && (!wantsLocked || hidden) }
    private var nothingChosen: Bool { !timeline && !archived && !albumsWanted && !(wantsLocked && hidden) }

    var body: some View {
        let state = imports.open
        let title = state.map { $0.stage == "idle" ? idleTitle : "immich@\(model.app?.immichHost() ?? host)" } ?? idleTitle
        ImportScreen(model: model.session, owner: "immich", idleTitle: title, form: { step == 0 ? AnyView(connectForm) : AnyView(scopeForm) },
                     footer: AnyView(step == 0
                        ? PillButton(label: checking ? "Connecting…" : "Continue", enabled: !checking, fullWidth: isPhone) { connect() }
                        : PillButton(label: "Start import", enabled: !nothingChosen, fullWidth: isPhone) { begin() }),
                     onBack: { back() }, retry: retry)
            .task {
                guard let app = model.app, let saved = try? await app.immichSaved() else { return }
                if url.isEmpty { url = saved.serverUrl }
                if apiKey.isEmpty { apiKey = saved.apiKey }
                if email.isEmpty { email = saved.email }
            }
            .onDisappear {
                loadingAlbums?.cancel()
                if step == 1 { model.app?.immichDisconnect() }
            }
    }

    private var idleTitle: String { step == 1 ? "immich@\(host)" : "Import from Immich" }

    private func back() {
        if step == 1 {
            loadingAlbums?.cancel()
            step = 0
        } else {
            model.pop()
        }
    }

    // MARK: step 1

    /// Signs in and confirms the server is reachable, then moves to the what-to-import step.
    /// Nothing is imported yet.
    private func connect() {
        let server = url.trimmingCharacters(in: .whitespaces)
        if server.isEmpty { error = "Enter the address of your Immich server."; return }
        if authMode == 0 && apiKey.trimmingCharacters(in: .whitespaces).isEmpty { error = "Enter an API key."; return }
        if authMode == 1 && (email.trimmingCharacters(in: .whitespaces).isEmpty || password.isEmpty) { error = "Enter your Immich email and password."; return }
        guard let app = model.app else { return }
        checking = true
        error = nil
        let request = ImmichConnectInfo(serverUrl: server, mode: authMode == 0 ? "key" : "login", apiKey: apiKey.trimmingCharacters(in: .whitespaces), email: email.trimmingCharacters(in: .whitespaces),
                                        password: password, pin: wantsLocked ? pin.trimmingCharacters(in: .whitespaces) : nil)
        Task {
            do {
                let name = try await app.immichConnect(request: request)
                who = name
                albumList = nil
                albumError = nil
                // A "Hidden" chosen on an earlier attempt only ever meant something with a PIN.
                if !wantsLocked { hidden = false }
                step = 1
                loadAlbums(app)
            } catch {
                self.error = "Could not connect: \(PhotosModel.describe(error))"
            }
            checking = false
        }
    }

    private func loadAlbums(_ app: PhotosApp) {
        loadingAlbums?.cancel()
        loadingAlbums = Task {
            do {
                let list = try await app.immichAlbums()
                guard !Task.isCancelled else { return }
                albumList = list
                picked = Set(list.map(\.id))
            } catch {
                if !Task.isCancelled { albumError = PhotosModel.describe(error) }
            }
        }
    }

    private var connectForm: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Copies your photos, videos, live photos, favorites and albums into this vault. It is safe to run again: anything already imported is skipped.")
                .font(Theme.Text.row).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
            ImportLabel("Server")
            AppTextField(text: $url, placeholder: "https://immich.example.com", plain: true)
            ImportLabel("Sign in with")
            FlatSegments(labels: ["API key", "Email and password"], index: authMode, fill: isPhone) { authMode = $0 }
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                if authMode == 0 {
                    AppTextField(text: $apiKey, placeholder: "API key", secret: true, plain: true)
                } else {
                    AppTextField(text: $email, placeholder: "Email", plain: true)
                    AppTextField(text: $password, placeholder: "Password", secret: true, plain: true)
                    AppTextField(text: $pin, placeholder: "Locked folder PIN (optional)", secret: true, plain: true)
                    Text("With a PIN, the locked folder becomes a separate \"Hidden\" library. An API key can't open it.")
                        .font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.top, Theme.Space.md)
            if let error { Text(error).font(Theme.Text.row).foregroundStyle(Theme.alert).padding(.top, Theme.Space.lg).fixedSize(horizontal: false, vertical: true) }
        }
    }

    // MARK: step 2

    private func begin() {
        guard let app = model.app else { return }
        let some = albumsWanted && albumList != nil && picked.count < (albumList?.count ?? 0)
        let request = ImmichBeginInfo(
            serverUrl: url.trimmingCharacters(in: .whitespaces), timeline: timeline, archived: archived, locked: wantsLocked && hidden, albums: albumsWanted,
            albumIds: some ? Array(picked) : nil, albumNames: some ? (albumList ?? []).filter { picked.contains($0.id) }.map(\.name) : nil,
            pin: wantsLocked && hidden ? pin.trimmingCharacters(in: .whitespaces) : nil, workers: UInt32(workers))
        Task {
            do {
                try await app.immichBegin(request: request)
                step = 0
                imports.reload()
            } catch {
                model.toast("Couldn't start the import: \(PhotosModel.describe(error))")
            }
        }
    }

    private func retry() async -> Bool {
        guard let app = model.app, let id = imports.open?.lastRecord?.id else { return false }
        return (try? await app.importRetry(owner: "immich", recordId: id)) ?? false
    }

    private func toggle(_ id: String, _ on: Bool) {
        if on { picked.insert(id) } else { picked.remove(id) }
    }

    private var scopeForm: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Connected as \(who ?? ""). Choose what to bring in.").font(Theme.Text.row).foregroundStyle(Theme.inkDim)
            ImportLabel("Everything")
            SettingsSwitchRow(title: "All", subtitle: "Timeline, archive, albums, and the locked folder if a PIN was given.", value: Binding(get: { allEligibleOn }, set: { v in
                timeline = v; archived = v; albums = v
                if wantsLocked { hidden = v }
            }))
            ImportLabel("Or pick")
            SettingsSwitchRow(title: "Timeline", subtitle: "The main library: everything that is not archived or locked.", value: $timeline)
            SettingsSwitchRow(title: "Archive", subtitle: "Archived items become a separate \"Archived\" library, kept out of the main timeline.", value: $archived)
            SettingsSwitchRow(title: "Albums", subtitle: "Recreated as albums, with their photos brought in if they are not already.", value: $albums)
            if albums { albumPicker }
            SettingsSwitchRow(title: "Hidden", subtitle: wantsLocked ? "The locked folder, into a separate \"Hidden\" library." : "Needs the locked-folder PIN: go back and sign in with email and password, then enter it.",
                              value: Binding(get: { hidden && wantsLocked }, set: { hidden = $0 })).disabled(!wantsLocked)
            WorkersSlider(value: workers, max: 32) { workers = $0 }
        }
    }

    @ViewBuilder
    private var albumPicker: some View {
        if let albumList {
            if albumList.isEmpty {
                Text("This server has no albums.").font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).padding(.top, Theme.Space.sm)
            } else {
                VStack(alignment: .leading, spacing: Theme.Space.sm) {
                    HStack {
                        Text("\(picked.count) of \(albumList.count) albums").font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                        Spacer()
                        PillButton(label: "All", kind: .tertiary) { picked = Set(albumList.map(\.id)) }
                        PillButton(label: "None", kind: .tertiary) { picked = [] }
                    }
                    ItemGroup {
                        ForEach(albumList, id: \.id) { album in
                            InteractiveItem(action: { toggle(album.id, !picked.contains(album.id)) }) {
                                HStack {
                                    Text("\(album.name) · \(album.assetCount)").font(Theme.Text.row).lineLimit(1)
                                    Spacer(minLength: Theme.Space.md)
                                    Toggle("", isOn: Binding(get: { picked.contains(album.id) }, set: { toggle(album.id, $0) })).labelsHidden().toggleStyle(.switch).controlSize(.small)
                                }
                                .padding(.vertical, Theme.Space.md)
                            }
                        }
                    }
                }
                .padding(.top, Theme.Space.sm)
            }
        } else {
            Text(albumError.map { "Could not list the albums (\($0)), so all of them will be imported." } ?? "Reading albums…").font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).padding(.top, Theme.Space.sm)
        }
    }
}
