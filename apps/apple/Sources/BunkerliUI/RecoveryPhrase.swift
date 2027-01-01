import BunkerliKit
import SwiftUI

/// Makes a recovery phrase: asks for the password (or, right after an account is made, offers to
/// make one with the password just chosen), then makes it, staying open while it works so a wrong
/// password can be typed again. Answers the 12 words.
struct RecoveryPhraseMakeDialog: View {
    let core: VaultCore
    /// Known right after the account was made; otherwise asked for.
    let knownPassword: String?
    let replacing: Bool
    let done: ([String]?) -> Void
    @State private var password = ""
    @State private var attempt: Attempt?
    @State private var error: String?

    private struct Attempt: Equatable {
        let id = UUID()
        let password: String
    }

    private var title: String {
        if knownPassword != nil { return "Make a recovery phrase?" }
        return replacing ? "Replace recovery phrase" : "Make a recovery phrase"
    }

    private var note: String {
        if knownPassword != nil { return "12 words that get you back into your vault if you forget your password." }
        return replacing ? "Your current phrase stops working." : "Enter your password to make one."
    }

    var body: some View {
        AppDialog {
            DialogTitle(title)
            if knownPassword == nil {
                DialogPadding { AppTextField(text: $password, placeholder: "Password", autofocus: true, secret: true, submit: submit) }
            }
            DialogPadding {
                Text(error ?? note)
                    .font(Theme.Text.caption).foregroundStyle(error == nil ? Theme.inkDim : Theme.alert)
                    .fixedSize(horizontal: false, vertical: true)
            }
            DialogButtons(confirmLabel: attempt == nil ? (knownPassword == nil ? "Make" : "Make one") : "Making…", confirm: attempt == nil ? submit : nil, cancelLabel: knownPassword == nil ? "Cancel" : "Not now") {
                if attempt == nil { done(nil) }
            }
        }
        .task(id: attempt) {
            guard let attempt else { return }
            let core = core
            do {
                let words = try await core.createRecoveryPhrase(password: attempt.password)
                guard !Task.isCancelled else { return }
                done(words)
            } catch {
                guard !Task.isCancelled else { return }
                let text = SessionModel.describe(error)
                self.error = SessionModel.isWrongPassword(error) ? "That isn't your password." : "Couldn't make it: \(text)"
                self.attempt = nil
            }
        }
    }

    private func submit() {
        guard attempt == nil else { return }
        let typed = knownPassword ?? password
        if typed.isEmpty {
            error = "Enter your password."
            return
        }
        error = nil
        attempt = Attempt(password: typed)
    }
}

/// The 12 words, shown once: numbered in a grid, with Copy and a warning. Only its button closes it.
public struct RecoveryWordsDialog: View {
    let words: [String]
    let done: (Bool?) -> Void
    @State private var copied = false

    public init(words: [String], done: @escaping (Bool?) -> Void) {
        self.words = words
        self.done = done
    }

    private let columns = Array(repeating: GridItem(.flexible(), spacing: Theme.Space.sm, alignment: .leading), count: 3)

    public var body: some View {
        AppDialog(width: 440) {
            DialogTitle("Your recovery phrase")
            DialogPadding {
                Label {
                    Text("Write these words down and keep them safe. Anyone with them can open your vault. They won't be shown again.")
                        .fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "exclamationmark.triangle")
                }
                .font(Theme.Text.caption).foregroundStyle(Theme.alert)
            }
            DialogPadding {
                LazyVGrid(columns: columns, alignment: .leading, spacing: Theme.Space.sm) {
                    ForEach(Array(words.enumerated()), id: \.offset) { index, word in
                        HStack(spacing: 6) {
                            Text("\(index + 1)").font(Theme.Text.data).foregroundStyle(Theme.inkFaint).frame(minWidth: 18, alignment: .trailing)
                            Text(word).font(.app(size: 14, design: .monospaced)).lineLimit(1).minimumScaleFactor(0.7)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
                .padding(Theme.Space.md)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.sunken))
                .textSelection(.enabled)
                .accessibilityIdentifier("recovery.words")
            }
            DialogPadding {
                HStack(spacing: Theme.Space.sm) {
                    PillButton(label: copied ? "Copied" : "Copy", kind: .secondary) {
                        copyToPasteboard(words.joined(separator: " "))
                        copied = true
                    }
                    .frame(maxWidth: .infinity)
                    PillButton(label: "I've saved it") { done(true) }.frame(maxWidth: .infinity)
                }
            }
        }
    }
}

public extension SessionModel {
    /// Settings' "Recovery phrase": asks for the password, makes a new phrase (replacing any) and
    /// shows its words. Whether one was made.
    func makeRecoveryPhrase(replacing: Bool) async -> Bool {
        guard let core else { return false }
        let words: [String]? = await present(dismissible: false) { done in RecoveryPhraseMakeDialog(core: core, knownPassword: nil, replacing: replacing, done: done) }
        guard let words else { return false }
        await showRecoveryWords(words)
        return true
    }

    /// Right after an account is made: offers a recovery phrase, made with the password just chosen.
    func offerRecoveryPhrase(password: String) async {
        guard let core else { return }
        let words: [String]? = await present(dismissible: false) { done in RecoveryPhraseMakeDialog(core: core, knownPassword: password, replacing: false, done: done) }
        guard let words else { return }
        await showRecoveryWords(words)
    }

    private func showRecoveryWords(_ words: [String]) async {
        let _: Bool? = await present(dismissible: false) { done in RecoveryWordsDialog(words: words, done: done) }
    }
}

public extension RecoveryPhraseCheck {
    /// What to tell someone who typed this phrase; nil when it is a phrase.
    var problem: String? {
        switch self {
        case .valid: nil
        case .wordCount(let count): "A recovery phrase has 12 words; that's \(count)."
        case .unknownWord(let position, let word): "Word \(position), “\(word)”, isn't a recovery phrase word."
        case .checksum: "Those words aren't your recovery phrase. Check each one and their order."
        }
    }
}
