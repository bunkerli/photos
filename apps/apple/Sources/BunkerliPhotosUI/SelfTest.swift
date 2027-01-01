import BunkerliUI
#if os(macOS)
import AppKit
import Foundation
import BunkerliKit

/// `BunkerliPhotos --selftest <server> <username> <password>`: signs in, reads the library and
/// fetches thumbnails the way the grid does, without a window; exits non-zero on a failure.
enum SelfTest {
    final class Sink: TileSink, @unchecked Sendable {
        let lock = NSLock()
        var loaded = 0
        var failed = 0
        func loaded(hash: String, path: String) { lock.lock(); loaded += 1; lock.unlock() }
        func failed(hash: String, message: String) { lock.lock(); failed += 1; lock.unlock() }
        func deferred() {}
    }

    static func check(_ ok: Bool, _ what: String) {
        print(ok ? "ok    " : "FAIL  ", what)
        if !ok { exit(1) }
    }

    /// Runs before the app has a window, so the main thread waits for the run to exit.
    static func runAndExit() -> Never {
        let done = DispatchSemaphore(value: 0)
        Task.detached { await run(); done.signal() }
        done.wait()
        exit(1)
    }

    private static func run() async {
        let args = DevArgs.all
        guard let at = args.firstIndex(of: "--selftest"), args.count > at + 3 else {
            print("usage: BunkerliPhotos --selftest <server> <username> <password>")
            exit(2)
        }
        let dir = NSTemporaryDirectory() + "bunkerli-selftest-\(UUID().uuidString)"
        do {
            let t0 = Date()
            if args.contains("--register") {
                let fresh = try await PhotosApp.register(serverUrl: args[at + 1], username: args[at + 2], password: args[at + 3], inviteCode: nil, dataDir: dir + "-reg")
                _ = try await fresh.refresh(); check(fresh.count() == 0, "a new account has an empty library")
                try await fresh.addSamplePhotos(count: 30)
                await check(try fresh.refresh() && fresh.count() == 30, "30 sample photos added")
            }
            let app = try await PhotosApp.signIn(serverUrl: args[at + 1], username: args[at + 2], password: args[at + 3], dataDir: dir)
            check(true, "signed in as \(app.core().username()) in \(String(format: "%.1f", Date().timeIntervalSince(t0)))s")
            await check(try app.refresh(), "the library loaded")
            let count = Int(app.count())
            check(count > 0, "\(count) photos")
            let first = app.window(start: 0, len: 3)
            check(first.count == 3 && first[0].capturedMs! > first[1].capturedMs!, "newest first")

            _ = app.setLayout(columns: 6, cell: 200, header: 0)
            let sink = Sink()
            let t1 = Date()
            let want = min(count, 120)
            var tickets: [TileTicket] = []
            for i in 0..<want { tickets.append(app.requestThumbnail(index: UInt64(i), high: true, sink: sink)) }
            let deadline = Date().addingTimeInterval(60)
            while Date() < deadline {
                let done = sink.lock.withLock { sink.loaded + sink.failed }
                if done >= want { break }
                try? await Task.sleep(for: .seconds(0.02))
            }
            check(sink.loaded == want, "\(want) thumbnails fetched in \(String(format: "%.2f", Date().timeIntervalSince(t1)))s")
            check(app.cachedThumbnail(index: 0) != nil, "the first is cached on disk")
            _ = tickets

            // A fast scroll fetches nothing new and asks to look at what is ahead.
            var fast = false
            var preload: [UInt64] = []
            var micros: Int64 = 1_000_000
            var y = count > 1000 ? 4000.0 : 0.0
            for _ in 0..<40 {
                micros += 16_667
                y += 60
                let u = app.scroll(pixels: y, viewport: 800, delta: 60, nowMicros: micros)
                fast = fast || u.fast
                preload += u.preload
            }
            check(fast, "a quick scroll is fast")
            check(!preload.isEmpty, "and it looks ahead (\(preload.count) tiles)")
            let cold = app.requestThumbnail(index: UInt64(min(count - 1, 5000)), high: false, sink: sink)
            _ = cold
            check(app.scrollEnded(), "it settles")

            let target = app.photo(index: 0)!
            let before = target.favourite
            _ = try await app.setFavorite(keys: [target.key], on: !before)
            let t2 = Date()
            var shown = false
            while Date().timeIntervalSince(t2) < 5, !shown {
                _ = try await app.reload()
                shown = app.photo(index: 0)!.favourite == !before
                if !shown { try? await Task.sleep(for: .seconds(0.002)) }
            }
            check(shown, "a favourite shows in the local head after \(String(format: "%.0f", Date().timeIntervalSince(t2) * 1000)) ms")
            let syncDeadline = Date().addingTimeInterval(30)
            while Date() < syncDeadline, app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            let status = app.core().syncStatus()
            check(status.pending == 0 && status.failed == 0, "and is sent to the server")
            _ = try await app.setFavorite(keys: [target.key], on: before)

            let original = try await app.original(key: target.key)
            check(FileManager.default.fileExists(atPath: original), "the original downloaded: \((original as NSString).lastPathComponent)")
            check(app.hasOriginalLocally(key: target.key), "and is kept on the device")
            check(app.headerTitle(top: 0, bottom: 0).contains("20"), "the header names the month: \(app.headerTitle(top: 0, bottom: 0))")

            // The system's decoders draw the thumbnails of files added by hand.
            app.core().setThumbnailer(thumbnailer: ImageThumbnailer())
            let folder = NSTemporaryDirectory() + "bunkerli-import-\(UUID().uuidString)"
            try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
            for (i, name) in ["IMG_20240301_101500.png", "IMG_20240302_101500.png"].enumerated() {
                let image = NSImage(size: NSSize(width: 120, height: 80), flipped: false) { rect in
                    NSColor(red: CGFloat(i) * 0.5, green: 0.4, blue: 0.7, alpha: 1).setFill()
                    rect.fill()
                    return true
                }
                let rep = NSBitmapImageRep(data: image.tiffRepresentation!)!
                try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: folder + "/" + name))
            }
            let outcome = try await app.importPaths(paths: [folder])
            check(outcome.added == 2 && outcome.failed.isEmpty, "two photos imported with the system's decoders")
            let importDeadline = Date().addingTimeInterval(60)
            while Date() < importDeadline, app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            _ = try await app.reload()
            let imported = app.window(start: 0, len: UInt64(app.count())).filter { $0.name.hasPrefix("IMG_2024030") }
            check(imported.count == 2 && imported.allSatisfy { $0.thumb != nil && $0.hasMeta }, "they have thumbnails and sidecars")
            await check(try app.details(key: imported[0].key).name == imported[0].name, "and details")

            // Albums, a move to the Archive, and a delete.
            try await app.createAlbum(name: "Trip")
            while app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            _ = try await app.reload()
            await check(try app.addToAlbum(album: "Trip", keys: imported.map(\.key)) == 2, "two photos added to an album")
            while app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            await check(try app.albumPreview(album: "Trip").count == 2, "the album shows both")
            try await app.setAlbumSort(sort: "name", ascending: true)
            check(app.albumSort().sort == "name", "the album sort is kept")
            _ = try app.discoverLibraries()
            let archive = app.libraries().first { $0.name == "Archived" }
            check(archive != nil, "the Archive exists")
            await check(try app.moveToLibrary(keys: [imported[0].key], target: archive!.id).keys.count == 1, "a photo moved to the Archive")
            while app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            _ = try await app.reload()
            _ = try await app.deletePhotos(keys: [imported[1].key])
            while app.core().syncStatus().pending > 0 { try? await Task.sleep(for: .seconds(0.05)) }
            _ = try await app.reload()
            check(app.photoByKey(key: imported[1].key) == nil, "a deleted photo is gone")
            print("selftest passed")
            exit(0)
        } catch {
            print("FAIL   \(error)")
            exit(1)
        }
    }
}
#endif
