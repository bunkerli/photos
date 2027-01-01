import Foundation
import BunkerliKit
import SwiftUI
import Testing
@testable import BunkerliUI

@Suite struct MaterializeProgressTests {
    @Test func fractionGoesByBytesWhenSizesAreKnown() {
        #expect(MaterializeProgress(filesDone: 1, filesTotal: 4, bytesDone: 30, bytesTotal: 40).fraction == 0.75)
    }

    @Test func fractionGoesByFilesOtherwise() {
        #expect(MaterializeProgress(filesDone: 1, filesTotal: 4).fraction == 0.25)
        #expect(MaterializeProgress().fraction == 0)
    }

    @Test func fractionStaysBetweenZeroAndOne() {
        #expect(MaterializeProgress(bytesDone: 50, bytesTotal: 40).fraction == 1)
        #expect(MaterializeProgress(filesDone: -1, filesTotal: 4).fraction == 0)
    }
}

@MainActor
@Suite struct RunWithProgressTests {
    final class Flag: @unchecked Sendable {
        var raised = false
    }

    /// A dialog already open, whose close tells whether the progress dialog replaced it.
    func modelWithOpenDialog() -> (SessionModel, Flag) {
        let model = SessionModel()
        let closed = Flag()
        var open = PresentedDialog(content: AnyView(EmptyView()), dismiss: {})
        open.close = { closed.raised = true }
        model.dialog = open
        return (model, closed)
    }

    @Test func quickWorkShowsNoDialog() async throws {
        let (model, replaced) = modelWithOpenDialog()
        let value = try await model.runWithProgress(title: "Preparing", showAfter: .seconds(5)) { _ in 7 }
        #expect(value == 7)
        #expect(!replaced.raised)
        #expect(model.dialog != nil)
    }

    @Test func slowWorkShowsTheDialogAndTakesItAwayAfter() async throws {
        let (model, replaced) = modelWithOpenDialog()
        let value = try await model.runWithProgress(title: "Downloading", showAfter: .milliseconds(10)) { _ in
            try await Task.sleep(for: .milliseconds(400))
            return "done"
        }
        #expect(value == "done")
        #expect(replaced.raised)
        #expect(model.dialog == nil)
    }

    @Test func cancellingAnswersNilAtOnce() async throws {
        let model = SessionModel()
        let started = Date()
        let value = try await model.runWithProgress(title: "Downloading", showAfter: .seconds(5)) { run in
            run.cancel()
            try? await Task.sleep(for: .seconds(10))
            return 1
        }
        #expect(value == nil)
        #expect(Date().timeIntervalSince(started) < 5)
    }

    @Test func cancellingTheCallerCancelsTheRun() async throws {
        let model = SessionModel()
        let caller = Task { @MainActor in
            try await model.runWithProgress(title: "Downloading", showAfter: .seconds(5)) { run in
                while !run.isCancelled { try? await Task.sleep(for: .milliseconds(5)) }
                return 1
            }
        }
        try await Task.sleep(for: .milliseconds(50))
        caller.cancel()
        #expect(try await caller.value == nil)
    }

    @Test func aCancelledTaskAnswersNil() async throws {
        let value: Int? = try await SessionModel().runWithProgress(title: "Downloading") { _ in throw CancellationError() }
        #expect(value == nil)
    }

    @Test func aFailureIsThrown() async {
        await #expect(throws: ApiError.Failed(message: "disk full")) {
            let _: Int? = try await SessionModel().runWithProgress(title: "Downloading") { _ in throw ApiError.Failed(message: "disk full") }
        }
    }
}
