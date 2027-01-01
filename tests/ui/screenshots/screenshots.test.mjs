// The screenshot (golden) tests on one platform (`SNAPSHOT_PLATFORM`: ios or macos; a Windows or
// web platform is one more module in platforms/), run by tests/ui/snapshots.sh against
// scripts/snapshot_fixture.py's seeded server. One test per app's screens, one for the Photos
// cold start; each fails when any of its goldens did, after capturing all of them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Goldens, Fixture, apps, runScreens, runColdStart, screens, stages, wanted } from './harness.mjs';

const platform = await import(`./platforms/${process.env.SNAPSHOT_PLATFORM}.mjs`);
const goldens = new Goldens(platform.environment, platform.name);
const fixture = new Fixture();
const specs = JSON.parse(process.env.SNAPSHOT_APP_SPECS ?? '{}');

for (const app of apps(platform.name).filter((a) => screens(a, platform.name).length)) {
  test(`${app} screens on ${platform.environment}`, async () => {
    const device = await platform.open(specs[app]);
    const before = goldens.failed.length;
    try {
      await runScreens(goldens, fixture, app, device);
    } finally {
      await device.close();
    }
    assert.deepEqual(goldens.failed.slice(before), []);
  });
}

if (apps(platform.name).includes('photos') && stages('photos', platform.name).some((s) => wanted(s.name))) {
  test(`photos cold start on ${platform.environment}`, async () => {
    const device = await platform.open(specs.photos);
    const before = goldens.failed.length;
    try {
      await runColdStart(goldens, fixture, device);
    } finally {
      await device.close();
    }
    assert.deepEqual(goldens.failed.slice(before), []);
  });
}
