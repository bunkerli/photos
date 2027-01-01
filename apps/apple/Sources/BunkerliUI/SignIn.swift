import BunkerliKit
import SwiftUI

/// What the sign-in screen asks of the app's model: whether it is signing in, the last error,
/// the remembered accounts, and signing in, switching to one or adding another.
@MainActor
public protocol SignInHost: AnyObject {
    var signingIn: Bool { get }
    var signInError: String? { get set }
    var hasAccounts: Bool { get }
    var accounts: [SessionStore.Meta] { get }
    var currentAccount: String { get }
    func signIn(server: String, username: String, password: String, create: Bool, inviteCode: String?) async
    /// Gets back into an account with its recovery phrase, setting a new password.
    func recover(server: String, username: String, phrase: String, newPassword: String) async
    /// Opens a mirror read-only with its recovery phrase, without an account.
    func openMirror(_ destination: MirrorDestinationInfo, phrase: String) async
    func switchAccount(to id: String) async
    func addAccount()
}

/// "Switch user" (`showUserPicker`) as a menu hung from its row: the remembered users (name and
/// server, the current one checked) and "Add user".
public struct AccountMenu<Host: SignInHost, Label: View>: View {
    public let model: Host
    public let label: Label

    public init(model: Host, @ViewBuilder label: () -> Label) {
        self.model = model
        self.label = label()
    }

    public var body: some View {
        Menu {
            Section {
                ForEach(model.accounts, id: \.vaultId) { account in
                    Button {
                        Task { await model.switchAccount(to: account.vaultId) }
                    } label: {
                        SwiftUI.Label {
                            Text(account.username)
                            Text(URL(string: account.serverUrl)?.host ?? account.serverUrl)
                        } icon: {
                            Image(systemName: account.vaultId == model.currentAccount ? "checkmark" : "person.crop.circle")
                        }
                    }
                }
            }
            if !model.currentAccount.isEmpty {
                Button { model.addAccount() } label: { SwiftUI.Label("Add user", systemImage: "plus") }
            }
        } label: {
            label
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
    }
}

/// The sign-in screen (`connect_screen.dart`): royal blue fading darker downward under chains of
/// ciphertext, a chain ring round a lock, the app's name, and the account form on a raised card.
/// One screen signs in, creates an account, gets back in with the recovery phrase ("Forgot
/// password?": the phrase and a new password), and opens a mirror without the server (where it is
/// stored and the phrase). The server is the build's default one
/// (`BuildFlags.defaultServer`) unless a small button at the top right asks for another; debug
/// builds, and builds without a default server, always show the field.
public struct SignInView<Host: SignInHost>: View {
    public let model: Host
    public let appName: String
    @AppStorage("server") private var storedServer = ""
    @AppStorage("username") private var username = ""
    @State private var password = ""
    @State private var confirm = ""
    @State private var invite = ""
    @State private var phrase = ""
    @State private var endpoint = ""
    @State private var region = ""
    @State private var bucket = ""
    @State private var folder = ""
    @State private var accessKey = ""
    @State private var secretKey = ""
    @State private var mode = Mode.signIn
    @State private var customServer = false
    @State private var message: String?
    @FocusState private var focus: Field?

    private enum Field { case server, username, password, confirm, invite, phrase, endpoint, region, bucket, folder, accessKey, secretKey }
    private enum Mode { case signIn, create, recover, openMirror }

    private var creating: Bool { mode == .create }
    private var recovering: Bool { mode == .recover }
    private var openingMirror: Bool { mode == .openMirror }

    private static var minPasswordLength: Int { 8 }

    private var connecting: Bool { model.signingIn }
    private var isDebug: Bool {
        #if DEBUG
        true
        #else
        false
        #endif
    }
    private var defaultServer: String? { BuildFlags.defaultServer }
    private var showServer: Bool { isDebug || customServer || defaultServer == nil }
    private var server: Binding<String> {
        Binding(get: { storedServer.isEmpty ? (isDebug ? "http://127.0.0.1:5080" : defaultServer ?? "") : storedServer }, set: { storedServer = $0 })
    }
    private var error: String? { message ?? model.signInError }

    public init(model: Host, appName: String) {
        self.model = model
        self.appName = appName
    }

