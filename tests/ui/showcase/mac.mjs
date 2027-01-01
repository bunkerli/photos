// The Mac pictures in docs/features.md, captured in the background (platforms/macos.mjs). Build
// first (apps/apple: build_kit.sh --mac, swift build, make_app.sh debug; the same in Keep), then:
// The display has to be awake, or the pictures are white:
//   PHOTOS=90 SEED_SPACING_HOURS=24 caffeinate -u -d scripts/test-server.sh --run node tests/ui/showcase/mac.mjs [name...]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { open } from '../screenshots/platforms/macos.mjs';
import { manifest } from '../screenshots/harness.mjs';
import { itinerary, showcaseFiles, folder } from './files.mjs';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const out = path.join(root, 'build/showcase');
manifest.windowSize = '1100x690';
const wanted = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(out, { recursive: true });

const signIn = `--ui-test --no-welcome --auto ${process.env.API_URL} ${process.env.WEB_USER} ${process.env.WEB_PASSWORD}`;
const photos = await open({ macApp: path.join(root, 'apps/apple/.build/BunkerliPhotos.app') });
const files = await open({ macApp: path.join(root, 'apps/apple/Keep/.build/BunkerliDrive.app') });

async function shot(app, name, flags, { wait = 20 } = {}) {
  const setup = name.startsWith('setup-');
  if (!setup && wanted.length && !wanted.includes(name)) return;
  await app.launch(`${signIn} ${flags}`);
  await sleep(wait * 1000);
  if (!setup) fs.writeFileSync(path.join(out, `${name}.png`), await app.capture());
  console.log(name);
  await app.quit();
}

await shot(photos, 'setup-albums', '--album By_the_sea:2,8,9,12 --album Mountains:0,3,13 --album Out_camping:4,5,10,11', { wait: 30 });
await shot(photos, 'photos-albums-desktop', '--albums');
await shot(photos, 'photos-timeline-desktop', '');
await shot(photos, 'photos-viewer-desktop', '--view 2');
await shot(photos, 'photos-trips-desktop', '--trips', { wait: 40 });
await shot(photos, 'photos-trip-desktop', '--trips --open-trip 0', { wait: 40 });
await shot(photos, 'photos-map-desktop', '--map --accept-map', { wait: 40 });
await shot(photos, 'photos-history-desktop', '--history');

await shot(files, 'files-list-desktop', `--upload ${folder(showcaseFiles)}`, { wait: 30 });
for (const n of [2, 3]) await shot(files, 'setup-versions', `--overwrite --upload ${folder({ 'Itinerary.md': itinerary.slice(0, n).join('') })}`, { wait: 25 });
await shot(files, 'files-versions-desktop', '--goto versions:Itinerary.md', { wait: 30 });
await shot(files, 'files-folder-desktop', '--goto folder:Documents');
await shot(files, 'files-history-desktop', '--goto place:history');
