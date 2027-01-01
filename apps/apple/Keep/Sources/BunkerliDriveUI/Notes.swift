import BunkerliDriveKit
import BunkerliKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// The notes as the core last listed them, split for the two groups off the main thread.
struct NotesSnapshot {
    var pinned: [NoteRowInfo] = []
    var others: [NoteRowInfo] = []
    var byId: [String: NoteRowInfo] = [:]
    var first: String?

    init(_ rows: [NoteRowInfo]) {
        first = rows.first?.id
        for row in rows {
            if row.pinned { pinned.append(row) } else { others.append(row) }
            byId[row.id] = row
        }
    }
}

enum NotesList {
    case loading
    case loaded(NotesSnapshot)

    func row(_ id: String) -> NoteRowInfo? {
        if case .loaded(let s) = self { return s.byId[id] }
        return nil
    }

    var first: String? {
        if case .loaded(let s) = self { return s.first }
        return nil
    }
}

enum NoteText {
    case loading
    case loaded(String)
    case failed(String)
}

/// The note open in an editor: its text as loaded, and its own undo history.
@MainActor
@Observable
final class NoteEditing {
    let id: String
    var text = NoteText.loading
    private(set) var canUndo = false
    private(set) var canRedo = false
    @ObservationIgnored let undo = UndoManager()
    @ObservationIgnored private var observers: [NSObjectProtocol] = []

    init(id: String) {
        self.id = id
        let names: [Notification.Name] = [.NSUndoManagerDidCloseUndoGroup, .NSUndoManagerDidUndoChange, .NSUndoManagerDidRedoChange]
        observers = names.map { name in
            NotificationCenter.default.addObserver(forName: name, object: undo, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.readUndo() }
            }
        }
    }

    deinit {
        for o in observers { NotificationCenter.default.removeObserver(o) }
    }

    private func readUndo() {
        canUndo = undo.canUndo
        canRedo = undo.canRedo
    }
}

/// "3:42 PM" today, "Yesterday", a weekday this week, else the date (as Apple's Notes lists).
func noteDate(_ ms: Int64) -> String {
    let date = Date(timeIntervalSince1970: Double(ms) / 1000)
    let calendar = Calendar.current
    if calendar.isDateInToday(date) { return date.formatted(date: .omitted, time: .shortened) }
    if calendar.isDateInYesterday(date) { return "Yesterday" }
    if let days = calendar.dateComponents([.day], from: date, to: .now).day, days < 7 { return date.formatted(.dateTime.weekday(.wide)) }
    return date.formatted(date: .numeric, time: .omitted)
}

/// Notes (`.notes`): pinned first, then the most recently changed. The Mac shows the open note
/// beside the list; the phone pushes it.
struct NotesScreen: View {
    let model: KeepModel
    #if os(macOS)
    @State private var editing: NoteEditing?
    #endif

    var body: some View {
        #if os(macOS)
        Screen(floating: false) {
            Header(title: "Notes") {
                if let editing { NoteActions(model: model, editing: editing, done: { close() }) }
                MacIconButton(symbol: "square.and.pencil", label: "New note") { Task { await create() } }
            }
        } content: {
            HSplitView {
                NotesListView(model: model, selected: editing?.id, open: { id in Task { if await model.mayOpenNote(id) { open(id) } } })
                    .frame(minWidth: 240, idealWidth: 300, maxWidth: 440)
                ZStack {
                    if let editing { NoteEditor(model: model, editing: editing).id(editing.id) }
                }
                .frame(minWidth: 320, maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .task(id: model.app != nil) { await followNotes(model: model) }
        .onChange(of: model.notes.first, initial: true) { if editing == nil, let first = model.notes.first, model.notes.row(first)?.locked == false { open(first) } }
        .onChange(of: model.unlockedNote) { if let id = editing?.id, model.notes.row(id)?.locked == true, model.unlockedNote != id { close() } }
        .onDisappear { close() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.willTerminateNotification)) { _ in
            guard let app = model.app else { return }
            // The app exits when this returns, so the save is waited for here.
            let saved = DispatchSemaphore(value: 0)
            Task.detached {
                do { try await app.flushNotes() } catch { Log.error("saving the notes at quit: \(SessionModel.describe(error))") }
                saved.signal()
            }
            saved.wait()
        }
        #else
        Screen {
            Header(title: "Notes") {
                MacIconButton(symbol: "square.and.pencil", label: "New note") { Task { await create() } }
            }
        } content: {
            NotesListView(model: model, selected: nil, open: { id in Task { if await model.mayOpenNote(id) { model.push(.note(id)) } } })
        }
        .task(id: model.app != nil) { await followNotes(model: model) }
        #endif
    }

    private func create() async {
        guard let app = model.app else { return }
        let id = await app.newNote()
        #if os(macOS)
        open(id)
        #else
        model.push(.note(id))
        #endif
    }

    #if os(macOS)
    private func open(_ id: String) {
        guard editing?.id != id else { return }
        close()
        editing = NoteEditing(id: id)
    }

    private func close() {
        guard let app = model.app, let id = editing?.id else { return }
        editing = nil
        model.session.attempt("Couldn't save the note") { try await app.flushNote(id: id) }
    }
    #endif
}

/// Keeps `model.notes` following the core while the notes are on show.
@MainActor
private func followNotes(model: KeepModel) async {
    guard let app = model.app else { return }
    let (changes, changed) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
    let watcher = LibraryWatcher { changed.yield() }
    await app.watchNotes(listener: watcher)
    changed.yield()
    for await _ in changes {
        model.notes = .loaded(await Task.detached(priority: .userInitiated) { NotesSnapshot(await app.noteRows()) }.value)
    }
    app.unwatchNotes()
}

private struct NotesListView: View {
    let model: KeepModel
    let selected: String?
    let open: (String) -> Void

    var body: some View {
        switch model.notes {
        case .loading:
            Color.clear
        case .loaded(let notes) where notes.byId.isEmpty:
            MessageState(symbol: "note.text", text: "No notes")
        case .loaded(let notes):
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ItemGroup("Pinned") {
                        ForEach(notes.pinned, id: \.id) { row($0) }
                    }
                    ItemGroup(notes.pinned.isEmpty ? "" : "Notes") {
                        ForEach(notes.others, id: \.id) { row($0) }
                    }
                }
                .pageBox()
            }
        }
    }

