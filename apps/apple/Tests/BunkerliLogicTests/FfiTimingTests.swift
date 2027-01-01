import Foundation
import Testing
import BunkerliKit

@Suite(.serialized) struct FfiTimingTests {
    @Test @MainActor func aCoreCallOnTheMainThreadIsReportedWithItsMethod() {
        var reported: [String] = []
        FfiTiming.onMain = { function, _, _ in reported.append("\(function)") }
        defer { FfiTiming.onMain = nil }
        _ = eula()
        #expect(reported.contains("eula()"))
    }

    @Test func aCoreCallOffTheMainThreadIsNotReported() async {
        final class Seen: @unchecked Sendable { var any = false }
        let seen = Seen()
        await MainActor.run { FfiTiming.onMain = { _, _, _ in seen.any = true } }
        await Task.detached { _ = eula() }.value
        await MainActor.run { FfiTiming.onMain = nil }
        #expect(!seen.any)
    }
}
