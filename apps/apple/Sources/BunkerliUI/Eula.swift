#if os(macOS)
import AppKit
#endif
import BunkerliKit
import SwiftUI

/// The core's end-user licence agreement, read once off the main thread.
enum EulaText {
    case loading
    case loaded(EulaInfo)

    static func load() async -> EulaInfo {
        await Task.detached(priority: .userInitiated) { eula() }.value
    }
}

private struct EulaBody: View {
    let eula: EulaInfo

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            ForEach(Array(eula.sections.enumerated()), id: \.offset) { _, section in
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    if !section.heading.isEmpty { Text(section.heading).font(Theme.Text.row.weight(.semibold)) }
                    ForEach(Array(section.paragraphs.enumerated()), id: \.offset) { _, paragraph in
                        Text(paragraph).font(Theme.Text.row).foregroundStyle(section.heading.isEmpty ? Theme.inkDim : .primary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Covers the app until this device has accepted the current version of the agreement
/// (`eulaAcceptedVersion`): before sign-in, and again at launch after a new version. Dev runs with
/// `--no-welcome` (the UI tests) skip it.
public struct EulaGate<Content: View>: View {
    @AppStorage("eulaAcceptedVersion") private var accepted = 0
    @State private var text = EulaText.loading
    private let content: Content

    public init(@ViewBuilder content: () -> Content) {
        self.content = content()
    }

    private var pending: EulaInfo? {
        guard case .loaded(let eula) = text, Int(eula.version) > accepted, !(DevArgs.isDev && DevArgs.all.contains("--no-welcome")) else { return nil }
        return eula
    }

    public var body: some View {
        ZStack {
            content.accessibilityHidden(pending != nil)
            if let eula = pending {
                Color.black.opacity(0.35).ignoresSafeArea()
                AppDialog(width: 560) {
                    DialogTitle(eula.title)
                    ScrollView {
                        DialogPadding { EulaBody(eula: eula) }
                    }
                    .frame(maxHeight: 520)
                    DialogPadding {
                        HStack(spacing: Theme.Space.sm) {
                            #if os(macOS)
                            PillButton(label: "Quit", kind: .secondary, fullWidth: true) { NSApp.terminate(nil) }
                            #endif
                            PillButton(label: "I agree", fullWidth: true) { accepted = Int(eula.version) }
                                .accessibilityIdentifier("eula.agree")
                        }
                    }
                }
                .padding(Theme.Space.xxl)
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: pending?.version)
        .task { text = .loaded(await EulaText.load()) }
    }
}

/// The agreement, read only, from Settings.
public struct EulaScreen: View {
    public let back: () -> Void
    @State private var text = EulaText.loading

    public init(back: @escaping () -> Void) {
        self.back = back
    }

    public var body: some View {
        Screen {
            Header(title: "Licence agreement", back: back) { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if case .loaded(let eula) = text {
                        EulaBody(eula: eula).padding(.vertical, Theme.Space.lg)
                    }
                }
                .pageBox()
                #if os(iOS)
                .containerRelativeFrame(.horizontal)
                #endif
            }
        }
        .task { text = .loaded(await EulaText.load()) }
    }
}
