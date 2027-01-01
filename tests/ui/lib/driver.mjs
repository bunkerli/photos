// One WebDriver session per spec file, for the platform in PLATFORM (web, ios, mac or android).
// Elements are found by the same test id on every platform: `data-testid` on the web,
// `accessibilityIdentifier` in the Apple apps, `Semantics.identifier` (the resource id) in the
// Flutter app on Android. Run through tests/ui/run.sh, which starts the
// throwaway server and seeded account; never point this at a real server.
import { test } from 'node:test';
import { execFileSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { remote } from 'webdriverio';
import { any, describe, findingsError, findingsIn, findingsInFile, since } from './stalls.mjs';

export const platform = process.env.PLATFORM ?? 'web';
export const account = { user: process.env.WEB_USER ?? 'demo', password: process.env.WEB_PASSWORD ?? 'demo-password-1' };
export const photoCount = Number(process.env.PHOTOS ?? 0);
export const isAndroid = platform === 'android';
export const isPhone = platform === 'ios' || isAndroid;

/** Whether the app under test was built with `feature` (faceRecognition, semanticSearch,
 * shareLinks), which run.sh reads from the Apple app's Local.xcconfig. */
export const built = (feature) => !(process.env.EXCLUDED_FEATURES ?? '').split(' ').includes(feature);

const adb = (...args) => execFileSync('adb', args).toString();

/** Phones: puts `files` in the device's own photo library (the simulator's Photos, the
 * emulator's gallery), keeping their names. */
export function addDevicePhotos(files) {
  if (platform === 'ios') return execFileSync('xcrun', ['simctl', 'addmedia', process.env.IOS_UDID, ...files]);
  for (const file of files) adb('push', file, `/sdcard/Pictures/${basename(file)}`);
  adb('shell', 'content', 'call', '--method', 'scan_volume', '--uri', 'content://media', '--arg', 'external_primary');
}

/** Phones: how many photos in the device's library are named `prefix…`, leaving out the ones in
 * its trash (Recently Deleted on iOS). */
export function devicePhotoCount(prefix) {
  if (platform === 'ios') {
    const db = join(homedir(), 'Library/Developer/CoreSimulator/Devices', process.env.IOS_UDID, 'data/Media/PhotoData/Photos.sqlite');
    const sql = `select count(*) from ZASSET a join ZADDITIONALASSETATTRIBUTES b on b.ZASSET = a.Z_PK where a.ZTRASHEDSTATE = 0 and b.ZORIGINALFILENAME like '${prefix}%';`;
    return Number(execFileSync('sqlite3', ['-readonly', db, sql]).toString().trim());
  }
  return adb('shell', 'content query --uri content://media/external/images/media --projection _display_name')
    .split('\n')
    .filter((l) => l.includes(`_display_name=${prefix}`)).length;
}


function capabilities(args) {
  const env = { BUNKERLI_DEV: ['--ui-test', ...args].join(' ') };
  const defaults = ['-server', process.env.API_URL];
  switch (platform) {
    case 'web':
      return { browserName: 'chrome', 'goog:chromeOptions': { args: ['--headless=new', '--window-size=1280,800'] } };
    case 'ios':
      return {
        platformName: 'iOS',
        'appium:automationName': 'XCUITest',
        'appium:deviceName': process.env.IOS_DEVICE ?? 'iPhone 17 Pro',
        'appium:udid': process.env.IOS_UDID,
        'appium:platformVersion': process.env.IOS_VERSION,
        'appium:app': process.env.APP_IOS_PATH,
        'appium:processArguments': { args: defaults, env },
        'appium:newCommandTimeout': 300,
        // iOS's password AutoFill offers to save each password signed in with, in a panel over the
        // app that takes every tap until answered (and, on a new account, suggests a strong
        // password). The test device has AutoFill off, as a person without a password manager would.
        'appium:autoFillPasswords': false,
      };
    case 'android':
      return {
        platformName: 'Android',
        'appium:automationName': 'UiAutomator2',
        'appium:app': process.env.APP_ANDROID_PATH,
        'appium:appPackage': process.env.APP_ID,
        'appium:appActivity': '.MainActivity',
        // The dev options reach the Flutter app as its entrypoint arguments (MainActivity.kt).
        'appium:optionalIntentArguments': `--es bunkerli_dev "${[env.BUNKERLI_DEV, ...defaults].join(' ')}"`,
        'appium:newCommandTimeout': 300,
        'appium:autoGrantPermissions': true,
        'appium:enforceAppInstall': true,
      };
    case 'mac':
      return {
        platformName: 'mac',
        'appium:automationName': 'Mac2',
        'appium:appPath': process.env.APP_MAC_PATH,
        'appium:bundleId': process.env.APP_ID,
        'appium:arguments': defaults,
        'appium:environment': env,
      };
    default:
      throw new Error(`unknown PLATFORM ${platform}`);
  }
}

const logDir = resolve(dirname(fileURLToPath(import.meta.url)), '../../../build/e2e-logs', platform);
let launches = 0;

/** Starts the app (or opens the web app) with dev options such as `--auto <server> <user> <password>`.
 * The Apple apps' log goes to build/e2e-logs/<platform>/<spec>.<n>.log; Android's is logcat. */
export async function launch(...args) {
  const native = platform !== 'web';
  let log = null;
  if (isAndroid) adb('logcat', '-c');
  else if (native) {
    log = join(logDir, `${basename(process.argv[1] ?? 'spec', '.test.mjs')}.${++launches}.log`);
    mkdirSync(logDir, { recursive: true });
    rmSync(log, { force: true });
    args = [...args, '--log-file', log];
  }
  const driver = await remote({
    logLevel: 'error',
    // The first session on a machine waits for the simulator and for WebDriverAgent to be built.
    connectionRetryTimeout: 600_000,
    ...(native ? { hostname: '127.0.0.1', port: Number(process.env.APPIUM_PORT ?? 4723) } : {}),
    capabilities: capabilities(args),
  });
  if (!native) {
    await driver.url(process.env.WEB_URL);
    if (args.join(' ').includes('--no-welcome')) {
      await driver.execute(() => localStorage.setItem('eulaAcceptedVersion', '1000000'));
      await driver.refresh();
    }
  }
  return new App(driver, log);
}

/** The selector of the buttons whose label contains `text`. */
function containing(text) {
  if (isAndroid) return `//*[contains(@content-desc, "${text}") or contains(@text, "${text}")]`;
  return `-ios predicate string:type == "XCUIElementTypeButton" AND label CONTAINS "${text}"`;
}

/** The selector of the buttons that read `label`: on Android a Flutter button's content
 * description, which may go on with its hint on a new line. */
function buttons(label) {
  if (isAndroid) return `//*[@content-desc="${label}" or @text="${label}" or starts-with(@content-desc, "${label}\n") or starts-with(@content-desc, "${label}, ")]`;
  return `-ios predicate string:type == "XCUIElementTypeButton" AND label == "${label}"`;
}

/** Android: whether `el` is on screen and clear of the header and the tab bar, where a tap
 * would land on them instead. */
async function clear(driver, el) {
  if (!(await el.isDisplayed().catch(() => false))) return false;
  const { height } = await driver.getWindowSize();
  const at = await el.getLocation().catch(() => null);
  const size = await el.getSize().catch(() => null);
  if (!at || !size) return false;
  const middle = at.y + size.height / 2;
  return middle > height * 0.12 && middle < height * 0.85;
}

/** Waits for `el` to stop moving: a Flutter list coasts on after a scroll gesture ends. */
async function settled(el) {
  let last = '';
  for (let i = 0; i < 20; i++) {
    const now = JSON.stringify(await el.getLocation().catch(() => null));
    if (now === last) return;
    last = now;
    await new Promise((r) => setTimeout(r, 150));
  }
}

/** Presses once and waits for the screen to show it took; a tap the app ignores is a failure. */
async function pressAndWait(driver, what, press, took) {
  await press();
  await driver.waitUntil(async () => took().catch(() => false), { timeout: 5000, interval: 250, timeoutMsg: `the tap on ${what} did not take` });
}

export class App {
  constructor(driver, log) {
    this.driver = driver;
    this.log = log;
    this.seen = findingsIn('');
  }

  /** The main-thread stalls and slow core calls the app logged since the last call (lib/stalls.mjs). */
  newFindings() {
    if (platform === 'web') return this.seen;
    const all = isAndroid ? findingsIn(adb('logcat', '-d', '-s', 'flutter')) : findingsInFile(this.log);
    const fresh = since(all, this.seen);
    this.seen = all;
    return fresh;
  }

  el(id) {
    if (isAndroid) return this.driver.$(`//*[@resource-id="${id}" or @content-desc="${id}"]`);
    return this.driver.$(platform === 'web' ? `[data-testid="${id}"]` : `~${id}`);
  }

  /** Whether `id` is on screen, waiting up to `timeout` for it. */
  async hasId(id, timeout = 0) {
    return this.el(id).waitForDisplayed({ timeout: Math.max(timeout, 1) }).then(() => true, () => false);
  }

  async shown(id, timeout = 30000) {
    const el = this.el(id);
    await el.waitForDisplayed({ timeout, timeoutMsg: `${id} did not show` });
    return el;
  }

  async gone(id, timeout = 30000) {
    await this.el(id).waitForDisplayed({ timeout, reverse: true, timeoutMsg: `${id} did not go away` });
  }

  /** Taps an element, scrolling to it first when it is below the fold. */
  async tap(id) {
    if (isAndroid) await this.scrollToId(id);
    await this.el(id).waitForExist({ timeout: 30000, timeoutMsg: `${id} is not on screen` });
    const el = await this.el(id);
    if (!isAndroid && !(await el.isDisplayed())) {
      if (isPhone) await this.driver.execute('mobile: scrollToElement', { elementId: el.elementId });
      else await el.scrollIntoView();
    }
    await (await this.shown(id)).click();
  }

  /** Android: Flutter leaves rows well below the fold out of the tree, so scrolls down until
   * the element is shown, once the screen has settled. */
  async scrollToId(id) {
    await this.driver.$('//*[@resource-id or @content-desc]').waitForExist({ timeout: 30000 }).catch(() => {});
    const { width, height } = await this.driver.getWindowSize();
    for (let i = 0; i < 8; i++) {
      const found = await this.driver.$$(`//*[@resource-id="${id}" or @content-desc="${id}"]`);
      if (found.length && (await clear(this.driver, found[0]))) return settled(found[0]);
      const more = await this.driver.execute('mobile: scrollGesture', { left: width * 0.1, top: height * 0.25, width: width * 0.8, height: height * 0.5, direction: 'down', percent: 0.8 });
      if (!more) return;
    }
  }

  async type(id, text) {
    const el = await this.shown(id);
    if (isAndroid) {
      // A Flutter field takes text through its EditText node, which the id's node may wrap.
      const field = (await el.getAttribute('class')) === 'android.widget.EditText' ? el : await el.$('.//android.widget.EditText');
      await field.click();
      await field.clearValue();
      await field.setValue(text);
      return;
    }
    await el.clearValue();
    await el.setValue(text);
  }

  /** Types a new password the way a person does on the phone: iOS covers the keyboard with "Use
   * Strong Password?" after the first key of a new account's password, so it is closed and the
   * field typed again until the field holds every character. */
  async typeNewPassword(id, text) {
    if (isAndroid) return this.type(id, text);
    for (let attempt = 0; attempt < 3; attempt++) {
      await this.type(id, text);
      const close = this.driver.$('~xmark');
      if (isPhone && (await close.isExisting())) {
        await close.click();
        continue;
      }
      if ((await this.el(id).getAttribute('value'))?.length === text.length) return;
    }
    throw new Error(`${id} did not take the password`);
  }

  /** What `id` reads: on Android a Flutter text's words are its content description. */
  /** The name of the `index`th photo tile once the names stop changing (the core names each
   * original by its id once per session). */
  async settledName(index) {
    let seen = '';
    let steady = 0;
    let names = [];
    await this.until('photo names settle', async () => {
      const now = (names = await this.tiles()).join('|');
      steady = now === seen && names.length > index ? steady + 1 : 0;
      seen = now;
      return steady >= 3;
    }, 60000);
    return names[index];
  }

  /** Presses the button whose label contains `text` (a row that reads its title and then
   * its details). */
  async pressContaining(text, timeout = 30000) {
    let found = [];
    await this.driver.waitUntil(async () => (found = await this.driver.$$(containing(text))).length > 0, { timeout, timeoutMsg: `no button with "${text}"` });
    await found[found.length - 1].click();
  }

  async hasContaining(text) { return (await this.driver.$$(containing(text))).length > 0; }

  /** Selects the photo tile `name` with a long press, as on the phone. */
  async select(name) {
    const tile = await this.scrollToButton(name);
    if (isAndroid) return this.driver.execute('mobile: longClickGesture', { elementId: tile.elementId, duration: 800 });
    await this.driver.execute('mobile: touchAndHold', { elementId: tile.elementId, duration: 0.8 });
  }

  /** The recovery phrase the dialog shows (`recovery.words`), its words in order. Each word is
   * its own text beside its number. */
  async recoveryWords() {
    const box = await this.shown('recovery.words');
    const words = (labels) => labels.flatMap((l) => (l ?? '').split(/[\s,]+/)).filter((w) => /^[a-z]+$/.test(w));
    if (isAndroid) {
      const own = words([await box.getAttribute('content-desc'), await box.getAttribute('text')]);
      if (own.length >= 24) return own;
      const inner = [];
      for (const el of await box.$$('.//*')) inner.push((await el.getAttribute('content-desc')) || (await el.getAttribute('text')));
      return words(inner);
    }
    const labels = [];
    for (const el of await box.$$('-ios predicate string:type == "XCUIElementTypeStaticText"')) labels.push(await el.getAttribute('label'));
    return labels.filter((l) => /^[a-z]+$/.test(l));
  }

  /** Searches the library for `text`: iOS's search in the navigation bar, a search field
   * elsewhere (`search.field`). */
  async search(text) {
    if (platform !== 'ios') {
      if (!(await this.hasId('search.field'))) await this.headerAction('Search');
      return this.type('search.field', text);
    }
    const field = () => this.driver.$('-ios class chain:**/XCUIElementTypeSearchField');
    if (!(await field().isExisting())) await this.press('Search');
    await field().waitForDisplayed({ timeout: 30000 });
    await field().setValue(text);
  }

  /** Signs out from Settings, confirming that this device's data goes. */
  async signOut() {
    await this.open('settings');
    await this.tap('settings.signOut');
    if (platform === 'web') return;
    const label = 'Delete and sign out';
    await this.press((await this.hasButton(label, 5000)) ? label : 'Sign out and lose changes');
  }

  /** Presses the header action `label`: in the bar, or in its ⋯ menu when the bar has no room. */
  async headerAction(label) {
    if (!(await this.hasButton(label, 3000))) await this.headerMenu();
    await this.press(label);
  }

  /** Every element with the id `id` on screen (cards, tiles and rows repeat theirs). */
  async all(id) {
    if (isAndroid) return this.driver.$$(`//*[@resource-id="${id}" or @content-desc="${id}"]`);
    return this.driver.$$(platform === 'web' ? `[data-testid="${id}"]` : `~${id}`);
  }

  /** Taps the first element with the id `id`, once there is one. */
  async tapFirst(id, timeout = 30000) {
    let found = [];
    await this.driver.waitUntil(async () => (found = await this.all(id)).length > 0, { timeout, timeoutMsg: `${id} is not on screen` });
    await found[0].click();
  }

  async text(id) {
    const el = await this.shown(id);
    const text = await el.getText();
    return text || !isAndroid ? text : el.getAttribute('content-desc');
  }

  /** The button that reads `label` (its accessibility label, which VoiceOver says), the topmost
   * when several do (a dialog's over the screen's). Icon buttons are named after their symbol, so
   * the label is what finds them. */
  async button(label, timeout = 30000) {
    const find = async () => (await this.driver.$$(buttons(label))).filter(Boolean);
    let found = [];
    await this.driver.waitUntil(async () => (found = await find()).length > 0, { timeout, timeoutMsg: `no "${label}" button` });
    return found[found.length - 1];
  }

  async press(label, timeout) { await (await this.button(label, timeout)).click(); }

  /** Answers a confirmation dialog with its `label` button: the one in the row with Cancel, since
   * the screen behind can have buttons that read the same. */
  async confirm(label) {
    const cancel = await this.button('Cancel');
    const row = await cancel.getLocation('y');
    for (const candidate of await this.driver.$$(buttons(label))) {
      if (Math.abs((await candidate.getLocation('y')) - row) < 8) return candidate.click();
    }
    throw new Error(`no "${label}" beside Cancel`);
  }

  async hasButton(label, timeout = 0) {
    if (!timeout) return (await this.driver.$$(buttons(label))).length > 0;
    return this.driver.waitUntil(async () => (await this.driver.$$(buttons(label))).length > 0, { timeout }).then(() => true, () => false);
  }

  /** Flips the switch `id`. iOS: taps its right end, where the switch itself is. */
  async toggle(id) {
    if (platform !== 'ios') return this.tap(id);
    const el = await this.iosSwitch(id);
    const at = await el.getElementRect(el.elementId);
    await this.driver.execute('mobile: tap', { x: at.x + at.width - 16, y: at.y + at.height / 2 });
  }

  /** iOS: a SwiftUI toggle reports its id twice (the row and the switch); the switch is last. */
  async iosSwitch(id) {
    let found = [];
    await this.driver.waitUntil(async () => (found = await this.driver.$$(`~${id}`)).length > 0, { timeout: 30000, timeoutMsg: `${id} is not on screen` });
    return found[found.length - 1];
  }

  /** Whether the switch `id` is on. */
  async isOn(id) {
    if (platform === 'ios') return (await (await this.iosSwitch(id)).getAttribute('value')) === '1';
    const el = this.el(id);
    return (await el.getAttribute('checked')) === 'true' || (await el.$$('.//*[@checked="true"]')).length > 0;
  }

  /** Answers the system's question about Photos access. Android: nothing to answer, the UI tests
   * grant the app's permissions at install. */
  async allowPhotosAccess() {
    if (platform !== 'ios') return;
    await this.until('iOS asks for access to Photos', async () => (await this.alertButtons()).includes('Allow Full Access'));
    await this.driver.execute('mobile: alert', { action: 'accept', buttonLabel: 'Allow Full Access' });
  }

  /** Answers the system's own confirmation before photos are deleted from the device's library
   * (iOS: Delete, into Recently Deleted; Android: Allow, into the gallery's trash). */
  async allowDeviceDelete() {
    if (platform === 'ios') {
      await this.until('iOS asks to delete from Photos', async () => (await this.alertButtons()).includes('Delete'));
      return this.driver.execute('mobile: alert', { action: 'accept', buttonLabel: 'Delete' });
    }
    const allow = this.driver.$('//android.widget.Button[@text="Allow" or @text="ALLOW"]');
    await allow.waitForDisplayed({ timeout: 30000, timeoutMsg: "Android didn't ask to move the photos to its trash" });
    await allow.click();
  }

  async alertButtons() {
    return this.driver.execute('mobile: alert', { action: 'getButtons' }).catch(() => []);
  }

  /** Flings the screen's content once, as a quick swipe: `up` moves towards the end. */
  async fling(direction) {
    if (!isAndroid) return this.driver.execute('mobile: swipe', { direction, velocity: 2500 });
    const { width, height } = await this.driver.getWindowSize();
    await this.driver.execute('mobile: flingGesture', { left: width * 0.1, top: height * 0.25, width: width * 0.8, height: height * 0.5, direction: direction === 'up' ? 'down' : 'up', speed: 7500 });
  }

  /** Sends the app to the background and brings it back, as a person switching away would. */
  async background(seconds = 2) {
    await this.driver.execute('mobile: backgroundApp', { seconds });
  }

  /** The photo tiles on screen, by file name, top to bottom. */
  async tiles() {
    const source = await this.driver.getPageSource();
    if (isAndroid) return [...source.matchAll(/content-desc="([^"&]+\.jpe?g)[^"]*"[^>]*displayed="true"/g)].map((m) => m[1]);
    return [...source.matchAll(/<XCUIElementTypeButton [^>]*label="([^"]+\.jpe?g)"[^>]*visible="true"/g)].map((m) => m[1]);
  }

  async openPhoto(name) {
    await (await this.scrollToButton(name)).click();
    await this.button('More actions');
  }

  /** Scrolls until the button `label` is on screen. */
  async scrollToButton(label) {
    if (isAndroid) return this.androidScrollUntil(buttons(label), label);
    return this.scrollTo(`type == "XCUIElementTypeButton" AND label == "${label}"`);
  }

  /** Scrolls until the text `label` is on screen. */
  async scrollToText(label) {
    if (isAndroid) return this.androidScrollUntil(buttons(label), label);
    return this.scrollTo(`type == "XCUIElementTypeStaticText" AND label == "${label}"`);
  }

  /** Android: scrolls towards the end, then back towards the start, until `selector` is shown. */
  async androidScrollUntil(selector, what, swipes = 20) {
    const { width, height } = await this.driver.getWindowSize();
    const shown = async () => {
      for (const el of await this.driver.$$(selector)) if (await clear(this.driver, el)) return el;
      return null;
    };
    for (const direction of ['down', 'up']) {
      for (let i = 0; i < swipes; i++) {
        const el = await shown();
        if (el) {
          await settled(el);
          return el;
        }
        const more = await this.driver.execute('mobile: scrollGesture', { left: width * 0.1, top: height * 0.2, width: width * 0.8, height: height * 0.6, direction, percent: 0.7 });
        if (!more) break;
      }
    }
    const el = await shown();
    if (!el) throw new Error(`${what} is not on screen`);
    await settled(el);
    return el;
  }

  /** History's version rows, newest first. */
  async versionRows() {
    if (isAndroid) return this.driver.$$('//*[@resource-id="history.version" or @resource-id="history.current"]');
    return this.driver.$$('-ios predicate string:type == "XCUIElementTypeButton" AND label MATCHES "^[0-9]+:[0-9]+( (AM|PM))?( · Current version)?$"');
  }

  async isCurrentVersion(row) {
    if (isAndroid) return (await row.getAttribute('resource-id')) === 'history.current';
    return (await row.getAttribute('label')).endsWith('Current version');
  }

  /** Taps Restore beside `name` in a version's files. */
  async restoreInVersion(name) {
    if (isAndroid) return this.tap(`history.restore.${name}`);
    await this.scrollToText(name);
    await this.driver.$(`//XCUIElementTypeStaticText[@label="${name}"]/following-sibling::XCUIElementTypeButton[@label="Restore"][1]`).click();
  }

  /** The ⋯ menu of the screen's header (not the More tab). */
  async headerMenu() {
    if (!isAndroid) return this.driver.$('-ios class chain:**/XCUIElementTypeNavigationBar/**/XCUIElementTypeButton[`label == "More"`]').click();
    let top = null;
    for (const el of await this.driver.$$(buttons('More'))) {
      const y = await el.getLocation('y');
      if (!top || y < top.y) top = { el, y };
    }
    if (!top) throw new Error('no header menu');
    await top.el.click();
  }

  /** Types into the text field of the dialog on screen. */
  async typeInDialog(text) {
    if (!isAndroid) return this.driver.$('-ios predicate string:type == "XCUIElementTypeTextField"').setValue(text);
    const field = () => this.driver.$('//android.widget.EditText');
    await field().waitForDisplayed({ timeout: 30000 });
    await field().click();
    // Focusing a Flutter field replaces its node.
    await this.until('the field takes the text', async () => {
      await field().setValue(text);
      return (await field().getText()) === text;
    });
  }

  /** "3 items": the count under the album `album`'s name. */
  async albumCount(album) {
    if (!isAndroid) return this.driver.$(`//XCUIElementTypeStaticText[@label="${album}"]/following-sibling::XCUIElementTypeStaticText[1]`).getAttribute('label');
    const label = await this.driver.$(`//*[starts-with(@content-desc, "${album}
")]`).getAttribute('content-desc');
    return label.split('\n')[1];
  }

  /** Scrolls until an element matching the iOS predicate `predicate` is on screen: towards the end
   * first, then back towards the start. */
  async scrollTo(predicate, swipes = 20) {
    const el = this.driver.$(`-ios predicate string:${predicate}`);
    for (const direction of ['up', 'down']) {
      for (let i = 0; i < swipes && !(await el.isDisplayed().catch(() => false)); i++) await this.driver.execute('mobile: swipe', { direction });
    }
    if (!(await el.isDisplayed().catch(() => false))) throw new Error(`nothing matches ${predicate}`);
    return el;
  }

  /** Waits for `check` to hold, for the screens that update after a sync. */
  async until(what, check, timeout = 30000) {
    await this.driver.waitUntil(async () => check().catch(() => false), { timeout, interval: 500, timeoutMsg: `never: ${what}` });
  }

  /** Opens one of the app's screens (`nav.<screen>`): the sidebar on a wide window, More on the phone
   * (back to its top first, when an earlier step left a screen open in it). */
  async open(screen) {
    if (isPhone) {
      await this.tab('More');
      await this.toTop();
    }
    if (platform !== 'mac') return this.tap(`nav.${screen}`);
    const row = () => this.driver.$(`//XCUIElementTypeOutlineRow[.//*[@identifier="nav.${screen}"]]`);
    await pressAndWait(this.driver, `the ${screen} sidebar row`, () => this.driver.$$(`~nav.${screen}`)[0].click(), async () => (await row().getAttribute('selected')) === 'true');
  }

  /** Goes back until the current tab shows its first screen. */
  async toTop() {
    for (let i = 0; i < 6; i++) {
      const back = await this.driver.$$(isAndroid ? buttons('Back') : '~BackButton');
      if (!back.length) return;
      await back[0].click().catch(() => {});
    }
  }

  /** Opens a library section listed under More on the phone (Favorites, Trips, Duplicates). */
  async section(label) {
    await this.tab('More');
    await this.toTop();
    await this.press(label);
  }

  /** Whether some text on screen reads `label`. */
  async hasText(label) {
    const selector = isAndroid
      ? `//*[@content-desc="${label}" or @text="${label}"]`
      : `-ios predicate string:type == "XCUIElementTypeStaticText" AND label == "${label}"`;
    return (await this.driver.$$(selector)).length > 0;
  }

  /** Taps the text `label`, for tiles that are not buttons (albums). */
  async tapText(label) {
    if (isAndroid) return (await this.androidScrollUntil(buttons(label), label)).click();
    const el = this.driver.$(`-ios predicate string:type == "XCUIElementTypeStaticText" AND label == "${label}"`);
    await el.waitForExist({ timeout: 30000, timeoutMsg: `no "${label}" on screen` });
    await el.click();
  }

  /** Selects a phone tab. */
  async tab(label) {
    if (isAndroid) {
      // The viewer covers the tab bar: close it first, then wait for the bar.
      // Material's navigation bar reads each tab as "<label>\nTab n of m".
      const tab = () => this.driver.$(`(//*[@content-desc="${label}" or starts-with(@content-desc, "${label}\nTab ")])[last()]`);
      await this.until(`the ${label} tab is reachable`, async () => {
        if ((await this.driver.$$(buttons('More actions'))).length) {
          for (const back of await this.driver.$$(buttons('Back'))) {
            if (await back.isDisplayed().catch(() => false)) {
              await back.click().catch(() => {});
              break;
            }
          }
          return false;
        }
        return tab().isExisting();
      });
      await pressAndWait(this.driver, `the ${label} tab`, () => tab().click(), async () => (await this.driver.$$(`//*[(@content-desc="${label}" or starts-with(@content-desc, "${label}\nTab ")) and @selected="true"]`)).length > 0);
      return;
    }
    const find = () => this.driver.$(`-ios class chain:**/XCUIElementTypeTabBar/**/XCUIElementTypeButton[\`label == "${label}"\`]`);
    await pressAndWait(this.driver, `the ${label} tab`, () => find().click(), async () => (await find().getAttribute('value')) === '1');
  }

  /** What a person would read on screen: the visible buttons and text, for a failed step's message. */
  async onScreen() {
    const source = await this.driver.getPageSource();
    const seen = new Set();
    if (isAndroid) {
      for (const [, attrs] of source.matchAll(/<[\w.]+ ([^>]*displayed="true"[^>]*)>/g)) {
        const label = /content-desc="([^"]+)"/.exec(attrs)?.[1] ?? /text="([^"]+)"/.exec(attrs)?.[1];
        const id = /resource-id="([^"]+)"/.exec(attrs)?.[1];
        if (label || id) seen.add([id, label?.replace(/&#10;/g, ' / ')].filter(Boolean).join(':'));
      }
      return [...seen].join(' | ');
    }
    for (const [, type, attrs] of source.matchAll(/<XCUIElementType(Button|StaticText|TextField|SecureTextField|Switch|Cell)([^>]*)>/g)) {
      const label = /label="([^"]*)"/.exec(attrs)?.[1];
      if (label && / visible="true"/.test(attrs)) seen.add(`${type}:${label}`);
    }
    return [...seen].join(' | ');
  }

  async quit() { await this.driver.deleteSession(); }
}

/** `test`, adding what was on screen to a failed step's error, and failing a step during which the
 * app's main thread was blocked for STALL_LIMIT_MS or a core call on it took FFI_LIMIT_MS or more. */
export function steps(app) {
  return (name, fn) => test(name, async () => {
    try {
      await fn();
    } catch (error) {
      if (platform !== 'web') error.message += `\nOn screen: ${await app.onScreen().catch(() => '?')}`;
      const found = app.newFindings();
      if (any(found)) error.message += `\n${describe(found)}`;
      throw error;
    }
    const error = findingsError(app.newFindings(), 'during this step');
    if (error) throw new Error(`${error}; log: ${app.log ?? 'logcat'}`);
  });
}
