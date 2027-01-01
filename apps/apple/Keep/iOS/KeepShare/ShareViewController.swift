import FileProvider
import UIKit
import UniformTypeIdentifiers

/// Saves what was shared. With Keep's location in the Files app, the system's own save screen
/// opens on it, and the files put there together become one version. Without it (switched off, or
/// the app not opened since it was installed) they are staged in the App Group's Inbox, and Keep
/// asks where to put them when it next opens (`ShareInbox`), which this screen says.
///
/// Files are moved, never read into memory: an extension may use only about 120 MB.
/// Staged filenames are `"<uuid>__<original name>"` so the host app can recover a clean display
/// name without a separate metadata file.
class ShareViewController: UIViewController, UIDocumentPickerDelegate {
  private static let appGroupId = "group.com.bunkerli"
  /// The Files location of the open account, kept by the app (`FinderLocation`).
  private static let locationKey = "share.filesLocation"

  private let work = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
  private var loading: Task<Void, Never>?

  private let spinner = UIActivityIndicatorView(style: .large)
  private let titleLabel = UILabel()
  private let detail = UILabel()
  private let button = UIButton(configuration: .borderedProminent())

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .systemBackground
    layOut()
    show(title: "Preparing…", detail: nil, button: "Cancel", busy: true)
    loading = Task { await run() }
  }

  private func run() async {
    let providers = (extensionContext?.inputItems as? [NSExtensionItem])?.compactMap(\.attachments).flatMap { $0 } ?? []
    var files: [URL] = []
    var failed = 0
    do {
      try FileManager.default.createDirectory(at: work, withIntermediateDirectories: true)
    } catch {
      return finish(title: "Couldn't save", detail: error.localizedDescription)
    }
    for provider in providers {
      if Task.isCancelled { return }
      if let file = await SharedFile.load(provider, into: work) { files.append(file) } else { failed += 1 }
    }
    if Task.isCancelled { return }
    guard !files.isEmpty else {
      return finish(title: "Couldn't save", detail: failed == 1 ? "The file could not be read." : "The files could not be read.")
    }
    if failed > 0, !(await askToContinue(files.count, failed)) { return cancel() }
    if let location = UserDefaults(suiteName: Self.appGroupId)?.dictionary(forKey: Self.locationKey) as? [String: String] {
      await saveToFiles(files, location: location)
    } else {
      stage(files)
    }
  }

  // MARK: the Files location

  private func saveToFiles(_ files: [URL], location: [String: String]) async {
    let picker = UIDocumentPickerViewController(forExporting: files, asCopy: true)
    picker.delegate = self
    picker.shouldShowFileExtensions = true
    picker.directoryURL = await Self.root(of: location)
    present(picker, animated: true)
  }

  /// Where the save screen opens; nil when the system does not say, and it opens where it last was.
  private static func root(of location: [String: String]) async -> URL? {
    guard let id = location["id"], let name = location["name"] else { return nil }
    let domain = NSFileProviderDomain(identifier: NSFileProviderDomainIdentifier(id), displayName: name)
    return try? await NSFileProviderManager(for: domain)?.getUserVisibleURL(for: .rootContainer)
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { complete() }

  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { cancel() }

  // MARK: the Inbox

  private func stage(_ files: [URL]) {
    guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroupId) else {
      return finish(title: "Couldn't save", detail: "Open Bunkerli Drive once, then share again.")
    }
    let inbox = container.appendingPathComponent("Inbox", isDirectory: true)
    var staged: [URL] = []
    do {
      try FileManager.default.createDirectory(at: inbox, withIntermediateDirectories: true)
      for file in files {
        let destination = inbox.appendingPathComponent("\(UUID().uuidString)__\(file.lastPathComponent)")
        try FileManager.default.moveItem(at: file, to: destination)
        staged.append(destination)
      }
    } catch {
      staged.forEach { try? FileManager.default.removeItem(at: $0) }
      return finish(title: "Couldn't save", detail: error.localizedDescription)
    }
    finish(title: "One more step", detail: "Open Bunkerli Drive to choose where to save \(files.count == 1 ? "this file" : "these \(files.count) files").")
  }

  // MARK: the screen

  private var answer: CheckedContinuation<Bool, Never>?

  private func askToContinue(_ ready: Int, _ failed: Int) async -> Bool {
    await withCheckedContinuation { continuation in
      answer = continuation
      show(
        title: failed == 1 ? "1 file could not be read" : "\(failed) files could not be read", detail: nil,
        button: ready == 1 ? "Save the other one" : "Save the other \(ready)", busy: false)
    }
  }

  private func finish(title: String, detail: String) {
    show(title: title, detail: detail, button: "Done", busy: false)
    UIAccessibility.post(notification: .screenChanged, argument: titleLabel)
  }

  private func show(title: String, detail text: String?, button label: String, busy: Bool) {
    titleLabel.text = title
    detail.text = text
    detail.isHidden = text == nil
    button.configuration?.title = label
    if busy { spinner.startAnimating() } else { spinner.stopAnimating() }
  }

  private func pressed() {
    if let answer {
      self.answer = nil
      show(title: "Preparing…", detail: nil, button: "Cancel", busy: true)
      answer.resume(returning: true)
    } else if spinner.isAnimating {
      cancel()
    } else {
      complete()
    }
  }

  private func layOut() {
    titleLabel.font = .preferredFont(forTextStyle: .headline)
    detail.font = .preferredFont(forTextStyle: .subheadline)
    detail.textColor = .secondaryLabel
    for label in [titleLabel, detail] {
      label.adjustsFontForContentSizeCategory = true
      label.numberOfLines = 0
      label.textAlignment = .center
    }
    button.addAction(UIAction { [weak self] _ in self?.pressed() }, for: .primaryActionTriggered)
    let stack = UIStackView(arrangedSubviews: [spinner, titleLabel, detail, button])
    stack.axis = .vertical
    stack.alignment = .center
    stack.spacing = 12
    stack.setCustomSpacing(24, after: detail)
    stack.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(stack)
    NSLayoutConstraint.activate([
      stack.centerYAnchor.constraint(equalTo: view.centerYAnchor),
      stack.centerXAnchor.constraint(equalTo: view.centerXAnchor),
      stack.widthAnchor.constraint(lessThanOrEqualTo: view.widthAnchor, constant: -48),
      stack.widthAnchor.constraint(lessThanOrEqualToConstant: 420),
    ])
  }

  // MARK: ending

  private func complete() {
    cleanUp()
    extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
  }

  private func cancel() {
    loading?.cancel()
    cleanUp()
    extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
  }

  private func cleanUp() { try? FileManager.default.removeItem(at: work) }
}

