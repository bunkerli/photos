// The screenshot (golden) tests' shared part, the same for every platform (features.md "Native
// screenshot tests"): the screen list (tests/ui/screens.json), the golden check, the fixture's
// control API and the Photos cold-start sequence. A platform (platforms/<name>.mjs) only launches
// the app with dev flags, captures the screen as a PNG and, where it has one, pulls to refresh.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { PNG } from 'pngjs';
import pixelmatch from 'pixelmatch';
import { any, findingsError, findingsInFile } from '../lib/stalls.mjs';

export const uiRoot = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
export const repoRoot = path.resolve(uiRoot, '../..');
export const manifest = JSON.parse(fs.readFileSync(path.join(uiRoot, 'screens.json'), 'utf8'));

/** `SNAPSHOT_ONLY=a,b` keeps the screens whose names contain one of them. */
export function wanted(name) {
  const only = (process.env.SNAPSHOT_ONLY ?? '').split(',').filter(Boolean);
  return !only.length || only.some((o) => name.includes(o) || o.includes(name));
}

/** The apps to run (`SNAPSHOT_APPS=photos,keep`; default every app with screens on `platform`). */
export function apps(platform) {
  const asked = (process.env.SNAPSHOT_APPS ?? '').split(',').filter(Boolean);
  return Object.keys(manifest.apps).filter((a) => manifest.apps[a][platform] && (!asked.length || asked.includes(a)));
}

export const screens = (app, platform) => (manifest.apps[app]?.[platform] ?? []).filter((s) => wanted(s.name));
export const stages = (app, platform) => (manifest.apps[app]?.coldstart?.stages ?? []).filter((s) => !s.platforms || s.platforms.includes(platform));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const rel = (p) => path.relative(repoRoot, p);

/**
 * The goldens of one environment: `tests/ui/goldens/<environment>/<app>.<screen>.png`, where the
 * environment names the platform and its version (`ios-27.0-iPhone-18-Pro`, `macos-27`), since
 * rendering differs between them by more than any tolerance should allow. `SNAPSHOT_RECORD`:
 * `all` writes every capture as the golden, `missing` (the default) writes a missing one and fails,
 * `never` (CI) only compares. Results go to `build/snapshot-results/<environment>.json`, a failing
 * capture and its diff to `build/snapshot-failures/<environment>/`.
 */
export class Goldens {
  constructor(environment, platform) {
    this.environment = environment;
    this.platform = platform;
    this.dir = path.join(uiRoot, 'goldens', environment);
    this.failures = path.join(repoRoot, 'build', 'snapshot-failures', environment);
    this.results = path.join(repoRoot, 'build', 'snapshot-results', `${environment}.json`);
    this.record = process.env.SNAPSHOT_RECORD ?? 'missing';
    this.failed = [];
  }

  logFile(name) {
    return path.join(repoRoot, 'build', 'snapshot-logs', this.environment, `${name}.log`);
  }

  /** The dev flag that sends the app's and the core's log of launch `name` to build/snapshot-logs/,
   * emptied first since the app appends to it. */
  logFlag(name) {
    fs.rmSync(this.logFile(name), { force: true });
    return `--log-file ${this.logFile(name)}`;
  }

  /** Fails the shot `app.name` when the log of launch `launch` holds a main-thread stall or a slow
   * core call on the main thread at or over its limit (lib/stalls.mjs). Called after the app quit,
   * when Android's log has been pulled. */
  stalls(app, name, launch) {
    const found = findingsInFile(this.logFile(launch));
    if (!any(found)) return;
    const all = JSON.parse(fs.readFileSync(this.results, 'utf8'));
    const entry = all.apps?.[app]?.[name];
    if (!entry) return;
    const error = findingsError(found, `in launch ${launch}`);
    const failed = entry.result === 'failure' || entry.result === 'error';
    this.note(app, name, { ...entry, stalls: found.stalls, slowFfi: found.ffi, ...(error && !failed ? { result: 'failure', error } : {}) }, !failed);
  }

