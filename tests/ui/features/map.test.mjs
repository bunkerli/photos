// features.md "Map": the seeded account's located photos show on the map as clusters, and
// tapping into them (each tap zooms in) ends on a photo.
import { after } from 'node:test';
import { account, isPhone, launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);

step('the map shows the located photos', async () => {
  if (isPhone) await app.tab('Map');
  else await app.section('Map');
  // The first visit asks before the map service is used.
  if (await app.hasButton('Show the map', 5000)) await app.press('Show the map');
  await app.until('photo clusters show', async () => (await app.all('map.cluster')).length > 0, 120000);
});

step('tapping into a cluster opens a photo', async () => {
  await app.until('a photo opens', async () => {
    if (await app.hasButton('More actions', 3000)) return true;
    const clusters = await app.all('map.cluster');
    if (clusters.length) await clusters[0].click().catch(() => {});
    return false;
  }, 120000);
});
