// features.md "Login presentation" and "Sign out deletes the vault's data here": the sign-in screen,
// a refused password, a real sign-in against the local server, and signing out.
import { after } from 'node:test';
import assert from 'node:assert/strict';
import { launch, account, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome');
after(() => app.quit());
const step = steps(app);

step('a fresh install shows the sign-in screen', async () => {
  await app.shown('signin.username');
});

step('the server refuses a wrong password', async () => {
  await app.type('signin.username', account.user);
  await app.type('signin.password', 'not-the-password');
  await app.tap('signin.submit');
  assert.equal(await app.text('signin.error'), 'Wrong username or password.');
});

step('the right password signs in', async () => {
  await app.type('signin.password', account.password);
  await app.tap('signin.submit');
  await app.gone('signin.username', 60000);
});

step('signing out from Settings returns to sign-in', async () => {
  await app.signOut();
  await app.shown('signin.username');
});
