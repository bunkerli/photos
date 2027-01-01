import BunkerliKit
import SwiftUI

/// Which mirror the form edits: a new one, or the one in a slot.
public enum MirrorFormTarget: Hashable {
    case add
    case change(String)
}

/// Where a mirror is: adds one, or changes it (`MirrorFormScreen`). Nothing is saved until the
/// store has been tried (its keys work and a small probe object can be written).
public struct MirrorFormScreen: View {
    public let model: SessionModel
    public let target: MirrorFormTarget
    @State private var endpoint = ""
    @State private var region = ""
    @State private var bucket = ""
    @State private var prefix = ""
    @State private var accessKey = ""
    @State private var secretKey = ""
    @State private var packKb: UInt32 = 64
    @State private var busy = false
    @State private var result: String?
    @State private var resultIsError = false
    @State private var missing: [String] = []

    public init(model: SessionModel, target: MirrorFormTarget) {
        self.model = model
        self.target = target
    }

    private static let packSizes: [UInt32] = [0, 64, 256, 1024, 4096, 16384]

    private var slot: String? {
        if case .change(let slot) = target { slot } else { nil }
    }

    private var entered: MirrorDestinationInfo {
        MirrorDestinationInfo(endpoint: endpoint, region: region, bucket: bucket, prefix: prefix, accessKey: accessKey, secretKey: secretKey, packKb: packKb)
    }

    public var body: some View {
        let ready = missing.isEmpty && !busy
        Screen(floating: false) {
            Header(title: slot == nil ? "Add a mirror" : "Change mirror", back: { model.pop() }) { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.sm) {
                    field("Endpoint", text: $endpoint, hint: "https://s3.example.com")
                    field("Region", text: $region, hint: "eu-central-1")
                    field("Bucket", text: $bucket, hint: "my-bucket")
                    field("Folder in the bucket", text: $prefix, hint: "Optional")
                    field("Access key ID", text: $accessKey, hint: "Access key ID")
                    field("Secret access key", text: $secretKey, hint: "Secret access key", secret: true)
                    packSize
                    if let result {
                        Text(result).font(Theme.Text.caption).foregroundStyle(resultIsError ? Theme.alert : Theme.inkDim)
                            .fixedSize(horizontal: false, vertical: true).padding(.top, Theme.Space.sm)
                            .accessibilityAddTraits(.updatesFrequently)
                    }
                    HStack(spacing: Theme.Space.sm) {
                        if isPhone {
                            PillButton(label: "Cancel", kind: .secondary, enabled: !busy) { model.pop() }
                            Spacer(minLength: 0)
                            PillButton(label: "Test", kind: .secondary, enabled: ready) { Task { await test() } }
                            PillButton(label: "Save", enabled: ready) { Task { await save() } }
                        } else {
                            PillButton(label: "Save", enabled: ready) { Task { await save() } }
                            PillButton(label: "Test", kind: .secondary, enabled: ready) { Task { await test() } }
                            PillButton(label: "Cancel", kind: .tertiary, enabled: !busy) { model.pop() }
                            Spacer(minLength: 0)
                        }
                    }
                    .padding(.top, Theme.Space.lg)
                }
                .pageBox()
                #if os(iOS)
                .containerRelativeFrame(.horizontal)
                #endif
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .onAppear(perform: load)
        .onChange(of: entered) { missing = mirrorMissing(input: entered) }
    }

    private func field(_ label: String, text: Binding<String>, hint: String, secret: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            if isPhone { Text(label).font(Theme.Text.caption) }
            AppTextField(text: text, placeholder: isPhone ? hint : (hint == "Optional" ? "\(label) (optional)" : label), secret: secret, plain: true)
                .accessibilityLabel(label)
        }
    }

    private var packSize: some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text("Pack size").font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
            HStack(spacing: 2) {
                ForEach(Self.packSizes, id: \.self) { kb in
                    Button { packKb = kb } label: {
                        Text(kb == 0 ? "Off" : kb >= 1024 ? "\(kb / 1024) MB" : "\(kb) KB")
                            .font(Theme.Text.control.weight(packKb == kb ? .medium : .regular))
                            .foregroundStyle(packKb == kb ? Theme.cipher : Color.primary)
                            .frame(maxWidth: .infinity).padding(.vertical, 6).frame(minHeight: 32)
                            .background(RoundedRectangle(cornerRadius: Theme.Radius.s - 2).fill(packKb == kb ? Theme.cipherDim : .clear))
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(kb == 0 ? "Do not pack small files" : "Pack small files into packs of \(kb >= 1024 ? "\(kb / 1024) megabytes" : "\(kb) kilobytes")")
                    .accessibilityAddTraits(packKb == kb ? .isSelected : [])
                }
            }
            .padding(2).background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.hairline))
        }
        .padding(.top, Theme.Space.sm)
    }

    private func load() {
        if let slot, let d = model.sync.mirror(slot)?.destination {
            (endpoint, region, bucket, prefix, accessKey, secretKey, packKb) = (d.endpoint, d.region, d.bucket, d.prefix, d.accessKey, d.secretKey, d.packKb)
        }
        missing = mirrorMissing(input: entered)
    }

    private func say(_ text: String, error: Bool = false) {
        result = text
        resultIsError = error
    }

    private func test() async {
        guard let app = model.core else { return }
        busy = true
        result = nil
        let input = entered
        do {
            let held = try await app.mirrorTest(input: input)
            say(held == 0 ? "Works. The bucket has no mirror yet." : "Works. It holds \(held) \(held == 1 ? "version" : "versions") so far.")
        } catch {
            say(SessionModel.describeStore(error), error: true)
        }
        busy = false
    }

    private func save() async {
        guard let app = model.core else { return }
        let input = entered
        let except = slot
        if app.mirrorExists(input: input, except: except) {
            say("That store is already one of the mirrors.", error: true)
            return
        }
        busy = true
        result = nil
        do {
            _ = try await app.mirrorTest(input: input)
            if let except { try await app.mirrorChange(slot: except, input: input) } else { _ = try await app.mirrorAdd(input: input) }
            model.sync.reload()
            model.pop()
        } catch {
            Log.error("mirror: saving failed: \(SessionModel.describe(error))")
            say(SessionModel.describeStore(error), error: true)
        }
        busy = false
    }
}
