import BunkerliKit
import Testing
@testable import BunkerliUI

@Suite struct SignInMessagesTests {
    @Test(arguments: [
        ("invalid_credentials", "Wrong username or password."),
        ("login_locked", "Too many failed attempts. Try again in a few minutes."),
        ("username_taken", "That username is already taken."),
        ("invalid_username", "Usernames are 3-64 characters: letters, digits and . _ @ + -"),
        ("invalid_invite_code", "That invite code isn't valid."),
        ("registration_closed", "This server is not accepting new accounts."),
        ("connection refused", "Could not connect: connection refused"),
    ])
    func serverErrorsReadAsSentences(_ server: String, _ shown: String) {
        #expect(SessionModel.describeSignIn(ApiError.Failed(message: server)) == shown)
    }

    @Test func onlyAWrongPasswordReadsAsOne() {
        #expect(SessionModel.isWrongPassword(ApiError.Failed(message: "The password is wrong.")))
        #expect(!SessionModel.isWrongPassword(ApiError.Failed(message: "connection refused")))
        #expect(!SessionModel.isWrongPassword(ApiError.Cancelled))
    }

    @Test func aCancelledCallSaysSo() {
        #expect(SessionModel.describe(ApiError.Cancelled) == "Cancelled")
    }
}
