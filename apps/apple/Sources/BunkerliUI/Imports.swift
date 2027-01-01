import BunkerliKit
import SwiftUI

/// What the Imports screens read of the core (`ImportController`): the imports under way, the
/// ones that have ended, and the import a screen has open, read again off the main thread
/// whenever the core says they changed.
@MainActor
@Observable
public final class ImportsModel {
    @ObservationIgnored private weak var model: SessionModel?
    public private(set) var sources: [ImportSourceInfo] = []
    public private(set) var current: [ImportStateInfo] = []
    public private(set) var past: [ImportRecordInfo] = []
    public private(set) var open: ImportStateInfo?
    @ObservationIgnored private var openOwner: String?
    @ObservationIgnored private var watchers = 0
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false

    public init(model: SessionModel) {
        self.model = model
    }

    /// A screen that shows imports appeared: follow the core's changes while any does.
    public func appear(owner: String? = nil) {
        guard let app = model?.core else { return }
        watchers += 1
        if owner != nil { openOwner = owner }
        if watchers == 1 { app.watchImports(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.reload() } }) }
        reload()
    }

    public func disappear(owner: String? = nil) {
        watchers = max(0, watchers - 1)
        if owner != nil, owner == openOwner {
            openOwner = nil
            open = nil
        }
        if watchers == 0 { model?.core?.unwatchImports() }
    }

    public func reload() {
        guard let app = model?.core else { return }
        if reading { again = true; return }
        reading = true
        let owner = openOwner
        Task {
            let state: ImportStateInfo? = if let owner { try? await app.importState(owner: owner) } else { nil }
            let read = await (app.importSources(), app.importsCurrent(), app.importsPast(), state)
            sources = read.0
            current = read.1
            past = read.2
            open = read.3
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    public var running: Bool { current.contains { $0.stage == "running" } }

    public func stop(_ owner: String) { act("Couldn't stop the import") { try await $0.importStop(owner: owner) } }
    public func dismiss(_ owner: String) { act("Couldn't dismiss the import") { try await $0.importDismiss(owner: owner) } }
    public func setWorkers(_ owner: String, _ workers: Int) { act("Couldn't change the import's speed") { try await $0.importSetWorkers(owner: owner, workers: UInt32(workers)) } }

    private func act(_ failure: String, _ work: @escaping @Sendable (VaultCore) async throws -> Void) {
        guard let app = model?.core else { return }
        model?.attempt(failure) { try await work(app) }
    }
}

private func outcomeLabel(_ outcome: String) -> String {
    switch outcome {
    case "failed": "Failed"
    case "stopped": "Stopped"
    default: "Finished"
    }
}

private func endedLabel(_ ms: Int64) -> String {
    Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .abbreviated, time: .omitted)
}

/// The imports from other services: what is under way, then every one that has ended
/// (`ImportSourcesScreen`). "New import" offers the sources the core can start that this app has a
/// form for on this platform (`hasForm`).
public struct ImportsScreen: View {
    public let model: SessionModel
    public let hasForm: (String) -> Bool

    public init(model: SessionModel, hasForm: @escaping (String) -> Bool = { _ in true }) {
        self.model = model
        self.hasForm = hasForm
    }
    private var imports: ImportsModel { model.imports }

    public var body: some View {
        Screen(floating: false) {
            Header(title: "Imports") {
                let startable = imports.sources.filter { $0.startable && hasForm($0.owner) }
                if startable.count == 1 {
                    MacIconButton(symbol: "plus", label: "New import") { model.push(.importScreen(startable[0].owner)) }
                } else if startable.count > 1 {
                    ActionMenuButton(symbol: "plus", label: "New import") {
                        startable.map { SheetAction(key: $0.owner, label: $0.label, symbol: "arrow.down.circle") }
                    } select: { model.push(.importScreen($0)) }
                }
            }
        } content: {
            if imports.current.isEmpty && imports.past.isEmpty {
                MessageState(text: "No imports yet")
            } else {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if !imports.current.isEmpty {
                            ItemGroup("Current") {
                                ForEach(imports.current, id: \.owner) { state in
                                    InteractiveItem(action: { model.push(.importScreen(state.owner)) }) { CurrentRow(state: state) }
                                }
                            }
                        }
                        if !imports.past.isEmpty {
                            ItemGroup("Past imports") {
                                ForEach(imports.past, id: \.id) { record in RecordRow(model: model, record: record) }
                            }
                        }
                    }
                    .padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.xxxl)
                }
            }
        }
        .onAppear { imports.appear() }
        .onDisappear { imports.disappear() }
    }
}

private struct CurrentRow: View {
    let state: ImportStateInfo

