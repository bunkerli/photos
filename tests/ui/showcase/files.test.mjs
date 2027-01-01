// Run with: APP_DIR=apps/apple/Keep tests/ui/run.sh ios showcase/files.test.mjs (.github/workflows/docs-pictures.yml)
import { after } from 'node:test';
import { account, launch } from '../lib/driver.mjs';
import { folder, itinerary, showcaseFiles } from './files.mjs';
import { capture, pinDisplay, scene, unpinDisplay } from './capture.mjs';

const first = folder(showcaseFiles);

const args = ['--no-welcome', '--auto', process.env.API_URL, account.user, account.password];
pinDisplay();
let app = await launch(...args, '--upload', first);
after(async () => { await app.quit(); unpinDisplay(); });
const step = scene({ onScreen: () => app.onScreen() });

async function onRow(name, label) {
  await app.select(name);
  await app.headerAction(label);
}

step('files', async () => {
  for (const name of ['Documents', 'Recipes', 'Travel', 'Garden plan.md', 'Itinerary.md']) await app.button(name, 60000);
  await capture('files-list', 5000);
  await (await app.scrollToButton('Documents')).click();
  await app.button('Lease.txt');
  await capture('files-folder');
  await app.toTop();
});

step('offline', async () => {
  for (const name of ['Itinerary.md', 'Garden plan.md']) {
    await onRow(name, 'Make available offline');
    if (await app.hasButton('Cancel', 1500)) await app.press('Cancel');
  }
  await app.tab('Offline');
  await app.until('Offline lists the files', () => app.hasContaining('Garden plan.md'), 60000);
  await capture('files-offline', 4000);
});

step('notes', async () => {
  const notes = ['Gift ideas\nA good umbrella\nThe blue teapot', 'Paint colours\nHallway: warm white\nKitchen: sage', 'Weekend\nCycle to the lake\nBring the small tent'];
  for (const text of notes) {
    await app.tab('Notes');
    await app.toTop();
    await app.press('New note');
    const field = app.driver.$('-ios predicate string:type == "XCUIElementTypeTextView"');
    await field.waitForDisplayed({ timeout: 30000 });
    await field.setValue(text);
    await app.press('Back').catch(() => app.toTop());
    await app.toTop();
  }
  await capture('files-notes', 4000);
});

step('lost and found', async () => {
  await app.tab('Files');
  await app.toTop();
  await onRow('Reading list.txt', 'Delete');
  await app.confirm('Delete');
  await app.until('the file leaves Files', async () => !(await app.hasButton('Reading list.txt')));
  await (await app.scrollToButton('Recipes')).click();
  await onRow('Lemon cake.md', 'Delete');
  await app.confirm('Delete');
  await app.until('the file leaves the folder', async () => !(await app.hasButton('Lemon cake.md')));
  await app.toTop();
  await app.tab('More');
  await app.toTop();
  await app.press('Lost & found');
  await app.until('Lost & found lists the files', async () => (await app.hasText('Reading list.txt')) && (await app.hasText('Lemon cake.md')), 60000);
  await capture('files-lost-and-found');
});

step('version history', async () => {
  for (const n of [2, 3]) {
    const changed = folder({ 'Itinerary.md': itinerary.slice(0, n).join('') });
    await app.quit();
    app = await launch(...args, '--overwrite', '--upload', changed);
    await app.button('Itinerary.md', 60000);
    await new Promise((r) => setTimeout(r, 15000));
  }
  await onRow('Itinerary.md', 'Version history');
  await app.until('the versions show', () => app.hasText('Current version'), 60000);
  await capture('files-versions', 5000);
  await app.toTop();
});

step('history', async () => {
  await app.open('history').catch(async () => { await app.tab('More'); await app.toTop(); await app.press('History'); });
  await capture('files-history', 5000);
});
