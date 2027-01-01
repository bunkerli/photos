#!/usr/bin/perl -0pi
# Patches UniFFI's generated Swift bindings in place (build_kit.sh runs it on every generated
# file) so each call into the core made on the main thread is timed and reported to
# `FfiTiming.onMain` (BunkerliKit/FfiTiming.swift) with the calling method's name and line. Dies
# when the generated helpers no longer look as expected, so a UniFFI update cannot drop it silently.
use strict;
use warnings;

my $n = 0;
$n += s/private func rustCall<T>\(_ callback: \(UnsafeMutablePointer<RustCallStatus>\) -> T\) throws -> T \{\n    let neverThrow: \(\(RustBuffer\) throws -> Never\)\? = nil\n    return try makeRustCall\(callback, errorHandler: neverThrow\)/private func rustCall<T>(_ callback: (UnsafeMutablePointer<RustCallStatus>) -> T, function: StaticString = #function, line: UInt = #line) throws -> T {\n    let neverThrow: ((RustBuffer) throws -> Never)? = nil\n    return try makeRustCall(callback, errorHandler: neverThrow, function: function, line: line)/;
$n += s/    _ callback: \(UnsafeMutablePointer<RustCallStatus>\) -> T\) throws -> T \{\n    try makeRustCall\(callback, errorHandler: errorHandler\)/    _ callback: (UnsafeMutablePointer<RustCallStatus>) -> T, function: StaticString = #function, line: UInt = #line) throws -> T {\n    try makeRustCall(callback, errorHandler: errorHandler, function: function, line: line)/;
$n += s/    errorHandler: \(\(RustBuffer\) throws -> E\)\?\n\) throws -> T \{\n(.*?)    let returnedVal = callback\(&callStatus\)\n/    errorHandler: ((RustBuffer) throws -> E)?,\n    function: StaticString = #function,\n    line: UInt = #line\n) throws -> T {\n$1    let timed = FfiTiming.onMain != nil && Thread.isMainThread\n    let started = timed ? DispatchTime.now().uptimeNanoseconds : 0\n    let returnedVal = callback(&callStatus)\n    if timed { FfiTiming.onMain?(function, line, DispatchTime.now().uptimeNanoseconds - started) }\n/s;
die "time_ffi_calls.pl: expected 3 helpers in $ARGV, patched $n\n" unless $n == 3;
