// features.md "Duplicates and Compare": the seeded account's duplicates are found and grouped,
// and merging a group leaves one group fewer.
import { after } from 'node:test';
import { account, launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);
let groups = 0;

/** The number of groups the summary line gives ("3 groups · 1.2 MB to free"). */
async function groupCount() {
  const line = await app.text('duplicates.summary').catch(() => '');
  const found = /^([\d,]+) groups?/.exec(line);
  return found ? Number(found[1].replace(/,/g, '')) : 0;
}

step('Duplicates groups the seeded duplicates', async () => {
  await app.section('Duplicates');
  await app.until('duplicate groups are found', async () => (groups = await groupCount()) > 0, 120000);
});

step('merging a group leaves one group fewer', async () => {
  await app.tapFirst('duplicates.primary');
  if (await app.hasButton('Cancel', 3000)) await app.confirm('Delete');
  await app.until('the group is gone', async () => (await groupCount()) === groups - 1, 60000);
});
