// features.md "Photo search": with search on (`--photo-search`), the library is indexed and a
// search shows matching photos. Builds without photo search (GitHub's Apple builds) skip it.
import { after } from 'node:test';
import { account, built, launch, steps } from '../lib/driver.mjs';

const on = built('semanticSearch');
const app = on ? await launch('--no-welcome', '--photo-search', '--auto', process.env.API_URL, account.user, account.password) : null;
after(() => app?.quit());
const step = on ? steps(app) : () => {};

step('searching the library shows matching photos', async () => {
  await app.until('photos are shown', async () => (await app.tiles()).length > 0, 60000);
  await app.search('photo');
  // The index is built in the background; matches show as it fills.
  await app.until('matches show', async () => (await app.tiles()).length > 0 && !(await app.hasText('No results')), 240000);
});
