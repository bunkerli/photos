import Foundation

/// Dev runs: every call into the Rust core made on the main thread reports the generated binding's
/// method, its line in the bindings and how long it took, in nanoseconds. `build_kit.sh` patches
/// the generated `makeRustCall` to call it (`time_ffi_calls.pl`); BunkerliUI's `StallWatch` sets it.
public enum FfiTiming {
    nonisolated(unsafe) public static var onMain: ((StaticString, UInt, UInt64) -> Void)?
}
