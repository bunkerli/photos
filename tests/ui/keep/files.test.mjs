// features.md native Keep "Files": what a person does with their files on the phone, against the
// local server's seeded account. tests/ui/fixtures/keep-files is uploaded at launch (`--upload`);
// then a folder is made, a folder opened, a file renamed, kept offline, its history opened,
// deleted and restored from Lost & found, and the new folder deleted. The steps run in order.
import { after } from 'node:test';
import { fileURLToPath } from 'node:url';
import { account, launch, steps } from '../lib/driver.mjs';

const files = fileURLToPath(new URL('../fixtures/keep-files', import.meta.url));
const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password, '--upload', files);
after(() => app.quit());
const step = steps(app);

/** Whether the file row `name` is on screen (rows are buttons named after their item). */
const hasRow = (name) => app.hasButton(name);

/** Runs the header action `label` on the row `name`, selected with a long press. */
async function onRow(name, label) {
  await app.select(name);
  await app.headerAction(label);
}

/** Leaves selection mode when an action kept it. */
async function endSelection() {
  if (await app.hasButton('Cancel', 1000)) await app.press('Cancel');
}

step('the uploaded files show in Files', async () => {
  await app.until('the uploaded files show', async () => {
    for (const name of ['Documents', 'Projects', 'todo.txt', 'trip.md']) if (!(await hasRow(name))) return false;
    return true;
  }, 60000);
});

step('a new folder is made', async () => {
  await app.press('View options and adding');
  await app.press('New folder');
  await app.typeInDialog('Receipts');
  await app.confirm('Create');
  await app.until('the folder shows', () => hasRow('Receipts'));
});

step('a folder opens to its files', async () => {
  await (await app.scrollToButton('Documents')).click();
  await app.until('the folder\'s files show', async () => (await hasRow('notes.txt')) && (await hasRow('budget.csv')));
  await app.toTop();
  await app.until('Files shows again', () => hasRow('trip.md'));
});

step('a file is renamed', async () => {
  await onRow('todo.txt', 'Rename');
  await app.typeInDialog('chores.txt');
  await app.confirm('Rename');
  await app.until('the new name shows', async () => (await hasRow('chores.txt')) && !(await hasRow('todo.txt')));
});

step('a file kept offline is listed under Offline', async () => {
  await onRow('trip.md', 'Make available offline');
  await endSelection();
  await app.tab('Offline');
  await app.until('Offline lists the file', () => app.hasContaining('trip.md'), 60000);
  await app.tab('Files');
});

step('a file\'s version history opens', async () => {
  await onRow('chores.txt', 'Version history');
  await app.until('the current version shows', () => app.hasText('Current version'));
  await app.toTop();
});

step('a deleted file is restored from Lost & found', async () => {
  await onRow('chores.txt', 'Delete');
  await app.confirm('Delete');
  await app.until('the file leaves Files', async () => !(await hasRow('chores.txt')));
  await app.tab('More');
  await app.toTop();
  await app.press('Lost & found');
  await app.until('Lost & found lists the file', () => app.hasText('chores.txt'), 60000);
  await app.press('Restore');
  await app.tab('Files');
  await app.until('the file is back in Files', () => hasRow('chores.txt'), 60000);
});

step('a deleted folder leaves Files', async () => {
  await onRow('Receipts', 'Delete');
  await app.confirm('Delete');
  await app.until('the folder leaves Files', async () => !(await hasRow('Receipts')));
});
