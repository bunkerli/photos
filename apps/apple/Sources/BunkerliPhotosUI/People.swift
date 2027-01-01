import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
import SwiftUI

private let tileMaxExtent: CGFloat = 128
private let tileHeight: CGFloat = 150
private let avatarSide: CGFloat = 96

private func appearances(_ n: UInt64) -> String { n == 1 ? "1 photo" : "\(n) photos" }

/// The face crop of a photo's thumbnail (`_CropPainter`): a square 1.7 times the face, inside the
/// picture, around the face's centre. `box` is x, y, w, h as fractions of the picture.
func faceCrop(_ image: CGImage, box: [Double]) -> CGImage? {
    guard box.count == 4 else { return nil }
    let w = Double(image.width), h = Double(image.height)
    let side = min(max(box[2] * w, box[3] * h) * 1.7, min(w, h))
    let left = min(max((box[0] + box[2] / 2) * w - side / 2, 0), w - side)
    let top = min(max((box[1] + box[3] / 2) * h - side / 2, 0), h - side)
    return image.cropping(to: CGRect(x: left, y: top, width: side, height: side).integral)
}

/// One avatar's thumbnail request, answered on a loader thread.
private final class AvatarSink: TileSink, @unchecked Sendable {
    let done: @Sendable (String, String) -> Void
    init(_ done: @escaping @Sendable (String, String) -> Void) { self.done = done }
    func loaded(hash: String, path: String) { done(hash, path) }
    func deferred() {}
    func failed(hash: String, message: String) {}
}

/// A round crop of one face from its photo's thumbnail (`FaceAvatar`). The thumbnail is fetched
/// like a grid tile and the request is dropped when the avatar goes away.
struct FaceAvatar: View {
    let model: PhotosModel
    let person: PersonInfo?
    var size: CGFloat = 88
    @State private var image: CGImage?

