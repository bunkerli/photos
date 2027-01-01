// The Android emulator through adb alone: the app is started with its dev flags as the
// `bunkerli_dev` intent extra (MainActivity.kt) and the capture is the display (`screencap`).
// tests/ui/snapshots.sh boots the emulator, installs the build, forwards the fixture's port and
// pins the status bar (System UI demo mode) first.
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const avd = process.env.ANDROID_AVD ?? 'bunkerli_spike';
const api = process.env.ANDROID_API ?? '';

export const name = 'android';
export const environment = `android-${api}-${avd}`.replace(/ /g, '-');

const adb = (...args) => execFileSync('adb', args, { maxBuffer: 64 << 20 });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** A device for one app (`spec.id`: its package). */
export async function open(spec) {
  return new AndroidApp(spec.id);
}

class AndroidApp {
  constructor(id) {
    this.id = id;
    this.waitsIdle = true;
    this.stageSettle = 4000;
  }

  async launch(flags) {
    adb('shell', 'am', 'force-stop', this.id);
    this.log = flags.match(/--log-file (\S+)/)?.[1];
    flags = flags.replace(/--log-file \S+/, '');
    adb('logcat', '-c');
    adb('shell', 'am', 'start', '-W', '-n', `${this.id}/.MainActivity`, '--es', 'bunkerli_dev', `'${flags.replace(/'/g, '')}'`);
    await sleep(500);
  }

  /** Waits (up to 30 s) until the sign-in screen has gone: signing in can outlast a held request. */
  async signedIn() {
    for (let i = 0; i < 30; i++) {
      try {
        adb('shell', 'uiautomator', 'dump', '/sdcard/ui.xml');
        if (!adb('shell', 'cat', '/sdcard/ui.xml').toString().includes('Signing in')) return;
      } catch {}
      await sleep(1000);
    }
  }

  async capture() {
    return adb('exec-out', 'screencap', '-p');
  }

  async pullToRefresh() {
    throw new Error('pull to refresh is not captured on Android');
  }

  async waitRefreshed() {}

  async quit() {
    if (this.log) {
      mkdirSync(path.dirname(this.log), { recursive: true });
      writeFileSync(this.log, adb('logcat', '-d', '-v', 'time'));
      this.log = undefined;
    }
    adb('shell', 'am', 'force-stop', this.id);
  }

  async close() {}
}