/// One shared item as a file of its own, under the name it was shared with.
enum SharedFile {
  static func load(_ provider: NSItemProvider, into directory: URL) async -> URL? {
    if let type = bestType(provider.registeredTypeIdentifiers) {
      let file: URL? = await withCheckedContinuation { done in
        _ = provider.loadFileRepresentation(forTypeIdentifier: type) { url, _ in
          done.resume(returning: url.flatMap { keep($0, named: $0.lastPathComponent, in: directory) })
        }
      }
      if let file { return file }
    }
    return await loadItem(provider, into: directory)
  }

  /// The type to ask for: the picture or video itself before anything else it is offered as.
  static func bestType(_ identifiers: [String]) -> String? {
    let offered = identifiers.compactMap { id in UTType(id).map { (id, $0) } }.filter { !$0.1.conforms(to: .url) }
    for wanted in [UTType.image, .audiovisualContent, .data, .directory] {
      if let found = offered.first(where: { $0.1.conforms(to: wanted) }) { return found.0 }
    }
    return nil
  }

  /// An app that shares an object instead of a file: a file's address, bytes or a picture.
  private static func loadItem(_ provider: NSItemProvider, into directory: URL) async -> URL? {
    let types = [UTType.fileURL, .image, .movie, .data]
    guard let type = types.first(where: { provider.hasItemConformingToTypeIdentifier($0.identifier) }) else { return nil }
    return await withCheckedContinuation { done in
      provider.loadItem(forTypeIdentifier: type.identifier) { item, _ in
        let name = provider.suggestedName ?? "Shared"
        switch item {
        case let url as URL where url.isFileURL:
          let opened = url.startAccessingSecurityScopedResource()
          defer { if opened { url.stopAccessingSecurityScopedResource() } }
          let destination = free(url.lastPathComponent, in: directory)
          done.resume(returning: (try? FileManager.default.copyItem(at: url, to: destination)).map { destination })
        case let data as Data:
          let destination = free(named(name, type), in: directory)
          done.resume(returning: (try? data.write(to: destination)).map { destination })
        case let image as UIImage:
          let destination = free(named(name, .png), in: directory)
          done.resume(returning: (try? image.pngData()?.write(to: destination)).map { destination })
        default:
          done.resume(returning: nil)
        }
      }
    }
  }

  private static func named(_ name: String, _ type: UTType) -> String {
    guard (name as NSString).pathExtension.isEmpty, let ext = type.preferredFilenameExtension else { return name }
    return "\(name).\(ext)"
  }

  /// The system deletes its file once the handler returns, so it is moved out of the way.
  private static func keep(_ url: URL, named name: String, in directory: URL) -> URL? {
    let destination = free(name, in: directory)
    let files = FileManager.default
    if (try? files.moveItem(at: url, to: destination)) != nil { return destination }
    return (try? files.copyItem(at: url, to: destination)).map { destination }
  }

  /// `name` in `directory`, numbered when another shared file already has it.
  static func free(_ name: String, in directory: URL) -> URL {
    let safe = name.replacingOccurrences(of: "/", with: "_")
    let base = (safe as NSString).deletingPathExtension
    let ext = (safe as NSString).pathExtension
    var candidate = directory.appendingPathComponent(safe)
    var n = 2
    while FileManager.default.fileExists(atPath: candidate.path) {
      candidate = directory.appendingPathComponent(ext.isEmpty ? "\(base) \(n)" : "\(base) \(n).\(ext)")
      n += 1
    }
    return candidate
  }
}
