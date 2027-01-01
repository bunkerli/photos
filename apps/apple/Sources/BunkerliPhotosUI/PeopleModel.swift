import BunkerliUI
import Foundation
import Observation
import BunkerliKit

/// What the People screens read of the library on screen (`PeopleController` and
/// `PeopleService` as the screens see them): the people, the hidden ones and how the scan is
/// getting on, read again off the main thread whenever the core says they changed.
@MainActor
@Observable
final class PeopleModel {
    @ObservationIgnored private weak var model: PhotosModel?
    private(set) var status: PeopleStatusInfo?
    private(set) var people: [PersonInfo] = []
    private(set) var hidden: [PersonInfo] = []
    private(set) var backlog = 0
    /// Bumped on every read, so screens that show a person's photos read them again.
    private(set) var version = 0
    @ObservationIgnored private var watchers = 0
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false

    init(model: PhotosModel) {
        self.model = model
    }

    var enabled: Bool { status?.enabled ?? false }

    /// A screen that shows people appeared: follow the core's changes while any does.
    func appear() {
        guard let app = model?.app else { return }
        watchers += 1
        if watchers == 1 {
            app.watchPeople(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.reload() } })
            Task(priority: .userInitiated) { await app.peopleSync() }
        }
        reload()
    }

    func disappear() {
        watchers = max(0, watchers - 1)
        if watchers == 0 { model?.app?.unwatchPeople() }
    }

    /// Reads everything again; changes that arrive meanwhile are read in one more pass.
    func reload() {
        guard let app = model?.app else { return }
        if reading { again = true; return }
        reading = true
        Task {
            let read = await (app.peopleStatus(), app.people(), app.hiddenPeople(), Int(app.peopleBacklog()))
            status = read.0
            if people != read.1 { people = read.1 }
            if hidden != read.2 { hidden = read.2 }
            backlog = read.3
            version += 1
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    func person(_ id: String) -> PersonInfo? {
        people.first { $0.id == id } ?? hidden.first { $0.id == id } ?? model?.app?.person(id: id)
    }

    // MARK: edits

    private func edit(_ failure: String, _ work: @escaping @Sendable (PhotosApp) async throws -> Void) async -> Bool {
        guard let model, let app = model.app else { return false }
        do {
            try await work(app)
            reload()
            return true
        } catch {
            Log.error("people: \(PhotosModel.describe(error))")
            model.toast(failure)
            return false
        }
    }

    func rename(_ id: String, _ name: String) async -> Bool {
        await edit("Could not save changes to people.") { try await $0.personRename(id: id, name: name) }
    }

    func setHidden(_ ids: [String], _ hidden: Bool) async -> Bool {
        await edit("Could not save changes to people.") { app in for id in ids { try await app.personSetHidden(id: id, hidden: hidden) } }
    }

    func merge(_ from: [String], into: String) async -> Bool {
        await edit("Could not save changes to people.") { app in
            for id in from where id != into {
                guard try await app.personMerge(from: id, into: into) else { throw MergeFailed() }
            }
        }
    }

    private struct MergeFailed: Error {}

    /// Asks which named person the photos `keys` are of and attributes them to them, face or not.
    func attribute(_ keys: [String]) async -> Bool {
        guard let model, let app = model.app else { return false }
        let named = await (app.people() + app.hiddenPeople()).filter(\.named)
        let present = await Set(app.peopleInPhotos(keys: keys))
        if named.isEmpty { model.toast("Name someone in People first."); return false }
        guard let id = await pickPerson(model, named, title: "Attribute to", unavailable: present) else { return false }
        do {
            _ = try await app.personAttribute(id: id, keys: keys)
            reload()
            return true
        } catch {
            Log.error("people: \(PhotosModel.describe(error))")
            model.toast("Could not save changes to people.")
            return false
        }
    }

    @discardableResult
    func setEnabled(_ on: Bool) async -> Bool {
        await edit("Could not change People.") { try await $0.peopleSetEnabled(on: on) }
    }
}

/// The consent People asks for before it first looks at faces (`confirmTurnOnPeople`).
extension PhotosModel {
    func confirmTurnOnPeople() async -> Bool {
        await confirm(
            title: "Turn on People?",
            message: "Bunkerli Photos will look for faces in your photos and group them by person. It happens on this device, with the system's own face detection: no photo or face ever leaves the device unencrypted. What it finds is stored as encrypted files in your vault, so your other devices see the same people without repeating the work.\n\nFaces are biometric data, so this stays off until you turn it on. By default it only runs while the device is charging. People settings apply to every device using this vault.",
            confirmLabel: "Turn on")
    }
}