    private func row(_ note: NoteRowInfo) -> some View {
        InteractiveItem(action: { open(note.id) }) {
            VStack(alignment: .leading, spacing: 2) {
                Text(note.title ?? (note.loading ? " " : "New Note")).font(.app(size: 15, weight: .semibold)).lineLimit(1)
                HStack(spacing: Theme.Space.sm) {
                    Text(noteDate(note.modified)).foregroundStyle(Theme.inkDim)
                    if note.locked { Image(systemName: "lock.fill").foregroundStyle(Theme.inkFaint) }
                    Text(note.locked ? "Locked" : note.preview ?? "No additional text").foregroundStyle(Theme.inkFaint).lineLimit(1)
                }
                .font(.app(size: 13))
            }
            .padding(.vertical, Theme.Space.md)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background { Theme.cipherDim.opacity(note.id == selected ? 1 : 0).padding(.horizontal, -Theme.Space.lg) }
        }
        .accessibilityElement(children: .combine)
    }
}

/// Undo, redo, pin, lock and delete for the open note.
private struct NoteActions: View {
    let model: KeepModel
    let editing: NoteEditing
    let done: () -> Void

    private var pinned: Bool { model.notes.row(editing.id)?.pinned ?? false }
    private var locked: Bool { model.notes.row(editing.id)?.locked ?? false }

    var body: some View {
        MacIconButton(symbol: "arrow.uturn.backward", label: "Undo", disabledReason: editing.canUndo ? nil : "nothing to undo") { editing.undo.undo() }
        MacIconButton(symbol: "arrow.uturn.forward", label: "Redo", disabledReason: editing.canRedo ? nil : "nothing to redo") { editing.undo.redo() }
        MacIconButton(symbol: pinned ? "pin.slash" : "pin", label: pinned ? "Unpin" : "Pin") { pin(!pinned) }
        MacIconButton(symbol: locked ? "lock.open" : "lock", label: locked ? "Remove lock" : "Lock note") { model.setNoteLocked(editing.id, !locked) }
        MacIconButton(symbol: "trash", label: "Delete note", role: .destructive) { delete() }
    }

    private func pin(_ on: Bool) {
        guard let app = model.app else { return }
        let id = editing.id
        model.session.attempt(on ? "Couldn't pin the note" : "Couldn't unpin the note") { try await app.setNotePinned(id: id, pinned: on) }
    }

    private func delete() {
        guard let app = model.app else { return }
        let id = editing.id
        done()
        Task {
            do {
                try await app.deleteNote(id: id)
                model.toast("Note deleted")
            } catch {
                model.toast("Couldn't delete the note: \(SessionModel.describe(error))")
            }
        }
    }
}

#if os(iOS)
/// The phone's open note, pushed from the list; saved when it goes.
struct NoteEditorScreen: View {
    let model: KeepModel
    @State private var editing: NoteEditing

    init(model: KeepModel, id: String) {
        self.model = model
        _editing = State(initialValue: NoteEditing(id: id))
    }

    var body: some View {
        Screen {
            Header(title: "") {
                NoteActions(model: model, editing: editing, done: { model.pop() })
            }
        } content: {
            NoteEditor(model: model, editing: editing)
        }
        .onDisappear {
            guard let app = model.app else { return }
            let id = editing.id
            model.session.attempt("Couldn't save the note") { try await app.flushNote(id: id) }
        }
    }
}
#endif

/// The open note's text: plain, nothing corrected or formatted, every change handed to the core.
private struct NoteEditor: View {
    let model: KeepModel
    let editing: NoteEditing

