// The made-up files the showcase uploads to Files.
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

export const itinerary = ['# Lisbon in May\n\n- Fly out on the 14th\n', '- Two nights in Sintra\n', '- Dinner in Alfama on the last evening\n'];

export const showcaseFiles = {
  'Documents/Insurance 2026.txt': 'Home insurance\n'.repeat(900),
  'Documents/Lease.txt': 'Lease agreement\n'.repeat(4000),
  'Documents/Budget.csv': 'Month,Rent,Food\n'.repeat(200),
  'Recipes/Sourdough.md': '# Sourdough\n'.repeat(60),
  'Recipes/Lemon cake.md': '# Lemon cake\n'.repeat(40),
  'Travel/Packing list.txt': 'Sunscreen\n'.repeat(30),
  'Garden plan.md': '# Garden\n'.repeat(120),
  'Itinerary.md': itinerary[0],
  'Reading list.txt': 'Books\n'.repeat(90),
};

export function folder(files) {
  const root = mkdtempSync(join(tmpdir(), 'bunkerli-showcase-'));
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, name)), { recursive: true });
    writeFileSync(join(root, name), text);
  }
  return root;
}