    public var body: some View {
        ZStack(alignment: .topTrailing) {
            ZStack {
                LinearGradient(
                    colors: [Color(platform: Theme.blend(Theme.primaryNS, 0.07, .white)), Color(platform: Theme.blend(Theme.primaryNS, 0.32, .black))],
                    startPoint: .top, endPoint: .bottom)
                CipherChainsBackground(color: .white)
            }
            .ignoresSafeArea()
            .contentShape(Rectangle())
            .onTapGesture { focus = nil }
            GeometryReader { space in
                ScrollView {
                    VStack(spacing: 0) {
                        if !openingMirror {
                            CipherChainRing(color: .white.opacity(0.85), diameter: 130) {
                                Circle().fill(.white.opacity(0.14)).overlay(Circle().strokeBorder(.white.opacity(0.55))).frame(width: 64, height: 64)
                                Image(systemName: "lock").font(.app(size: 24, weight: .light)).foregroundStyle(.white)
                            }
                            .padding(.bottom, 16)
                        }
                        Text(appName).font(.app(size: 21, weight: .medium)).foregroundStyle(.white)
                        form.padding(.top, 24)
                    }
                    .frame(maxWidth: 380)
                    .padding(.horizontal, isPhone ? Theme.Space.lg : 0)
                    .padding(.vertical, Theme.Space.lg)
                    .frame(maxWidth: .infinity, minHeight: space.size.height)
                    .contentShape(Rectangle())
                    .onTapGesture { focus = nil }
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollIndicators(.hidden)
                .scrollDismissesKeyboard(.interactively)
            }
            if !isDebug && defaultServer != nil && !openingMirror {
                serverButton.padding(12)
            }
        }
        #if os(macOS)
        .ignoresSafeArea()
        .modifier(ClearTitleBar())
        #endif
        .preferredColorScheme(nil)
    }

    /// Switches between the default server and one of your own.
    @ViewBuilder
    private var serverButton: some View {
        let label = customServer ? "Use the default server" : "Use a custom server"
        #if os(iOS)
        Button(action: toggleServer) {
            Image(systemName: "arrow.left.arrow.right").font(.app(size: 17, weight: .medium))
                .foregroundStyle(.white.opacity(customServer ? 1 : 0.75))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(label)
        #else
        MacIconButton(symbol: "arrow.left.arrow.right", label: label, tint: .white.opacity(customServer ? 1 : 0.75), action: toggleServer)
        #endif
    }

    private func toggleServer() {
        guard !connecting else { return }
        customServer.toggle()
        if !customServer { storedServer = "" }
        message = nil
    }

    private var form: some View {
        VStack(spacing: 0) {
            VStack(spacing: 12) {
                if openingMirror { mirrorFields } else { accountFields }
            }
            if let error {
                Text(error).font(.app(size: 13)).foregroundStyle(Theme.alert).multilineTextAlignment(.center).frame(maxWidth: .infinity).padding(.top, 12)
                    .accessibilityIdentifier("signin.error")
            }
            HStack {
                PillButton(label: mode == .signIn ? "Create account" : "Sign in", kind: .tertiary, enabled: !connecting) {
                    switchMode(to: mode == .signIn ? .create : .signIn)
                }
                if model.hasAccounts && !recovering && !openingMirror {
                    AccountMenu(model: model) {
                        PillButton(label: "Switch user", kind: .tertiary, enabled: !connecting) {}.allowsHitTesting(false)
                    }
                    .disabled(connecting)
                }
                Spacer()
                PillButton(label: submitLabel, kind: .primary, enabled: !connecting, action: connect)
                    .accessibilityIdentifier("signin.submit")
            }
            .padding(.top, 16)
            if mode == .signIn {
                Button("Forgot password? Use recovery phrase") { switchMode(to: .recover) }
                    .buttonStyle(.plain).font(.app(size: 13)).foregroundStyle(Theme.cipher)
                    .disabled(connecting)
                    .padding(.top, 14)
                    .accessibilityIdentifier("signin.recover")
                Button("Open a mirror with your recovery phrase") { switchMode(to: .openMirror) }
                    .buttonStyle(.plain).font(.app(size: 13)).foregroundStyle(Theme.cipher)
                    .disabled(connecting)
                    .padding(.top, 10)
                    .accessibilityIdentifier("signin.openMirror")
            }
        }
        .padding(20)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.l).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.l).strokeBorder(Theme.hairlineStrong))
    }

    @ViewBuilder
    private var accountFields: some View {
        if showServer { field("Server URL", text: server, focus: .server, id: "signin.server", submit: { focus = .username }) }
        field("Username", text: $username, focus: .username, id: "signin.username", submit: { focus = recovering ? .phrase : .password })
        if recovering { phraseField }
        field(recovering ? "New password" : "Password", text: $password, secure: true, focus: .password, id: "signin.password", submit: { mode == .signIn ? connect() : (focus = .confirm) })
        if mode != .signIn {
            field(recovering ? "Confirm new password" : "Confirm password", text: $confirm, secure: true, focus: .confirm, id: "signin.confirm", submit: { creating ? (focus = .invite) : connect() })
        }
        if creating {
            field("Invite code (if the server has one)", text: $invite, focus: .invite, id: "signin.invite", submit: connect)
        }
    }

    @ViewBuilder
    private var mirrorFields: some View {
        field("Endpoint", text: $endpoint, focus: .endpoint, id: "signin.mirror.endpoint", plain: true, submit: { focus = .region })
        field("Region", text: $region, focus: .region, id: "signin.mirror.region", plain: true, submit: { focus = .bucket })
        field("Bucket", text: $bucket, focus: .bucket, id: "signin.mirror.bucket", plain: true, submit: { focus = .folder })
        field("Folder in the bucket (optional)", text: $folder, focus: .folder, id: "signin.mirror.folder", plain: true, submit: { focus = .accessKey })
        field("Access key ID", text: $accessKey, focus: .accessKey, id: "signin.mirror.accessKey", plain: true, submit: { focus = .secretKey })
        field("Secret access key", text: $secretKey, secure: true, focus: .secretKey, id: "signin.mirror.secretKey", submit: { focus = .phrase })
        phraseField
    }

