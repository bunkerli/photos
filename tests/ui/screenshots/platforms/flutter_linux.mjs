// The Flutter app (apps/flutter) on Linux, under a virtual display (`xvfb-run` in CI): started
// directly with its dev flags in `BUNKERLI_DEV` and captured as on the Mac (platforms/macos.mjs): each
// SIGUSR1 makes the app write its picture (lib/app/snapshot.dart). Its own goldens, and the same
// waits as Android for the core to go quiet before each capture.
import fs from 'node:fs';
import { spawn } from 'node:child_process';
import { manifest } from '../harness.mjs';
import { MacApp } from './macos.mjs';

export const name = 'flutter_linux';
export const environment = 'flutter-linux';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

class LinuxApp extends MacApp {
  constructor(executable) {
    super(executable);
    this.executable = executable;
    this.child = null;
  }

  async launch(flags) {
    await this.quit();
    fs.rmSync(this.dir, { recursive: true, force: true });
    fs.mkdirSync(this.dir, { recursive: true });
    this.taken = 0;
    const dev = `${flags} --snapshot-on-signal ${this.dir} --snapshot-size ${manifest.windowSize}`;
    this.child = spawn(this.executable, [], { env: { ...process.env, BUNKERLI_DEV: dev, GTK_THEME: 'Adwaita' }, stdio: 'ignore' });
    this.child.on('exit', () => { this.child = null; });
    await sleep(500);
    if (!this.pid()) throw new Error('the app did not start');
  }

  pid() {
    return this.child?.pid ?? null;
  }
}

export async function open(spec) {
  const app = new LinuxApp(spec.flutterLinuxApp);
  app.waitsIdle = true;
  app.stageSettle = 4000;
  return app;
}