    var body: some View {
        let running = state.stage == "running"
        let status = running ? (state.stopping ? "Stopping…" : !state.measurable ? "Discovering files…" : "Importing") : outcomeLabel(state.outcome)
        let progress = ["\(state.filesDone) / \(state.filesTotal) files", state.bytesDone > 0 ? formatBytes(Int64(state.bytesDone)) : nil].compactMap { $0 }.joined(separator: " · ")
        HStack {
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(state.title).font(Theme.Text.row)
                if running && !state.stopping && state.measurable {
                    AppProgressBar(value: state.fraction, detail: progress, label: "Import progress")
                } else {
                    Text(status).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
            }
            Spacer(minLength: Theme.Space.lg)
            Image(systemName: "chevron.right").font(.app(size: 14)).foregroundStyle(Theme.inkFaint)
        }
        .padding(.vertical, Theme.Space.md)
        .accessibilityElement(children: .combine)
        .accessibilityHint(status)
    }
}

private struct RecordRow: View {
    let model: SessionModel
    let record: ImportRecordInfo
    @State private var starting = false
    @State private var retryError: String?

    var body: some View {
        let figures = [record.imported > 0 ? "\(record.imported) imported" : nil, record.alreadyThere > 0 ? "\(record.alreadyThere) already there" : nil,
                       record.failed > 0 ? "\(record.failed) failed" : nil, record.bytes > 0 ? formatBytes(Int64(record.bytes)) : nil].compactMap { $0 }
        let failed = record.outcome == "failed"
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(record.title).font(Theme.Text.row)
                if !figures.isEmpty { Text(figures.joined(separator: " · ")).font(Theme.Text.caption).foregroundStyle(Theme.inkDim) }
                if failed, let error = record.error { Text(error).font(Theme.Text.caption).foregroundStyle(Theme.alert).fixedSize(horizontal: false, vertical: true) }
                if let retryError { Text(retryError).font(Theme.Text.caption).foregroundStyle(Theme.alert).fixedSize(horizontal: false, vertical: true) }
            }
            Spacer(minLength: Theme.Space.lg)
            VStack(alignment: .trailing, spacing: Theme.Space.sm) {
                Text(record.outcome == "finished" ? endedLabel(record.endedMs) : "\(outcomeLabel(record.outcome)) · \(endedLabel(record.endedMs))")
                    .font(Theme.Text.caption).foregroundStyle(failed ? Theme.alert : Theme.inkDim)
                if failed && record.canRetry {
                    PillButton(label: starting ? "Starting…" : "Retry failed", kind: .secondary, enabled: !starting && !model.imports.running) { retry() }
                }
            }
        }
        .padding(.vertical, Theme.Space.md)
    }

    private func retry() {
        starting = true
        retryError = nil
        let (owner, id) = (record.owner, record.id)
        Task {
            let started = await model.retryImport(owner, id)
            starting = false
            if !started { retryError = "Could not retry: the saved file list or sign-in is unavailable." }
        }
    }
}

/// An import's own screen: its form while idle, its progress while it runs and its result once it
/// has ended (`ImportScreenFrame`). The form is the importer's own.
public struct ImportScreen<Form: View>: View {
    public let model: SessionModel
    public let owner: String
    public let idleTitle: String
    /// The header title while running and when done; the import's own by default.
    public var busyTitle: String? = nil
    @ViewBuilder public var form: () -> Form
    /// Whether the form is put in a scroll view; off for a form that scrolls itself.
    public var scrollForm = true
    public var footer: AnyView? = nil
    /// The header's actions while idle.
    public var actions: AnyView? = nil
    public var extraStats: [(String, String)] = []
    public var doneExtra: AnyView? = nil
    public var showLabel = "Show"
    public var onShow: (() -> Void)? = nil
    public var onBack: (() -> Void)? = nil
    /// Run after the result is dismissed; back by default.
    public var onDone: (() -> Void)? = nil
    /// Continues the failed files of the import that just ended; false when it cannot.
    public var retry: (() async -> Bool)? = nil
    @State private var retryError: String?
    private var imports: ImportsModel { model.imports }

    public init(model: SessionModel, owner: String, idleTitle: String, busyTitle: String? = nil, @ViewBuilder form: @escaping () -> Form, scrollForm: Bool = true, footer: AnyView? = nil, actions: AnyView? = nil, extraStats: [(String, String)] = [], doneExtra: AnyView? = nil, showLabel: String = "Show", onShow: (() -> Void)? = nil, onBack: (() -> Void)? = nil, onDone: (() -> Void)? = nil, retry: (() async -> Bool)? = nil) {
        self.model = model
        self.owner = owner
        self.idleTitle = idleTitle
        self.busyTitle = busyTitle
        self.form = form
        self.scrollForm = scrollForm
        self.footer = footer
        self.actions = actions
        self.extraStats = extraStats
        self.doneExtra = doneExtra
        self.showLabel = showLabel
        self.onShow = onShow
        self.onBack = onBack
        self.onDone = onDone
        self.retry = retry
    }

