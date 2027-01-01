// features.md "Shared links": a selected photo is shared with a link, Shared links lists the
// link, and stopping it removes it. Builds without share links (GitHub's Apple builds) skip it.
import { after } from 'node:test';
import { account, built, launch, steps } from '../lib/driver.mjs';

const on = built('shareLinks');
const app = on ? await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password) : null;
after(() => app?.quit());
const step = on ? steps(app) : () => {};
let name = '';

step('a selected photo is shared with a link', async () => {
  await app.until('photos are shown', async () => (await app.tiles()).length >= 10, 60000);
  name = await app.settledName(9);
  await app.select(name);
  await app.headerAction('Share link');
  await app.confirm('Create link');
  await app.press('Done', 60000);
});

// A link is named after its photo's original name; the run's server has no other link.
const row = 'Frozen · 1 file';

step('Shared links lists the link', async () => {
  await app.open('sharedLinks');
  await app.pressContaining(row, 60000);
});

step('stopping the link removes it', async () => {
  await app.press('Stop sharing');
  await app.confirm('Stop sharing');
  await app.until('the link is gone', async () => !(await app.hasContaining(row)), 60000);
});
