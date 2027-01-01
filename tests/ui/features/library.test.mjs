// features.md "Photo viewer", "Albums" and "History": what a person does with a library, against
// the local server's seeded account. The steps share one session and run in order.
import { after } from 'node:test';
import { launch, account, isPhone, steps } from '../lib/driver.mjs';
import { findingsError, scrollStallLimitMs } from '../lib/stalls.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);
let photos = [];

async function versionCount() {
  await app.open('history');
  return (await app.versionRows()).length;
}

/** Deletes `name` from the library and returns once History lists the deletion as a new version,
 * on the History screen. */
async function deleteAndWait(name) {
  const versions = await versionCount();
  await app.tab('Library');
  await app.openPhoto(name);
  await app.press('More actions');
  await app.press('Delete');
  await app.confirm('Delete');
  await app.until('the photo leaves the library', async () => !(await app.tiles()).includes(name));
  await app.until('History lists the deletion', async () => (await versionCount()) > versions, 60000);
}

/** The newest version before the current one. */
async function openPreviousVersion() {
  for (const row of await app.versionRows()) {
    if (!(await app.isCurrentVersion(row))) return row.click();
  }
  throw new Error('History has no earlier version');
}

step('the library shows the account\'s photos', async () => {
  await app.until('photos are shown', async () => (photos = await app.tiles()).length >= 6, 60000);
  // The core names each original by its id once per session; wait for the names to settle.
  let seen = '';
  let steady = 0;
  await app.until('photo names settle', async () => {
    const now = (photos = await app.tiles()).join('|');
    steady = now === seen ? steady + 1 : 0;
    seen = now;
    return steady >= 3;
  }, 60000);
});

// features.md "Main-thread stall check": flinging the timeline down and back never blocks the main
// thread for SCROLL_STALL_LIMIT_MS or more, while tiles load as they come into view.
step('the timeline scrolls without stalling', async () => {
  if (!isPhone) return;
  app.newFindings();
  for (const direction of ['up', 'up', 'up', 'up', 'down', 'down', 'down', 'down']) await app.fling(direction);
  await app.until('the scroll settles', async () => (await app.tiles()).length >= 6);
  const error = findingsError(app.newFindings(), 'while scrolling', { stallMs: scrollStallLimitMs });
  if (error) throw new Error(error);
});

step('a favourite shows in Favorites', async () => {
  const name = photos[2];
  await app.openPhoto(name);
  if (await app.hasButton('Unfavorite')) {
    await app.press('Unfavorite');
    await app.button('Favorite');
  }
  await app.press('Favorite');
  await app.button('Unfavorite');
  await app.press('Back');
  await app.section('Favorites');
  await app.button(name);
});

step('a deleted photo is restored from an earlier version in History', async () => {
  const name = photos[3];
  await deleteAndWait(name);
  await openPreviousVersion();
  await app.press('Browse files');
  await app.restoreInVersion(name);
  await app.confirm('Restore');
  await app.until('History lists the restore', async () => {
    await app.open('history');
    return app.hasButton('Added a photo');
  }, 60000);
  await app.tab('Library');
  await app.scrollToButton(name);
});

step('an album gets a photo and loses it again', async () => {
  const album = `Trip ${Date.now() % 100000}`;
  const name = photos[4];
  await app.tab('Albums');
  await app.headerMenu();
  await app.press('New album');
  await app.typeInDialog(album);
  await app.confirm('Create');
  await app.tab('Library');
  await app.openPhoto(name);
  await app.press('Add to album');
  await app.press(album);
  await app.press('Back');
  await app.tab('Albums');
  await app.tapText(album);
  await app.until('the photo is in the album', async () => (await app.tiles()).includes(name));
  await app.openPhoto(name);
  await app.press('More actions');
  await app.press('Remove from album');
  await app.confirm('Remove');
  if (await app.hasButton('More actions')) await app.press('Back');
  await app.tab('Albums');
  await app.toTop();
  await app.until('the album is empty', async () => (await app.albumCount(album)) === '0 items');
});

step('restoring an earlier version brings back what was deleted since', async () => {
  const name = photos[5];
  await deleteAndWait(name);
  await openPreviousVersion();
  await app.press('Restore this version');
  await app.confirm('Restore');
  await app.tab('Library');
  await app.until('the photo is back in the library', async () => (await app.tiles()).includes(name), 60000);
});
