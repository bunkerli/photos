// Run with: PHOTOS=90 tests/ui/run.sh ios showcase/photos.test.mjs (.github/workflows/docs-pictures.yml)
import { after } from 'node:test';
import { account, launch } from '../lib/driver.mjs';
import { capture, pinDisplay, scene, unpinDisplay } from './capture.mjs';

pinDisplay();
const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(async () => { await app.quit(); unpinDisplay(); });
const step = scene(app);
let photos = [];

/** The seed draws the same scenes in the same order, so a place in the timeline names a picture. */
const albums = { 'By the sea': [2, 8, 9, 12], Mountains: [0, 3, 13], 'Out camping': [4, 5, 10, 11] };

step('timeline', async () => {
  await app.settledName(13);
  photos = await app.tiles();
  await capture('photos-timeline', 6000);
});

step('viewer', async () => {
  await app.openPhoto(photos[0]);
  await capture('photos-viewer');
  await app.press('Back');
});

step('albums', async () => {
  for (const name of Object.keys(albums)) {
    await app.tab('Albums');
    await app.headerMenu();
    await app.press('New album');
    await app.typeInDialog(name);
    await app.confirm('Create');
    await app.until(`${name} is made`, () => app.hasText(name));
  }
  for (const [name, places] of Object.entries(albums)) {
    for (const i of places) {
      await app.tab('Library');
      await app.openPhoto(photos[i]);
      await app.press('Add to album');
      await app.press(name);
      await app.press('Back');
    }
  }
  await app.tab('Albums');
  await app.until('the albums are filled', async () => (await app.albumCount('Out camping')) === '4 items');
  await capture('photos-albums');
  await app.tapText('By the sea');
  await capture('photos-album');
});

step('archive', async () => {
  for (const i of [6, 7]) {
    await app.tab('Library');
    await app.openPhoto(photos[i]);
    await app.press('Move');
    await app.press('Move to Archive');
    if (await app.hasButton('More actions', 3000)) await app.press('Back');
  }
});

step('deleted', async () => {
  for (const i of [5, 1, 4]) {
    await app.tab('Library');
    await app.openPhoto(photos[i]);
    await app.press('More actions');
    await app.press('Delete');
    await app.confirm('Delete');
    if (await app.hasButton('More actions', 3000)) await app.press('Back');
  }
  await app.section('Deleted');
  await app.until('Deleted lists them', async () => (await app.tiles()).length >= 3, 60000);
  await capture('photos-deleted');
});

step('trips', async () => {
  await app.section('Trips');
  await app.until('a trip is shown', async () => (await app.all('trips.trip')).length > 0, 120000);
  await capture('photos-trips', 5000);
  await app.tapFirst('trips.trip');
  await app.until("the trip's photos show", async () => (await app.tiles()).length > 0, 60000);
  await capture('photos-trip', 5000);
});

step('map', async () => {
  await app.tab('Map');
  if (await app.hasButton('Show the map', 5000)) await app.press('Show the map');
  await app.until('photo clusters show', async () => (await app.all('map.cluster')).length > 0, 120000);
  await capture('photos-map', 10000);
});

step('duplicates', async () => {
  await app.section('Duplicates');
  await app.until('duplicate groups are found', () => app.hasId('duplicates.primary'), 120000);
  await capture('photos-duplicates', 8000);
});

step('history', async () => {
  await app.open('history');
  await app.until('History lists the changes', async () => (await app.versionRows()).length > 2, 60000);
  await capture('photos-history', 5000);
});

step('more', async () => {
  await app.tab('More');
  await app.toTop();
  await capture('photos-more');
});
