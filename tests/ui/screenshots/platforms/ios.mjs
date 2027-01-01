// The iOS simulator through Appium's XCUITest driver: it installs and launches the app with its dev
// flags in `BUNKERLI_DEV` and pulls to refresh. The capture is the simulator's display (`simctl io
// screenshot`): XCTest's own screenshot is a re-rendering that leaves out the Dynamic Island,
// changes the colours and drew Favorites' status bar white while the screen showed it dark.
// tests/ui/snapshots.sh boots the simulator and pins its status bar and appearance first.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { remote } from 'webdriverio';

const udid = process.env.IOS_UDID;
const device = process.env.IOS_DEVICE;
const version = process.env.IOS_VERSION;

export const name = 'ios';
export const environment = `ios-${version}-${device}`.replace(/ /g, '-');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** A driver session for one app (`spec`: its bundle id and built .app from ui-test.env). */
export async function open(spec) {
  const driver = await remote({
    logLevel: 'error',
    hostname: '127.0.0.1',
    port: Number(process.env.APPIUM_PORT ?? 4723),
    connectionRetryTimeout: 600_000,
    capabilities: {
      platformName: 'iOS',
      'appium:automationName': 'XCUITest',
      'appium:udid': udid,
      'appium:deviceName': device,
      'appium:platformVersion': version,
      'appium:app': spec.iosApp,
      'appium:bundleId': spec.id,
      'appium:autoLaunch': false,
      'appium:noReset': true,
      'appium:newCommandTimeout': 600,
      'appium:wdaLaunchTimeout': 600_000,
    },
  });
  return new PhoneApp(driver, spec.id);
}

class PhoneApp {
  constructor(driver, bundleId) {
    this.driver = driver;
    this.bundleId = bundleId;
    this.file = path.join(os.tmpdir(), `bunkerli-ios-${process.pid}.png`);
  }

  async launch(flags) {
    await this.driver.execute('mobile: terminateApp', { bundleId: this.bundleId });
    await this.driver.execute('mobile: launchApp', { bundleId: this.bundleId, environment: { BUNKERLI_DEV: flags } });
  }

  async capture() {
    fs.rmSync(this.file, { force: true });
    execFileSync('xcrun', ['simctl', 'io', udid, 'screenshot', '--type=png', this.file], { stdio: 'ignore' });
    return fs.readFileSync(this.file);
  }

  refreshControl() { return this.driver.$('-ios predicate string:label CONTAINS[c] "refresh"'); }

  /** Before iOS 27 the running refresh control is not in the element tree, so the pull can't be told from a missed one. */
  get showsRefresh() { return Number.parseInt(version, 10) >= 27; }

  /** Pulls the grid down until the refresh control is running, up to three times. */
  async pullToRefresh() {
    const { width, height } = await this.driver.getWindowSize();
    const x = Math.round(width / 2), y = Math.round(height * 0.3);
    for (let i = 0; i < 3; i++) {
      if (i === 0) {
        await this.driver.performActions([{
          type: 'pointer', id: 'finger', parameters: { pointerType: 'touch' },
          actions: [
            { type: 'pointerMove', duration: 0, x, y },
            { type: 'pointerDown', button: 0 },
            { type: 'pause', duration: 100 },
            { type: 'pointerMove', duration: 600, x, y: y + 360 },
            { type: 'pointerUp', button: 0 },
          ],
        }]);
        await this.driver.releaseActions();
      } else {
        await this.driver.execute('mobile: dragFromToForDuration', { duration: 0.3, fromX: x, fromY: y, toX: x, toY: Math.round(height * 0.9) });
      }
      await sleep(300);
      if (await this.refreshControl().isExisting()) return;
    }
    const dir = path.join(path.dirname(new URL(import.meta.url).pathname), '..', '..', '..', '..', 'build', 'snapshot-logs', environment);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, 'pull-to-refresh.xml'), await this.driver.getPageSource());
    throw new Error(`the pull did not start a refresh (the screen's elements: build/snapshot-logs/${environment}/pull-to-refresh.xml)`);
  }

  async waitRefreshed() {
    await this.driver.waitUntil(async () => !(await this.refreshControl().isExisting()), { timeout: 90_000, interval: 500, timeoutMsg: 'the refresh did not end within 90 s' });
  }

  async quit() { await this.driver.execute('mobile: terminateApp', { bundleId: this.bundleId }); }

  async close() { await this.driver.deleteSession(); }
}
