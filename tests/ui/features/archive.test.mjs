// features.md "Libraries": a photo moved to Archive leaves the library and is found in Archive,
// and moving it back returns it, against the local server's seeded account.
import { after } from 'node:test';
import { account, launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);
let name = '';

/** Moves the open photo to `library` from the viewer, then closes the viewer. */
async function moveOpenPhoto(library) {
  await app.press('Move');
  await app.press(`Move to ${library}`);
  if (await app.hasButton('More actions', 3000)) await app.press('Back');
}

step('a photo moved to Archive leaves the library', async () => {
  await app.until('photos are shown', async () => (await app.tiles()).length >= 9, 60000);
  name = await app.settledName(8);
  await app.openPhoto(name);
  await moveOpenPhoto('Archive');
  await app.until('the photo leaves the library', async () => !(await app.tiles()).includes(name), 60000);
});

step('Archive shows it', async () => {
  await app.section('Archive');
  await app.until('Archive lists the photo', async () => (await app.tiles()).includes(name), 60000);
});

step('moving it back returns it to the library', async () => {
  await app.openPhoto(name);
  await moveOpenPhoto('Library');
  await app.until('the photo leaves Archive', async () => !(await app.tiles()).includes(name), 60000);
  await app.section('Library');
  await app.until('the library lists the photo', async () => (await app.tiles()).includes(name), 60000);
});
