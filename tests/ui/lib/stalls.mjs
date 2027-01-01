// Main-thread stalls (features.md "Main-thread stall check"): dev runs of the apps log
// `STALL main thread blocked <ms> ms` whenever their main thread (the Flutter UI isolate) could not
// answer for 100 ms or more, and the Apple apps `SLOW FFI on main <method> (bindings line <n>) <ms> ms`
// for a call into the core on the main thread of 2 ms or more. The UI tests and the screenshot runs
// fail on a stall of STALL_LIMIT_MS or more: 500 by default, twice Apple's hang threshold, since the
// tests run unoptimised debug builds on a simulator, where SwiftUI's own layout passes reach
// 100–370 ms. They fail on a core call of FFI_LIMIT_MS (default 16, a frame at 60 Hz) or more: the
// core is built optimised, and the main thread may only read what it has worked out already.
import fs from 'node:fs';

export const stallLimitMs = Number(process.env.STALL_LIMIT_MS ?? 500);
export const ffiLimitMs = Number(process.env.FFI_LIMIT_MS ?? 16);
/** The library spec's scroll step holds stalls to this tighter limit (SCROLL_STALL_LIMIT_MS). */
export const scrollStallLimitMs = Number(process.env.SCROLL_STALL_LIMIT_MS ?? 250);

/** The stalls (ms) and slow core calls ({ call, ms }) in the log text `text`, in order. */
export function findingsIn(text) {
  return {
    stalls: [...text.matchAll(/STALL main thread blocked (\d+) ms/g)].map((m) => Number(m[1])),
    ffi: [...text.matchAll(/SLOW FFI on main (.+?) \(bindings line (\d+)\) (\d+) ms/g)].map((m) => ({ call: `${m[1]} (bindings line ${m[2]})`, ms: Number(m[3]) })),
  };
}

/** The findings in the log file `file` (none when it is missing). */
export function findingsInFile(file) {
  return findingsIn(file && fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '');
}

/** The findings in `all` after the first `seen` of each kind. */
export function since(all, seen) {
  return { stalls: all.stalls.slice(seen.stalls.length), ffi: all.ffi.slice(seen.ffi.length) };
}

export const any = (f) => f.stalls.length + f.ffi.length > 0;

/** Every finding, for a failed step's message. */
export function describe(f) {
  const parts = [];
  if (f.stalls.length) parts.push(`main-thread stalls: ${f.stalls.join(', ')} ms`);
  if (f.ffi.length) parts.push(`slow core calls on the main thread: ${f.ffi.map((c) => `${c.call} ${c.ms} ms`).join(', ')}`);
  return parts.join('; ');
}

/** Why `f` fails, or null when nothing reaches its limit (`stallMs` overrides the stall limit). */
export function findingsError(f, where, { stallMs = stallLimitMs } = {}) {
  const stalls = f.stalls.filter((ms) => ms >= stallMs);
  const ffi = f.ffi.filter((c) => c.ms >= ffiLimitMs);
  const parts = [];
  if (stalls.length) parts.push(`the main thread was blocked for ${stalls.join(', ')} ms ${where} (limit ${stallMs} ms)`);
  if (ffi.length) parts.push(`core calls on the main thread took ${ffi.map((c) => `${c.call} ${c.ms} ms`).join(', ')} ${where} (limit ${ffiLimitMs} ms)`);
  return parts.length ? `${parts.join('; ')}; every finding: ${describe(f)}` : null;
}
