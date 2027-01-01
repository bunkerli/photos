// features.md "Trips": the seeded account's located photos make trips, and a trip opens to its
// photos.
import { after } from 'node:test';
import { account, launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome', '--auto', process.env.API_URL, account.user, account.password);
after(() => app.quit());
const step = steps(app);

step('Trips lists trips', async () => {
  await app.section('Trips');
  await app.until('a trip is shown', async () => (await app.all('trips.trip')).length > 0, 120000);
});

step('a trip opens to its photos', async () => {
  await app.tapFirst('trips.trip');
  await app.until("the trip's photos show", async () => (await app.tiles()).length > 0, 60000);
});
