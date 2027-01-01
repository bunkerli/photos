// The pictures in docs/features.md: a showcase spec fills the app with content, then saves each
// finished screen to build/showcase/<name>.png (the simulator's display, light, 9:41).
import { test } from 'node:test';
import { execFileSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = resolve(dirname(fileURLToPath(import.meta.url)), '../../../build/showcase');
const simctl = (...args) => execFileSync('xcrun', ['simctl', ...args], { stdio: 'ignore' });
const udid = process.env.IOS_UDID;

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function pinDisplay() {
  simctl('ui', udid, 'appearance', 'light');
  simctl('status_bar', udid, 'override', '--time', '9:41', '--dataNetwork', 'wifi', '--wifiMode', 'active', '--wifiBars', '3',
    '--cellularMode', 'active', '--cellularBars', '4', '--batteryState', 'charged', '--batteryLevel', '100');
}

export const unpinDisplay = () => simctl('status_bar', udid, 'clear');

export async function capture(name, settle = 2500) {
  await sleep(settle);
  mkdirSync(out, { recursive: true });
  simctl('io', udid, 'screenshot', '--type=png', join(out, `${name}.png`));
}

export const scene = (app) => (name, fn) => test(name, async () => {
  try {
    await fn();
  } catch (error) {
    error.message += `\nOn screen: ${await app.onScreen().catch(() => '?')}`;
    throw error;
  }
});
