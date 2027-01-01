// macOS: the app is started in the background with `open -g` (never made the frontmost app, so a
// run does not take over the Mac while someone works on it), its dev flags in `BUNKERLI_DEV` and App
// Nap off so a covered window keeps drawing, and stopped with SIGTERM. No UI automation is needed:
// the capture is the app's own picture of its window (`--snapshot-on-signal`: each SIGUSR1 writes
// the next <n>.png; `--snapshot-size` sets the content size, light appearance and legacy scroll
// bars, at 1x without the shadow), which reads the window's own pixels, so other windows over it,
// the desktop behind the sidebar's material, the display's scale and the input devices do not
// change it. There is no pull to refresh on the Mac.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { manifest } from '../harness.mjs';

export const name = 'macos';
// Read only on a Mac: platforms/flutter_linux.mjs builds on MacApp.
export const environment = process.platform === 'darwin' ? `macos-${execFileSync('sw_vers', ['-productVersion'], { encoding: 'utf8' }).trim().split('.')[0]}` : 'macos';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The app (`spec`: its built .app from ui-test.env). */
export async function open(spec) {
  return new MacApp(spec.macApp);
}

export class MacApp {
  constructor(bundle) {
    this.bundle = bundle;
    this.executable = path.join(bundle, 'Contents', 'MacOS', path.basename(bundle, '.app'));
    this.dir = path.join(os.tmpdir(), `bunkerli-mac-${process.pid}`);
    this.taken = 0;
  }

  async launch(flags) {
    await this.quit();
    fs.rmSync(this.dir, { recursive: true, force: true });
    fs.mkdirSync(this.dir, { recursive: true });
    this.taken = 0;
    const dev = `${flags} --snapshot-on-signal ${this.dir} --snapshot-size ${manifest.windowSize}`;
    execFileSync('open', ['-g', '-n', '-F', '--env', `BUNKERLI_DEV=${dev}`, this.bundle, '--args', '-NSAppSleepDisabled', 'YES']);
    for (let waited = 0; !this.pid(); waited += 100) {
      if (waited > 30_000) throw new Error('the app did not start');
      await sleep(100);
    }
  }

  pid() {
    try {
      return Number(execFileSync('pgrep', ['-n', '-f', this.executable], { encoding: 'utf8' }).trim()) || null;
    } catch {
      return null;
    }
  }

  async capture() {
    const pid = this.pid();
    if (!pid) throw new Error('the app is not running');
    this.taken += 1;
    const file = path.join(this.dir, `${this.taken}.png`);
    process.kill(pid, 'SIGUSR1');
    for (let waited = 0; !fs.existsSync(file); waited += 100) {
      if (waited > 15_000 || !this.pid()) throw new Error('the app did not write its snapshot');
      await sleep(100);
    }
    return fs.readFileSync(file);
  }

  async pullToRefresh() { throw new Error('macOS has no pull to refresh'); }
  async waitRefreshed() {}

  async quit() {
    for (let pid = this.pid(), waited = 0; pid; pid = this.pid(), waited += 100) {
      try { process.kill(pid, waited > 10_000 ? 'SIGKILL' : 'SIGTERM'); } catch {}
      await sleep(100);
    }
  }

  async close() { await this.quit(); }
}
