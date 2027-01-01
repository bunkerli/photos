// features.md "Deleted": a photo deleted from the library is listed under Deleted and restored
// from there, against the local server's seeded account.
import { after } from 'node:test';
import { account, launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);
let name = '';

step('a deleted photo is listed under Deleted', async () => {
  let photos = [];
  await app.until('photos are shown', async () => (photos = await app.tiles()).length >= 8, 60000);
  name = await app.settledName(7);
  await app.openPhoto(name);
  await app.press('More actions');
  await app.press('Delete');
  await app.confirm('Delete');
  if (await app.hasButton('More actions')) await app.press('Back');
  await app.until('the photo leaves the library', async () => !(await app.tiles()).includes(name));
  await app.section('Deleted');
  await app.until('Deleted lists the photo', async () => (await app.tiles()).includes(name), 60000);
});

step('restoring it from Deleted brings it back to the library', async () => {
  await (await app.scrollToButton(name)).click();
  await app.headerAction('Restore');
  await app.until('the photo leaves Deleted', async () => !(await app.tiles()).includes(name), 60000);
  await app.tab('Library');
  await app.scrollToButton(name);
});
