// features.md "People": turning People on finds the faces in the seeded account's photos and
// groups them, and a person opens to their photos. `--fake-faces` stands in for the system's
// face detection (one face per picture, grouped by colour). Builds without face recognition
// (GitHub's Apple builds) skip it.
import { after } from 'node:test';
import { account, built, isPhone, launch, steps } from '../lib/driver.mjs';

const on = built('faceRecognition');
const app = on ? await launch('--no-welcome', '--fake-faces', '--auto', process.env.API_URL, account.user, account.password) : null;
after(() => app?.quit());
const step = on ? steps(app) : () => {};

step('turning People on groups the faces it finds', async () => {
  if (isPhone) await app.tab('People');
  else await app.section('People');
  if (await app.hasButton('Turn on People', 10000)) {
    await app.press('Turn on People');
    await app.confirm('Turn on');
  }
  await app.until('a person is found', () => app.hasContaining('Unnamed'), 240000);
});

step('a person opens to their photos', async () => {
  await app.pressContaining('Unnamed');
  await app.until("the person's photos show", async () => (await app.tiles()).length > 0, 60000);
});