    var body: some View {
        ZStack {
            switch editing.text {
            case .loading:
                Color.clear
            case .failed(let error):
                MessageState(symbol: "exclamationmark.triangle", text: error)
            case .loaded(let text):
                PlainTextView(text: text, undo: editing.undo) { changed in model.app?.editNote(id: editing.id, text: changed) }
            }
        }
        .task(id: editing.id) { await load() }
    }

    private func load() async {
        guard let app = model.app, case .loading = editing.text else { return }
        let id = editing.id
        do {
            editing.text = .loaded(try await app.noteText(id: id))
        } catch {
            let text = SessionModel.describe(error)
            editing.text = .failed(text.lowercased().contains("network") ? "Not on this device yet — connect to read this note." : "Couldn't open the note: \(text)")
        }
    }
}

#if os(macOS)
private final class PlainNSTextView: NSTextView {
    var notesUndo: UndoManager?

    override var undoManager: UndoManager? { notesUndo }

    @objc func undo(_ sender: Any?) { notesUndo?.undo() }
    @objc func redo(_ sender: Any?) { notesUndo?.redo() }

    override func validateUserInterfaceItem(_ item: NSValidatedUserInterfaceItem) -> Bool {
        switch item.action {
        case #selector(undo(_:)): notesUndo?.canUndo ?? false
        case #selector(redo(_:)): notesUndo?.canRedo ?? false
        default: super.validateUserInterfaceItem(item)
        }
    }
}

/// An `NSTextView` with every substitution, correction and rich-text feature off.
private struct PlainTextView: NSViewRepresentable {
    let text: String
    let undo: UndoManager
    let onChange: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onChange: onChange) }

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.borderType = .noBorder
        let view = PlainNSTextView(frame: .zero)
        view.notesUndo = undo
        view.isRichText = false
        view.importsGraphics = false
        view.allowsImageEditing = false
        view.usesFontPanel = false
        view.usesRuler = false
        view.allowsUndo = true
        view.isAutomaticQuoteSubstitutionEnabled = false
        view.isAutomaticDashSubstitutionEnabled = false
        view.isAutomaticTextReplacementEnabled = false
        view.isAutomaticSpellingCorrectionEnabled = false
        view.isContinuousSpellCheckingEnabled = false
        view.isGrammarCheckingEnabled = false
        view.isAutomaticLinkDetectionEnabled = false
        view.isAutomaticDataDetectionEnabled = false
        view.isAutomaticTextCompletionEnabled = false
        view.smartInsertDeleteEnabled = false
        view.usesFindBar = true
        view.isIncrementalSearchingEnabled = true
        view.font = .systemFont(ofSize: 15)
        view.textColor = .labelColor
        view.drawsBackground = false
        view.textContainerInset = NSSize(width: 20, height: 16)
        view.minSize = .zero
        view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        view.isVerticallyResizable = true
        view.isHorizontallyResizable = false
        view.autoresizingMask = [.width]
        view.textContainer?.widthTracksTextView = true
        view.string = text
        view.delegate = context.coordinator
        scroll.documentView = view
        DispatchQueue.main.async { view.window?.makeFirstResponder(view) }
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.onChange = onChange
    }

    final class Coordinator: NSObject, NSTextViewDelegate {
        var onChange: (String) -> Void

        init(onChange: @escaping (String) -> Void) { self.onChange = onChange }

        func textDidChange(_ notification: Notification) {
            guard let view = notification.object as? NSTextView else { return }
            onChange(view.string)
        }
    }
}
#else
private final class PlainUITextView: UITextView {
    var notesUndo: UndoManager?

    override var undoManager: UndoManager? { notesUndo }
}

/// A `UITextView` with every substitution, correction and rich-text feature off.
private struct PlainTextView: UIViewRepresentable {
    let text: String
    let undo: UndoManager
    let onChange: (String) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onChange: onChange) }

    func makeUIView(context: Context) -> UITextView {
        let view = PlainUITextView()
        view.notesUndo = undo
        view.allowsEditingTextAttributes = false
        view.autocorrectionType = .no
        view.autocapitalizationType = .none
        view.spellCheckingType = .no
        view.smartQuotesType = .no
        view.smartDashesType = .no
        view.smartInsertDeleteType = .no
        view.inlinePredictionType = .no
        view.dataDetectorTypes = []
        view.font = .systemFont(ofSize: 17)
        view.textColor = .label
        view.backgroundColor = .clear
        view.textContainerInset = UIEdgeInsets(top: 12, left: 12, bottom: 12, right: 12)
        view.alwaysBounceVertical = true
        view.keyboardDismissMode = .interactive
        view.text = text
        view.delegate = context.coordinator
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        context.coordinator.onChange = onChange
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var onChange: (String) -> Void

        init(onChange: @escaping (String) -> Void) { self.onChange = onChange }

        func textViewDidChange(_ view: UITextView) {
            onChange(view.text)
        }
    }
}
#endif