    var body: some View {
        ZStack {
            Circle().fill(Theme.raised)
            if let image {
                Image(decorative: image, scale: 1).resizable().scaledToFill().frame(width: size, height: size)
                    .rotationEffect(.degrees(Double((person?.coverTurns ?? 0) & 3) * 90))
            } else {
                Image(systemName: "person.2").font(.app(size: size * 0.32)).foregroundStyle(Theme.inkFaint)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .overlay(Circle().strokeBorder(Theme.hairlineStrong))
        .task(id: "\(person?.coverKey ?? "")/\(person?.coverBox ?? [])") { await load() }
    }

    private func load() async {
        guard let app = model.app, let key = person?.coverKey, let box = person?.coverBox else { image = nil; return }
        let scale = screenScale
        let loaded = await withCheckedContinuation { (c: CheckedContinuation<CGImage?, Never>) in
            let once = OnceResume(c)
            let sink = AvatarSink { hash, path in
                Coordinator.decoded.decode(hash: hash, path: path, maxPixel: Int(ceil(size * scale * 3))) { decoded in
                    once.resume(decoded.flatMap { faceCrop($0, box: box) })
                }
            }
            let ticket = app.requestBrowseThumbnail(key: key, high: false, sink: sink)
            once.ticket = ticket
        }
        if !Task.isCancelled { image = loaded }
    }
}

private final class OnceResume: @unchecked Sendable {
    private var continuation: CheckedContinuation<CGImage?, Never>?
    private let lock = NSLock()
    var ticket: TileTicket?
    init(_ c: CheckedContinuation<CGImage?, Never>) { continuation = c }
    func resume(_ value: CGImage?) {
        lock.lock()
        let c = continuation
        continuation = nil
        lock.unlock()
        c?.resume(returning: value)
    }
}

// MARK: - the People section

/// The People section (`PeopleBody`): who is in this library, the named first, then most photos
/// first, and how the scan is getting on. Turned off it explains the feature and asks first.
struct PeopleScreen: View {
    let model: PhotosModel
    @State private var selected: Set<String> = []
    @State private var hiddenExpanded = false
    @State private var busy = false

    private var people: PeopleModel { model.people }

    var body: some View {
        if let id = model.openPerson {
            PersonScreen(model: model, personId: id)
        } else {
            Screen {
                if selected.isEmpty {
                    Header(title: "People", group: people.status?.enabled == true && !(people.people.isEmpty && people.hidden.isEmpty) ? AnyView(ZoomButtons(model: model, grid: .people)) : nil) { EmptyView() }
                } else {
                    selectionHeader
                }
            } content: {
                content
            }
            .storageJobNotice(session: model.session, job: .faces, text: "New faces can't be saved")
            .onAppear { people.appear() }
            .onDisappear { people.disappear() }
            .refreshes(.faces, on: model.session.core)
            .onChange(of: people.version) { retainShown() }
            .escape(model) {
                if selected.isEmpty { return false }
                selected = []
                return true
            }
        }
    }

    private var shown: [PersonInfo] { people.people + (hiddenExpanded ? people.hidden : []) }

    private func retainShown() {
        let ids = Set(shown.map(\.id))
        if !selected.isSubset(of: ids) { selected = selected.intersection(ids) }
        if !people.enabled && !selected.isEmpty { selected = [] }
    }

    @ViewBuilder
    private var content: some View {
        if let status = people.status, !status.enabled {
            VStack(spacing: Theme.Space.lg) {
                Image(systemName: "person.2").font(.app(size: 30, weight: .light)).foregroundStyle(Theme.inkFaint)
                Text("Find the people in your photos").font(.title3)
                PillButton(label: "Turn on People") { Task { await turnOn() } }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let status = people.status {
            ZStack {
                if !status.loaded {
                    Color.clear
                } else if people.people.isEmpty && people.hidden.isEmpty {
                    MessageState(symbol: "person.2", text: "No people yet")
                } else {
                    PeopleGrid(model: model, people: people.people, hidden: people.hidden, hiddenExpanded: hiddenExpanded, selected: selected,
                               open: { model.push(.person($0)) },
                               toggle: { id in if selected.contains(id) { selected.remove(id) } else { selected.insert(id) } },
                               insert: { selected.insert($0) },
                               remove: { selected.remove($0) },
                               clear: { selected = [] },
                               selectAll: { selected = Set(shown.map(\.id)) },
                               toggleHidden: {
                                   guard !busy else { return }
                                   hiddenExpanded.toggle()
                                   retainShown()
                               })
                        .edgeToEdge()
                }
            }
        } else {
            Color.clear
        }
    }

    private var selectedPeople: [PersonInfo] { shown.filter { selected.contains($0.id) } }

    private var selectionHeader: some View {
        let chosen = selectedPeople
        let n = chosen.count
        return Header(selection: HeaderSelection(count: n, noun: n == 1 ? "person" : "people", allSelected: n >= shown.count,
                                                 cancel: { selected = [] },
                                                 toggleAll: { selected = n >= shown.count ? [] : Set(shown.map(\.id)) })) {
            if n == 1 {
                MacIconButton(symbol: "pencil", label: "Name this person") { Task { await rename(chosen[0]) } }
            }
            if chosen.contains(where: { !$0.hidden }) {
                MacIconButton(symbol: "lock", label: "Hide from People") { Task { await hide(chosen, true) } }
            }
            if chosen.contains(where: \.hidden) {
                MacIconButton(symbol: "person.2", label: "Show in People") { Task { await hide(chosen, false) } }
            }
            if n == 1 || canMerge(chosen) {
                MacIconButton(symbol: "person.2.circle", label: "Merge people…") { Task { await merge(chosen) } }
            }
        }
    }

    private func canMerge(_ chosen: [PersonInfo]) -> Bool {
        chosen.count > 1 && chosen.allSatisfy { $0.model == chosen[0].model }
    }

    private func turnOn() async {
        guard await model.confirmTurnOnPeople() else { return }
        await people.setEnabled(true)
    }

    private func edit(_ work: () async -> Bool) async {
        guard !busy else { return }
        busy = true
        if await work() { selected = [] }
        busy = false
    }

    private func rename(_ person: PersonInfo) async {
        guard let name = await model.prompt(title: "Name this person", confirmLabel: "Save", text: person.name ?? "") else { return }
        await edit { await people.rename(person.id, name) }
    }

    private func hide(_ chosen: [PersonInfo], _ hidden: Bool) async {
        await edit { await people.setHidden(chosen.map(\.id), hidden) }
    }

    private func merge(_ chosen: [PersonInfo]) async {
        guard !busy, let first = chosen.first else { return }
        let ids = Set(chosen.map(\.id))
        let choices = (people.people + people.hidden).filter { $0.model == first.model && (chosen.count == 1 ? !ids.contains($0.id) : ids.contains($0.id)) }
        if choices.isEmpty {
            model.toast("There is nobody else to merge with yet.")
            return
        }
        guard let into = await pickPerson(model, choices, title: chosen.count == 1 ? "Merge with" : "Choose the person to keep") else { return }
        guard await model.confirm(title: "Merge \(chosen.count == 1 ? 2 : chosen.count) people?", message: "Their photos will be grouped together. This cannot be undone.", confirmLabel: "Merge") else { return }
        await edit { await people.merge(chosen.map(\.id), into: into) }
    }
}

/// A list of people to pick one from: a face, a name and a count each (`pickPerson`). The people in
/// `unavailable` are shown but cannot be picked.
@MainActor
func pickPerson(_ model: PhotosModel, _ others: [PersonInfo], title: String, unavailable: Set<String> = []) async -> String? {
    await model.present { (done: @escaping (String?) -> Void) in
        AppDialog {
            DialogTitle(title)
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(others, id: \.id) { person in
                        InteractiveItem(enabled: !unavailable.contains(person.id)) { done(person.id) } content: {
                            HStack(spacing: Theme.Space.md) {
                                FaceAvatar(model: model, person: person, size: 48)
                                Text(person.named ? person.name ?? "" : "Unnamed")
                                    .font(person.named ? Theme.Text.row : Theme.Text.body)
                                    .foregroundStyle(person.named ? Color.primary : Theme.inkFaint)
                                Spacer()
                                Text("\(person.photos)").font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
                            }
                            .padding(.vertical, Theme.Space.sm)
                        }
                        .padding(.horizontal, Theme.Space.lg)
                    }
                }
            }
            .frame(maxHeight: screenHeight * 0.5)
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

// MARK: - one person

/// Everything one person appears in, as a grid of their photos (`PersonScreen`). The header pill
/// opens the name card; merging and hiding are in the menu; the selection can move photos to
/// someone else.
struct PersonScreen: View {
    let model: PhotosModel
    let personId: String
    @State private var photos: [PhotoInfo] = []
    @State private var version = 0
    @State private var renaming = false
    private var people: PeopleModel { model.people }

    var body: some View {
        let person = people.person(personId)
        PhotoListScreen(model: model, photos: photos, version: version, empty: "No photos",
                        extras: photoActions, onExtra: onPhotoAction) {
            header(person)
        }
        .overlay(alignment: .top) { nameCard(person) }
        .onAppear {
            people.appear()
            if DevArgs.all.contains("--rename-person") { renaming = true }
        }
        .onDisappear { people.disappear() }
        .refreshes(.faces, on: model.session.core)
        .task(id: "\(personId)/\(people.version)/\(model.version)") { await load() }
    }

    private func header(_ person: PersonInfo?) -> some View {
        Header(back: { model.pop() }, titleView: AnyView(pill(person)), showsMenu: person != nil) { EmptyView() } menu: { personMenu(person) }
    }

    @ViewBuilder
    private func personMenu(_ person: PersonInfo?) -> some View {
        if let person {
            Button { Task { await menu(person, "merge") } } label: { Label("Merge with…", systemImage: "person.2") }
            Button { Task { await menu(person, "hide") } } label: { Label(person.hidden ? "Show in People" : "Hide from People", systemImage: "lock") }
        }
    }

    private var countLabel: String { photos.count == 1 ? "1 photo" : "\(photos.count) photos" }

    /// The face, name and photo count in the middle of the header; clicking it opens the name card.
    private func pill(_ person: PersonInfo?) -> some View {
        let named = person?.named == true && !(person?.name ?? "").isEmpty
        return Button { setRenaming(true) } label: {
            HStack(spacing: Theme.Space.sm) {
                FaceAvatar(model: model, person: person, size: 28)
                VStack(alignment: .leading, spacing: 0) {
                    Text(named ? person!.name! : "Add a name")
                        .font(Theme.Text.screenTitle)
                        .foregroundStyle(named ? Color.primary : Theme.inkFaint)
                        .lineLimit(1)
                    Text(countLabel).font(.app(size: 11)).foregroundStyle(Theme.inkFaint)
                }
            }
            .padding(.leading, Theme.Space.xs)
            .padding(.trailing, Theme.Space.lg)
            .modifier(PhonePill())
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .disabled(person == nil)
        .help(named ? "Rename \(person!.name!)" : "Add a name")
        .accessibilityLabel(named ? "Rename \(person!.name!)" : "Add a name")
    }

    private func nameCard(_ person: PersonInfo?) -> some View {
        ZStack(alignment: .top) {
            if renaming, let person {
                Color.black.opacity(0.15).ignoresSafeArea()
                    .onTapGesture { setRenaming(false) }
                    .transition(.opacity)
                PersonNameCard(model: model, person: person, count: countLabel, close: { setRenaming(false) }) { name in
                    Task { _ = await people.rename(person.id, name) }
                }
                .padding(.top, Self.cardTop)
                .padding(.horizontal, Theme.Space.lg)
                .transition(Motion.transition(.scale(scale: 0.3, anchor: .top).combined(with: .opacity)))
            }
        }
    }

    #if os(iOS)
    private static let cardTop = Theme.Space.sm
    #else
    private static let cardTop = Theme.headerHeight + Theme.Space.sm
    #endif

    private func setRenaming(_ on: Bool) {
        withAnimation(.spring(response: 0.36, dampingFraction: 0.82)) { renaming = on }
    }

    private func load() async {
        guard let app = model.app else { return }
        let id = personId
        photos = await app.personPhotos(id: id)
        version += 1
    }

    private func others(_ person: PersonInfo) -> [PersonInfo] {
        people.people.filter { $0.id != person.id && $0.model == person.model }
    }

    private func menu(_ person: PersonInfo, _ choice: String) async {
        switch choice {
        case "merge":
            let others = others(person)
            if others.isEmpty { model.toast("There is nobody else to merge with yet."); return }
            guard let into = await pickPerson(model, others, title: "Merge with") else { return }
            let label = people.person(into).flatMap { $0.named ? $0.name : nil } ?? "this person"
            guard await model.confirm(title: "Merge with \(label)?", message: "All of this person's photos move to \(label). It can't be split apart again.", confirmLabel: "Merge") else { return }
            if await people.merge([person.id], into: into) { model.pop() }
        case "hide":
            let hide = !person.hidden
            if await people.setHidden([person.id], hide), hide { model.pop() }
        default:
            break
        }
    }

    private func photoActions(_ selected: [String]) -> [SheetAction] {
        var actions = [SheetAction(key: "notThis", label: "Not this person", symbol: "xmark"),
                       SheetAction(key: "reassign", label: "Reassign to another person…", symbol: "person.2")]
        if selected.count == 1 { actions.append(SheetAction(key: "cover", label: "Make person cover photo", symbol: "photo")) }
        return actions
    }

    private func onPhotoAction(_ key: String, _ selected: [String]) async -> Bool {
        guard let app = model.app, let person = people.person(personId) else { return false }
        let id = person.id
        switch key {
        case "notThis":
            do {
                let moved = try await app.personReassign(id: id, keys: selected, to: nil)
                if moved == 0 { model.toast("Could not change those photos yet.") }
                people.reload()
                return moved > 0
            } catch {
                model.toast("Could not change those photos.")
                return false
            }
        case "reassign":
            let others = others(person)
            if others.isEmpty { model.toast("There is nobody else to move them to yet."); return false }
            guard let to = await pickPerson(model, others, title: "Move to") else { return false }
            do {
                let moved = try await app.personReassign(id: id, keys: selected, to: to)
                if moved == 0 { model.toast("Could not move those photos yet.") }
                people.reload()
                return moved > 0
            } catch {
                model.toast("Could not reassign those photos.")
                return false
            }
        case "cover":
            guard let key = selected.first else { return false }
            do {
                let done = try await app.personSetCover(id: id, key: key)
                if !done { model.toast("This person is not in that photo.") }
                people.reload()
                return done
            } catch {
                model.toast("Could not change the cover.")
                return false
            }
        default:
            return false
        }
    }
}

/// The capsule the Mac toolbar draws round its middle item, drawn on the phone too.
private struct PhonePill: ViewModifier {
    func body(content: Content) -> some View {
        #if os(iOS)
        if #available(iOS 26.0, *) {
            content.padding(.vertical, Theme.Space.xs).glassEffect(.regular.interactive(), in: Capsule())
        } else {
            content.padding(.vertical, Theme.Space.xs).background(.regularMaterial, in: Capsule())
        }
        #else
        content
        #endif
    }
}

/// One person as a small contact card over their photos (`PersonNameCard`): the face, the name in
/// a field, and ✕ / ✓ to discard or keep the edit. Return keeps it, Esc discards it.
struct PersonNameCard: View {
    let model: PhotosModel
    let person: PersonInfo
    let count: String
    let close: () -> Void
    let save: (String) -> Void
    @State private var text: String

    init(model: PhotosModel, person: PersonInfo, count: String, close: @escaping () -> Void, save: @escaping (String) -> Void) {
        self.model = model
        self.person = person
        self.count = count
        self.close = close
        self.save = save
        _text = State(initialValue: person.named ? (person.name ?? "") : "")
    }

    var body: some View {
        VStack(spacing: Theme.Space.md) {
            HStack(alignment: .top) {
                round("xmark", "Discard name", primary: false, action: close)
                Spacer()
                FaceAvatar(model: model, person: person, size: 72)
                Spacer()
                round("checkmark", "Save name", primary: true, action: commit)
            }
            AppTextField(text: $text, placeholder: "Add a name", autofocus: true, submit: commit)
                .multilineTextAlignment(.center)
                .accessibilityLabel("Name")
            Text(count).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
        }
        .padding(Theme.Space.lg)
        .frame(maxWidth: 320)
        .dialogCard()
        .escape(model) {
            close()
            return true
        }
    }

    private func round(_ symbol: String, _ label: String, primary: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.app(size: 14, weight: .semibold))
                .foregroundStyle(primary ? Color.white : Color.primary)
                .frame(width: 32, height: 32)
                .background(Circle().fill(primary ? Theme.primary : Theme.hairline))
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
    }

    private func commit() {
        let clean = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean != (person.named ? (person.name ?? "") : "") { save(clean) }
        close()
    }
}

// MARK: - index status

/// Where an indexed view's index stands (`IndexStatus`): `behind` is how many `unit`s are still to
/// process; `heldReason` is why a job that has work is not running.
struct IndexStatus {
    let name: String
    let unit: String
    var built = true
    var behind = 0
    var running = false
    var forced = false
    var heldReason: String? = nil
    var progress: (Int, Int)? = nil
    var runNow: (() -> Void)? = nil
    var stop: (() -> Void)? = nil

    var visible: Bool { !built || behind > 0 }
}

/// The index's status floating over the bottom right corner (`IndexStatusOverlay`). It shows at
/// once when Run now was pressed, after half a second while the index is being worked on (in case
/// that is quick), and goes away when the index is current.
struct IndexStatusOverlay: View {
    let status: IndexStatus
    @State private var shown = false
    @State private var delay: Task<Void, Never>?

    var body: some View {
        VStack {
            Spacer()
            HStack {
                Spacer()
                box
                    .opacity(shown ? 1 : 0)
                    .allowsHitTesting(shown)
                    .animation(.easeOut(duration: 0.18), value: shown)
            }
        }
        .padding(Theme.Space.lg)
        .onAppear { evaluate() }
        .onChange(of: "\(status.visible)/\(status.running)/\(status.forced)") { evaluate() }
    }

    private func evaluate() {
        if !status.visible || (!status.running && !status.forced) {
            delay?.cancel()
            delay = nil
            shown = false
        } else if !status.running || status.forced {
            delay?.cancel()
            delay = nil
            shown = true
        } else if !shown && delay == nil {
            delay = Task {
                try? await Task.sleep(for: .milliseconds(500))
                guard !Task.isCancelled else { return }
                delay = nil
                shown = status.visible
            }
        }
    }

    private func units(_ n: Int) -> String { n == 1 ? "1 \(status.unit)" : "\(n) \(status.unit)s" }

    private var box: some View {
        let s = status
        let title: String
        let detail: String?
        if s.running {
            title = s.built ? "Updating \(s.name)" : "Building \(s.name)"
            detail = s.progress.map { "\($0.0) of \(units($0.1))" } ?? (s.behind > 0 ? units(s.behind) : nil)
        } else {
            title = s.built ? "\(s.name) is \(units(s.behind)) behind" : "\(s.name) not built yet"
            detail = s.heldReason ?? "Waiting to start"
        }
        return HStack(spacing: Theme.Space.md) {
            VStack(alignment: .leading, spacing: Theme.Space.xs) {
                Text(title).font(Theme.Text.row)
                if let detail { Text(detail).font(Theme.Text.data).foregroundStyle(Theme.inkFaint) }
            }
            .accessibilityElement(children: .combine)
            if s.forced, let stop = s.stop {
                PillButton(label: "Stop", kind: .secondary, action: stop).help("Stop updating \(s.name)")
            } else if !s.running, let runNow = s.runNow {
                PillButton(label: "Run now", kind: .secondary, action: runNow).help("Update \(s.name) now, using the battery")
            }
        }
        .padding(Theme.Space.md)
        .frame(maxWidth: 300, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.m).strokeBorder(Theme.hairlineStrong))
        .shadow(color: .black.opacity(0.2), radius: 16, y: 4)
    }
}

// MARK: - Settings

/// The Face recognition group in Settings (`PeopleSettingsGroup`): the switches for People and the
/// library's visibility setting.
struct PeopleSettingsGroup: View {
    let model: PhotosModel
    private var people: PeopleModel { model.people }

    var body: some View {
        let status = people.status
        let enabled = status?.enabled ?? false
        ItemGroup("Face recognition") {
            SettingsSwitchRow(title: "Find people", value: Binding(get: { enabled }, set: { on in
                Task {
                    if on, !(await model.confirmTurnOnPeople()) { return }
                    await people.setEnabled(on)
                }
            }))
            MinimumAppearancesRow(model: model, value: status?.minimumAppearances ?? 0)
        }
        .onAppear { people.appear() }
        .onDisappear { people.disappear() }
    }
}

private struct MinimumAppearancesRow: View {
    let model: PhotosModel
    let value: Int64
    @State private var pending: Int64?
    @State private var saving: Task<Void, Never>?

    var body: some View {
        let shown = pending ?? value
        HStack(spacing: Theme.Space.sm) {
            Text("Hide people with fewer than").font(Theme.Text.row)
            Spacer()
            NumberField(value: shown, range: 0...999, label: "Minimum appearances") { save($0) }
            Text(shown == 1 ? "appearance" : "appearances").font(Theme.Text.body).foregroundStyle(Theme.inkDim)
        }
        .padding(.vertical, 8)
        .onChange(of: value) { _, now in if now == pending { pending = nil } }
    }

    private func save(_ new: Int64) {
        guard let app = model.app else { return }
        pending = new
        let previous = saving
        saving = Task {
            await previous?.value
            do {
                try await app.peopleSetMinimumAppearances(value: new)
                model.people.reload()
            } catch {
                if pending == new { pending = nil }
                model.toast("Could not save this setting.")
            }
        }
    }
}
