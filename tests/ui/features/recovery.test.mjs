// features.md "Recovery phrase": a new account makes its recovery phrase when it is offered,
// forgets its password, gets back in with the phrase and a new password, and signs in with the
// new password afterwards.
import { after } from 'node:test';
import { launch, steps } from '../lib/driver.mjs';

const user = `recover-${Date.now().toString(36)}`;
const app = await launch('--no-welcome', '--register', '--auto', process.env.API_URL, user, 'a long enough password');
after(() => app.quit());
const step = steps(app);
const newPassword = 'another long password';
let words = '';

step('the recovery phrase is made when a new account offers it', async () => {
  await app.press('Make one', 60000);
  const shown = await app.recoveryWords();
  if (shown.length !== 12) throw new Error(`expected 12 words, got "${shown.join(' ')}"`);
  words = shown.join(' ');
  await app.press("I've saved it");
});

step('signing out returns to sign-in', async () => {
  await app.signOut();
  await app.shown('signin.username');
});

step('the recovery phrase gets back in with a new password', async () => {
  await app.tap('signin.recover');
  await app.type('signin.username', user);
  await app.type('signin.phrase', words);
  await app.typeNewPassword('signin.password', newPassword);
  await app.typeNewPassword('signin.confirm', newPassword);
  await app.tap('signin.submit');
  await app.gone('signin.username', 60000);
});

step('the new password signs in', async () => {
  await app.signOut();
  await app.type('signin.username', user);
  await app.type('signin.password', newPassword);
  await app.tap('signin.submit');
  await app.gone('signin.username', 60000);
});