  /**
   * Compares the PNG `png` with the golden `app.name`, or records it. Regions that move on their own
   * (screens.json `compare.ignore` and a stage's `ignore`, per platform, as fractions of the width and
   * height) are taken from the golden.
   */
  check(app, name, png, ignore) {
    const file = `${app}.${name}.png`;
    const golden = path.join(this.dir, file);
    const capture = path.join(this.failures, file);
    const diff = path.join(this.failures, 'diff', file);
    for (const f of [capture, diff]) fs.rmSync(f, { force: true });
    const exists = fs.existsSync(golden);
    if (this.record === 'all' || (this.record === 'missing' && !exists)) {
      fs.mkdirSync(this.dir, { recursive: true });
      fs.writeFileSync(golden, png);
      return this.note(app, name, exists || this.record === 'all' ? { result: 'recorded' } : { result: 'failure', error: 'no golden yet: recorded this capture as the golden' });
    }
    if (!exists) return this.fail(app, name, png, capture, { error: 'no golden for this environment' });
    const want = PNG.sync.read(fs.readFileSync(golden));
    const got = PNG.sync.read(png);
    if (want.width !== got.width || want.height !== got.height) {
      return this.fail(app, name, png, capture, { error: `size ${got.width}x${got.height} differs from the golden's ${want.width}x${want.height}` });
    }
    const out = new PNG({ width: got.width, height: got.height });
    const { threshold, maxDiffRatio } = manifest.compare;
    for (const r of [...(manifest.compare.ignore?.[this.platform] ?? []), ...(ignore?.[this.platform] ?? [])]) {
      const [x0, x1] = r.x.map((f) => Math.round(f * got.width));
      const [y0, y1] = r.y.map((f) => Math.round(f * got.height));
      for (let y = y0; y < y1; y++) want.data.copy(got.data, (y * got.width + x0) * 4, (y * got.width + x0) * 4, (y * got.width + x1) * 4);
    }
    const differing = pixelmatch(want.data, got.data, out.data, got.width, got.height, { threshold, includeAA: false });
    const ratio = differing / (got.width * got.height);
    if (ratio <= maxDiffRatio) return this.note(app, name, { result: 'success', ratio });
    fs.mkdirSync(path.dirname(diff), { recursive: true });
    fs.writeFileSync(diff, PNG.sync.write(out));
    return this.fail(app, name, png, capture, { ratio, diff: rel(diff), error: `${(ratio * 100).toFixed(3)}% of pixels differ (tolerance ${(maxDiffRatio * 100).toFixed(3)}%)` });
  }

  /** A screen that could not be captured. */
  error(app, name, error) {
    return this.note(app, name, { result: 'error', error: String(error?.message ?? error) });
  }

  fail(app, name, png, capture, entry) {
    fs.mkdirSync(path.dirname(capture), { recursive: true });
    fs.writeFileSync(capture, png);
    return this.note(app, name, { result: 'failure', capture: rel(capture), ...entry });
  }

  note(app, name, entry, counts = true) {
    const all = fs.existsSync(this.results) ? JSON.parse(fs.readFileSync(this.results, 'utf8')) : {};
    const at = new Date().toISOString();
    all.apps ??= {};
    all.apps[app] ??= {};
    all.apps[app][name] = { ...entry, at };
    Object.assign(all, { platform: this.platform, environment: this.environment, at });
    fs.mkdirSync(path.dirname(this.results), { recursive: true });
    fs.writeFileSync(this.results, JSON.stringify(all, null, 2));
    if (counts && (entry.result === 'failure' || entry.result === 'error')) this.failed.push(`${app}.${name}: ${entry.error}`);
    return entry;
  }
}

/**
 * The control API of scripts/snapshot_fixture.py: a fresh seeded server, the gates on the head and
 * download requests the app makes through its proxy, and new commits on the server.
 */
export class Fixture {
  constructor(url = process.env.BUNKERLI_FIXTURE ?? 'http://127.0.0.1:5190') {
    this.url = url;
    this.user = 'demo';
    this.password = 'demo-password-1';
  }

  /** The dev flags that sign the app in to the server through the proxy. */
  get signIn() { return `--ui-test --no-welcome --auto ${this.url} ${this.user} ${this.password}`; }

  async call(method, what, timeout = 120_000) {
    const r = await fetch(`${this.url}/__fixture/${what}`, { method, signal: AbortSignal.timeout(timeout) });
    const body = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(`${what}: ${body.error ?? r.status}`);
    return body;
  }

  /** A fresh copy of the seeded server, every gate open. The first run seeds it, which is slow. */
  fresh() { return this.call('POST', 'fresh', 1_800_000); }
  hold(kind) { return this.call('POST', `hold/${kind}`); }
  release(kind) { return this.call('POST', `release/${kind}`); }
  /** How many requests of `kind` were held so far, for `waitHeld`. */
  async mark(kind) { return (await this.call('GET', `mark/${kind}`)).n ?? 0; }
  /** Waits until a request of `kind` that came after `mark` returned `since` is held. */
  waitHeld(kind, since) { return this.call('GET', `held/${kind}?since=${since}`); }
  /** Waits until the app has made no request for two seconds. */
  waitIdle() { return this.call('GET', 'idle', 310_000); }
  /** Commit `n` (1, 2, …) of four photos newer than the seeded ones, straight to the server. */
  seed(n) { return this.call('POST', `seed/${n}`, 300_000); }
}

/** Gives every file and folder under `dir` the same modification time (2025-10-01 09:00), so the dates an upload keeps do not depend on the checkout. */
function pinTimes(dir) {
  const when = new Date(2025, 9, 1, 9, 0);
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) pinTimes(p);
    fs.utimesSync(p, when, when);
  }
}

/** Launch flags with the words that name a file in tests/ui/fixtures/ made absolute (`--upload keep-files`). */
export function withFixtureFiles(args) {
  return (args ?? '').split(' ').filter(Boolean).map((w) => {
    const p = path.join(uiRoot, 'fixtures', w);
    return fs.existsSync(p) ? p : w;
  }).join(' ');
}

