// features.md "Login presentation": creating an account with an invite code, signing out, and
// signing back in to the new account, against the local server.
import { after } from 'node:test';
import { launch, steps } from '../lib/driver.mjs';

const app = await launch('--no-welcome');
after(() => app.quit());
const step = steps(app);
const user = `e2e-${Date.now().toString(36)}`;
const password = 'a long enough password';

step('a new account is created with an invite code', async () => {
  await app.tap('Create account');
  await app.type('signin.username', user);
  await app.typeNewPassword('signin.password', password);
  await app.typeNewPassword('signin.confirm', password);
  await app.type('signin.invite', 'e2e-invite');
  await app.tap('signin.submit');
  await app.gone('signin.username', 60000);
  await app.press('Not now', 60000);
});

step('signing out returns to sign-in', async () => {
  await app.signOut();
  await app.shown('signin.username');
});

step('the new account signs back in', async () => {
  await app.type('signin.username', user);
  await app.type('signin.password', password);
  await app.tap('signin.submit');
  await app.gone('signin.username', 60000);
});