    public var body: some View {
        let state = imports.open
        let idle = state == nil || state?.stage == "idle"
        Screen(floating: false) {
            Header(title: idle ? idleTitle : (busyTitle ?? state?.title ?? idleTitle), back: { if idle, let onBack { onBack() } else { model.pop() } }) {
                if idle, let actions { actions }
            }
        } content: {
            VStack(spacing: 0) {
                switch state?.stage {
                case "running": if let state { ImportRunningView(imports: imports, state: state) }
                case "done":
                    if let state {
                        ScrollView {
                            ImportDoneView(state: state, extraStats: extraStats, extra: doneExtra, showLabel: showLabel, onShow: onShow, retryError: retryError,
                                           retry: state.lastRecord?.canRetry == true ? { Task { retryError = await retry?() == true ? nil : "Could not retry: the saved file list or sign-in is unavailable." } } : nil) {
                                imports.dismiss(owner)
                                if let onDone { onDone() } else { model.pop() }
                            }
                            .padding(Theme.Space.lg)
                        }
                    }
                default:
                    if scrollForm { ScrollView { form().padding(Theme.Space.lg) } } else { form() }
                }
                if state?.stage == "running", let state {
                    HStack {
                        Spacer()
                        PillButton(label: state.stopping ? "Stopping…" : "Stop import", kind: .destructive, enabled: !state.stopping) { imports.stop(owner) }
                    }
                    .padding(Theme.Space.lg)
                } else if idle, let footer {
                    footer.frame(maxWidth: .infinity, alignment: .leading).padding(Theme.Space.lg)
                }
            }
        }
        .onAppear { imports.appear(owner: owner) }
        .onDisappear { imports.disappear(owner: owner) }
    }
}

public struct ImportStat: View {
    public let label: String
    public let value: String

    public init(label: String, value: String) {
        self.label = label
        self.value = value
    }

    public var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(label).font(Theme.Text.data).foregroundStyle(Theme.inkFaint).frame(width: 120, alignment: .leading)
            Text(value).font(Theme.Text.data)
            Spacer(minLength: 0)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

public struct ImportLabel: View {
    public let text: String
    public init(_ text: String) { self.text = text }

    public var body: some View {
        Text(text).font(Theme.Text.caption).padding(.top, Theme.Space.lg).padding(.bottom, Theme.Space.xs)
    }
}

/// Every import's screen while it runs: the heading with a progress bar beside it, what it is doing,
/// the figures, how many files at once and the files in flight (`ImportRunningView`).
private struct ImportRunningView: View {
    let imports: ImportsModel
    let state: ImportStateInfo

    var body: some View {
        let bytes = state.bytesTotal > 0 ? "\(formatBytes(Int64(state.bytesDone))) / \(formatBytes(Int64(state.bytesTotal)))" : formatBytes(Int64(state.bytesDone))
        let note = state.stopping ? "Finishing what is in flight, then stopping." : state.note
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .top, spacing: Theme.Space.lg) {
                    Text(state.discovering ? "Discovering files" : "Importing").font(Theme.Text.heading)
                    AppProgressBar(value: state.measurable ? state.fraction : 0, detail: state.measurable ? "\(state.filesDone) / \(state.filesTotal) files · \(bytes)" : "\(state.filesTotal) files found",
                                   label: state.discovering ? "Discovering files" : "Importing")
                        .padding(.top, 10)
                }
                if let note, !note.isEmpty { Text(note).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).padding(.top, Theme.Space.xs) }
                VStack(alignment: .leading, spacing: 0) {
                    ImportStat(label: "Imported", value: "\(state.imported)")
                    ImportStat(label: "Already there", value: "\(state.alreadyThere)")
                    ImportStat(label: "Failed", value: "\(state.failed)")
                    ImportStat(label: "Uploaded", value: "\(state.sent)")
                }
                .padding(.top, Theme.Space.lg)
                if !state.stopping && state.maxWorkers > 1 { WorkersSlider(value: Int(state.workers), max: Int(state.maxWorkers)) { imports.setWorkers(state.owner, $0) } }
                ImportFileList(files: state.files).padding(.top, Theme.Space.lg)
            }
            .padding(Theme.Space.lg)
        }
    }
}

/// How many files an import works on at once, before it starts and while it runs.
public struct WorkersSlider: View {
    public let value: Int
    public let max: Int
    public let change: (Int) -> Void

    public init(value: Int, max: Int, change: @escaping (Int) -> Void) {
        self.value = value
        self.max = max
        self.change = change
    }
    @State private var shown: Double = 0