    private var submitLabel: String {
        switch mode {
        case .signIn: connecting ? "Signing in…" : "Sign in"
        case .create: connecting ? "Creating…" : "Create account"
        case .recover: connecting ? "Recovering…" : "Recover"
        case .openMirror: connecting ? "Opening…" : "Open mirror"
        }
    }

    private func switchMode(to next: Mode) {
        mode = next
        confirm = ""
        phrase = ""
        secretKey = ""
        message = nil
        model.signInError = nil
    }

    /// The 12 words, typed or pasted as they were written down.
    private var phraseField: some View {
        TextField("", text: $phrase, prompt: Text("Recovery phrase (12 words)"), axis: .vertical)
            .lineLimit(3...6)
            .textFieldStyle(.plain).font(.app(size: 14.5, design: .monospaced))
            .autocorrectionDisabled()
            #if os(iOS)
            .textInputAutocapitalization(.never)
            #endif
            .accessibilityIdentifier("signin.phrase")
            .focused($focus, equals: .phrase)
            .disabled(connecting)
            .padding(.horizontal, 12).padding(.vertical, 10).frame(minHeight: 40)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.raised))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.s).strokeBorder(Theme.hairline))
    }

    private func connect() {
        guard !connecting else { return }
        if recovering {
            recover()
            return
        }
        if openingMirror {
            openMirror()
            return
        }
        let serverUrl = showServer ? Self.withScheme(server.wrappedValue.trimmingCharacters(in: .whitespaces)) : defaultServer ?? ""
        let name = username.trimmingCharacters(in: .whitespaces)
        let code = invite.trimmingCharacters(in: .whitespaces)
        message = nil
        if serverUrl.isEmpty || name.isEmpty || password.isEmpty {
            message = showServer ? "Server, username, and password are all required." : "Username and password are both required."
            return
        }
        if creating {
            if password.count < Self.minPasswordLength { message = "Use at least \(Self.minPasswordLength) characters for the password."; return }
            if password != confirm { message = "The passwords don't match."; return }
        }
        Task { await model.signIn(server: serverUrl, username: name, password: password, create: creating, inviteCode: code.isEmpty ? nil : code) }
    }

    private func recover() {
        let serverUrl = showServer ? Self.withScheme(server.wrappedValue.trimmingCharacters(in: .whitespaces)) : defaultServer ?? ""
        let name = username.trimmingCharacters(in: .whitespaces)
        let (typed, newPassword) = (phrase, password)
        message = nil
        if serverUrl.isEmpty || name.isEmpty || typed.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            message = showServer ? "Server, username, and recovery phrase are all required." : "Username and recovery phrase are both required."
            return
        }
        if newPassword.count < Self.minPasswordLength { message = "Use at least \(Self.minPasswordLength) characters for the new password."; return }
        if newPassword != confirm { message = "The passwords don't match."; return }
        Task {
            let problem = await checkRecoveryPhrase(phrase: typed).problem
            if let problem {
                message = problem
                return
            }
            await model.recover(server: serverUrl, username: name, phrase: typed, newPassword: newPassword)
        }
    }

    private func openMirror() {
        let destination = MirrorDestinationInfo(endpoint: endpoint, region: region, bucket: bucket, prefix: folder, accessKey: accessKey, secretKey: secretKey, packKb: 0)
        let typed = phrase
        message = nil
        if !mirrorMissing(input: destination).isEmpty {
            message = "Endpoint, region, bucket, and both keys are all required."
            return
        }
        Task {
            let problem = await checkRecoveryPhrase(phrase: typed).problem
            if let problem {
                message = problem
                return
            }
            await model.openMirror(destination, phrase: typed)
        }
    }

    private static func withScheme(_ text: String) -> String { text.isEmpty || text.contains("://") ? text : "https://\(text)" }

    @ViewBuilder
    private func field(_ placeholder: String, text: Binding<String>, secure: Bool = false, focus field: Field, id: String, plain: Bool = false, submit: @escaping () -> Void) -> some View {
        Group {
            if secure { SecureField("", text: text, prompt: Text(placeholder)) } else { TextField("", text: text, prompt: Text(placeholder)) }
        }
        .textFieldStyle(.plain).font(.app(size: 14.5))
        .autocorrectionDisabled(plain)
        #if os(iOS)
        .textInputAutocapitalization(plain ? .never : nil)
        #endif
        .accessibilityIdentifier(id)
        .focused($focus, equals: field)
        .onSubmit(submit)
        .disabled(connecting)
        .padding(.horizontal, 12).padding(.vertical, 10).frame(minHeight: 40)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.s).strokeBorder(Theme.hairline))
    }
}

#if os(macOS)
/// The sign-in screen runs to the window's top edge: the title bar over it shows no background
/// and no title, only the window buttons.
private struct ClearTitleBar: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 15.0, *) {
            content
                .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
                .toolbar(removing: .title)
        } else {
            content.toolbarBackground(.hidden, for: .windowToolbar)
        }
    }
}
#endif
