// features.md "Device backup": a new account turns on "back up this device" from the welcome, the
// phone's photos (fixtures added to the device's own photo library) appear in its library, the
// clean-up offer deletes them from the device, and deleting a backed-up photo also deletes the
// device's copy. Phones only: the Mac app imports files instead.
import { after } from 'node:test';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { addDevicePhotos, devicePhotoCount, isPhone, launch, steps } from '../lib/driver.mjs';

// Photos with different bytes (the same bytes are backed up once), named for this run: six big
// enough together for the clean-up offer (100 MB), and one for after it. The device's library may
// hold others, and the app shows backed-up photos under new names, so the checks count the
// device's library before and after.
const prefix = `backup-${Date.now().toString(36)}-`;
const photo = (name, size = 0) => {
  const bytes = readFileSync(fileURLToPath(new URL('../../../test-assets/kitchen-sink.jpg', import.meta.url)));
  const file = join(mkdtempSync(join(tmpdir(), 'bunkerli-backup-')), `${prefix}${name}.jpg`);
  writeFileSync(file, Buffer.concat([bytes, Buffer.from(`${prefix}${name}`), Buffer.alloc(size)]));
  return file;
};
if (isPhone) addDevicePhotos([0, 1, 2, 3, 4, 5].map((i) => photo(i, 20_000_000)));

const user = prefix.slice(0, -1);
const app = isPhone ? await launch('--register', '--auto', process.env.API_URL, user, 'a long enough password') : null;
after(() => app?.quit());
const step = isPhone ? steps(app) : () => {};

step('backing up this device is turned on from the welcome', async () => {
  await app.press('Not now', 60000);
  await app.button("Let's go", 60000);
  await app.toggle('welcome.backup');
  await app.allowPhotosAccess();
  await app.until('the switch is on', () => app.isOn('welcome.backup'));
  await app.press("Let's go");
  // Builds with face recognition ask about it next.
  if (await app.hasButton('Get started', 5000)) await app.press('Get started');
});

step("the device's photos appear in the library", async () => {
  await app.until('photos from this device show', async () => (await app.tiles()).length > 0, 120000);
});

step('the clean-up offer deletes the backed-up photos from the device', async () => {
  // The offer is worked out when a backup pass ends, which can be before the uploads are; coming
  // back to the app runs a pass, as reopening it would.
  await app.until('the clean-up offer shows', async () => {
    if (await app.hasId('cleanUp.notice')) return true;
    await app.background();
    return app.hasId('cleanUp.notice', 20000);
  }, 240000);
  const before = devicePhotoCount('');
  await app.tap('cleanUp.delete');
  await app.confirm('Delete');
  await app.allowDeviceDelete();
  await app.until('the backed-up photos leave the device', async () => devicePhotoCount('') <= before - 6);
  await app.gone('cleanUp.notice');
});

step('deleting a backed-up photo also deletes it from the device', async () => {
  const shown = new Set(await app.tiles());
  const added = async () => (await app.tiles()).find((name) => !shown.has(name));
  addDevicePhotos([photo('later')]);
  await app.until('the new photo shows', async () => Boolean(await added()), 120000);
  const before = devicePhotoCount('');
  await app.openPhoto(await added());
  await app.until('the new photo is backed up', async () => {
    await app.press('More actions');
    await app.press('Delete');
    await app.button('Cancel');
    if (!(await app.hasContaining('not backed up yet'))) return true;
    await app.press('Cancel');
    return false;
  }, 120000);
  await app.confirm('Delete');
  await app.allowDeviceDelete();
  await app.until("the device's copy is deleted", async () => devicePhotoCount('') === before - 1);
});