    public var body: some View {
        HStack {
            Text("Files at once").font(Theme.Text.caption)
            Slider(value: Binding(get: { shown }, set: { shown = $0; change(Int($0.rounded())) }), in: 1...Double(Swift.max(max, 2)), step: 1)
                .tint(Theme.cipher)
                .accessibilityLabel("Files at once").accessibilityValue("\(Int(shown))")
            Text("\(Int(shown))").font(Theme.Text.data).frame(width: 24, alignment: .trailing)
        }
        .padding(.top, Theme.Space.lg)
        .onAppear { shown = Double(value) }
    }
}

private struct ImportFileList: View {
    let files: [ImportFileInfo]

    private func status(_ state: String) -> String {
        switch state {
        case "downloading": "Downloading"
        case "preparing": "Preparing"
        case "enriching": "Enriching"
        case "chunking": "Preparing upload"
        case "uploading": "Uploading"
        default: "Failed"
        }
    }

    var body: some View {
        let active = files.filter { $0.state != "failed" }, failed = files.filter { $0.state == "failed" }
        VStack(spacing: 0) {
            if !active.isEmpty { ItemGroup("In progress") { ForEach(Array(active.enumerated()), id: \.offset) { _, row in line(row) } } }
            if !failed.isEmpty { ItemGroup("Failed files") { ForEach(Array(failed.enumerated()), id: \.offset) { _, row in line(row) } } }
        }
    }

    private func line(_ row: ImportFileInfo) -> some View {
        HStack(spacing: Theme.Space.md) {
            Text(row.name).font(Theme.Text.data).lineLimit(1).truncationMode(.head).frame(maxWidth: .infinity, alignment: .leading)
            if row.state == "failed" {
                Text(row.error ?? "Failed").font(Theme.Text.data).foregroundStyle(Theme.alert).frame(maxWidth: 200, alignment: .trailing)
            } else {
                AppProgressBar(value: row.fraction, detail: status(row.state), label: row.name).frame(width: 160)
            }
        }
        .padding(.vertical, Theme.Space.md)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(row.name), \(status(row.state))\(row.error.map { ": \($0)" } ?? "")")
    }
}

/// Every import's screen once a run has ended: how it ended, the figures, the first problems, Done
/// (`ImportDoneView`).
private struct ImportDoneView: View {
    let state: ImportStateInfo
    var extraStats: [(String, String)] = []
    var extra: AnyView? = nil
    var showLabel = "Show"
    var onShow: (() -> Void)? = nil
    var retryError: String? = nil
    var retry: (() -> Void)? = nil
    let done: () -> Void

    private static let shown = 15

    var body: some View {
        let record = state.lastRecord
        let imported = record?.imported ?? state.imported, there = record?.alreadyThere ?? state.alreadyThere, failed = record?.failed ?? state.failed
        VStack(alignment: .leading, spacing: 0) {
            Text(record?.outcome == "failed" || (record == nil && state.outcome == "failed") ? "Import failed" : (record?.outcome ?? state.outcome) == "stopped" ? "Stopped" : "Finished")
                .font(Theme.Text.heading).padding(.bottom, Theme.Space.md)
            if let error = state.error { Text(error).font(Theme.Text.body).foregroundStyle(Theme.alert).padding(.bottom, Theme.Space.sm) }
            ImportStat(label: "Imported", value: "\(imported)")
            ImportStat(label: "Already there", value: "\(there)")
            ImportStat(label: "Failed", value: "\(failed)")
            ForEach(Array(state.extra.enumerated()), id: \.offset) { _, stat in ImportStat(label: stat.label, value: stat.value) }
            ForEach(Array(extraStats.enumerated()), id: \.offset) { _, stat in ImportStat(label: stat.0, value: stat.1) }
            if state.error != nil || state.stopped || failed > 0 {
                Text("Run the import again to continue or retry what failed.").font(Theme.Text.body).foregroundStyle(Theme.inkDim).padding(.top, Theme.Space.md)
            }
            if !state.problems.isEmpty {
                ImportLabel("Problems")
                ForEach(Array(state.problems.prefix(Self.shown).enumerated()), id: \.offset) { _, line in
                    Text(line).font(Theme.Text.data).foregroundStyle(Theme.alert).padding(.bottom, 4)
                }
                if state.problems.count > Self.shown { Text("and \(state.problems.count - Self.shown) more (see the log)").font(Theme.Text.caption).foregroundStyle(Theme.inkFaint) }
            }
            if let extra { extra }
            if let retryError { Text(retryError).font(Theme.Text.body).foregroundStyle(Theme.alert).padding(.top, Theme.Space.md) }
            HStack {
                Spacer()
                if let onShow { PillButton(label: showLabel, kind: .secondary, action: onShow) }
                PillButton(label: "Done", kind: .secondary, action: done)
                if let retry { PillButton(label: "Retry failed", action: retry) }
            }
            .padding(.top, Theme.Space.xxl)
        }
    }
}