/**
 * Every screen of `app` in screens.json: each a launch signed in to a fresh seeded server with the
 * screen's flags, the screen's wait, then a capture. `app.setup` (Keep's files) runs once first.
 * `device` is the platform's app driver: `launch(flags)`, `capture()`, `quit()`; one with `waitsIdle`
 * also waits for the server to go quiet (thumbnails fetched) before the capture.
 */
export async function runScreens(goldens, fixture, app, device) {
  const list = screens(app, goldens.platform);
  if (!list.length) return;
  await fixture.fresh();
  const setup = manifest.apps[app].setup;
  if (setup) {
    for (const w of setup.split(' ')) {
      const p = path.join(uiRoot, 'fixtures', w);
      if (w && fs.existsSync(p) && fs.statSync(p).isDirectory()) pinTimes(p);
    }
    await device.launch(`${fixture.signIn} ${goldens.logFlag(`${app}.setup`)} ${withFixtureFiles(setup)}`);
    await sleep(8000);
    await fixture.waitIdle();
    await device.quit();
  }
  for (const s of list) {
    try {
      if (s.fresh) await fixture.fresh();
      await device.launch(`${fixture.signIn} ${goldens.logFlag(`${app}.${s.name}`)} ${withFixtureFiles(s.args)}`);
      await sleep((s.delay ?? manifest.delay) * 1000);
      if (device.waitsIdle) {
        await Promise.race([fixture.waitIdle(), sleep(30_000)]);
        await sleep(1500);
      }
      goldens.check(app, s.name, await device.capture(), s.ignore);
    } catch (e) {
      goldens.error(app, s.name, e);
    } finally {
      await device.quit().catch(() => {});
      goldens.stalls(app, s.name, `${app}.${s.name}`);
    }
  }
}

/**
 * The Photos timeline cold-start stages (screens.json "coldstart"), each captured while the
 * fixture holds the request that proves the app reached it, so the app cannot move on while it is
 * captured. "Caught up" is the next head request after the downloads were let go (the pass that
 * applied the head has ended), then no request for two seconds (thumbnails loaded). Stage 4 needs
 * pull to refresh (`device.pullToRefresh`), which only the phone has.
 */
export async function runColdStart(goldens, fixture, device, app = 'photos') {
  const mine = stages(app, goldens.platform).filter((s) => wanted(s.name));
  if (!mine.length) return;
  const names = new Set(stages(app, goldens.platform).map((s) => s.name));
  const refreshes = names.has('cold_4a_refreshing') && device.showsRefresh !== false;
  const stage = async (name) => {
    await device.signedIn?.();
    await sleep(device.stageSettle ?? 1500);
    if (names.has(name)) goldens.check(app, name, await device.capture(), stages(app, goldens.platform).find((s) => s.name === name)?.ignore);
  };
  const catchUp = async (prefix) => {
    await fixture.hold('data');
    const downloads = await fixture.mark('data');
    await fixture.release('head');
    await fixture.waitHeld('data', downloads);
    await stage(`${prefix}_catching_up`);
    await fixture.hold('head');
    const heads = await fixture.mark('head');
    await fixture.release('data');
    await fixture.waitHeld('head', heads);
    await fixture.waitIdle();
  };
  try {
    await fixture.fresh();
    for (const n of [1, 2]) await fixture.seed(n);
    await fixture.hold('head');
    let heads = await fixture.mark('head');
    await device.launch(`${fixture.signIn} ${goldens.logFlag(`${app}.cold_1`)}`);
    await fixture.waitHeld('head', heads);
    await stage('cold_1_first_render');
    await catchUp('cold_2a');
    await stage('cold_2b_caught_up');
    await device.quit();
    goldens.stalls(app, 'cold_2b_caught_up', `${app}.cold_1`);

    for (const n of [3, 4, 5]) await fixture.seed(n);
    heads = await fixture.mark('head');
    await device.launch(`--ui-test --keep-data --no-welcome ${goldens.logFlag(`${app}.cold_3`)}`);
    await fixture.waitHeld('head', heads);
    await stage('cold_3a_cached');
    await catchUp('cold_3b');
    await stage('cold_3c_caught_up');

    if (!refreshes) return;
    for (const n of [6, 7]) await fixture.seed(n);
    await device.pullToRefresh();
    await fixture.hold('data');
    const downloads = await fixture.mark('data');
    await fixture.release('head');
    await fixture.waitHeld('data', downloads);
    await stage('cold_4a_refreshing');
    await fixture.release('data');
    await device.waitRefreshed();
    await fixture.hold('head');
    heads = await fixture.mark('head');
    await fixture.waitHeld('head', heads);
    await fixture.waitIdle();
    await stage('cold_4b_refreshed');
  } finally {
    await fixture.release('head').catch(() => {});
    await fixture.release('data').catch(() => {});
    await device.quit().catch(() => {});
    goldens.stalls(app, refreshes ? 'cold_4b_refreshed' : 'cold_3c_caught_up', `${app}.cold_3`);
  }
}
