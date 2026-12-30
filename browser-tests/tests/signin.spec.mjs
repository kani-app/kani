import { createHmac } from 'node:crypto';

import { expect, test } from '../fixtures.mjs';
import { PASSWORD } from '../instance.mjs';

function code(secret) {
  const bits = [...secret].map((c) => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(c).toString(2).padStart(5, '0')).join('');
  const key = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)));
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000)));
  const hash = createHmac('sha1', key).update(counter).digest();
  const at = hash.at(-1) & 0xf;
  return String((hash.readUInt32BE(at) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

test('two-factor asks for a code, takes a backup code, and can be reset by an administrator', async ({ page, browser, kani }) => {
  const name = `careful-${test.info().project.name}`;
  const person = await kani.person(name);
  const { secret } = await person.call('POST', '/auth/totp/setup');
  const { backup_codes: backup } = await person.call('POST', '/auth/totp/verify', { code: code(secret) });

  const signIn = async (...codes) => {
    const context = await browser.newContext({ baseURL: kani.url });
    const visitor = await context.newPage();
    await visitor.goto('/login');
    await visitor.getByLabel('Username').fill(name);
    await visitor.getByLabel('Password').fill(PASSWORD);
    await visitor.getByRole('button', { name: 'Sign in' }).click();
    for (const [i, value] of codes.entries()) {
      if (i > 0) await expect(visitor.getByRole('alert')).toContainText('wrong or has already been used');
      const field = visitor.getByLabel('Code', { exact: true });
      await expect(field).toBeFocused();
      await expect(field).toHaveValue('');
      await field.fill(value);
      await visitor.getByRole('button', { name: 'Sign in' }).click();
    }
    await expect(visitor.getByRole('main').getByText('Library').first()).toBeVisible();
    await expect(visitor).toHaveURL(`${kani.url}/`);
    await context.close();
  };

  await signIn('not-it', code(secret));
  await signIn(backup[0]);

  await page.goto('/accounts');
  await page.getByText(name, { exact: true }).first().click();
  await page.getByRole('button', { name: 'Reset two-factor' }).click();
  await page.getByRole('dialog').getByRole('button').last().click();
  await expect(page.getByText(`Two-factor authentication is off for ${name}.`)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reset two-factor' })).toHaveCount(0);
  await signIn();
});

test('signing out closes the live connection', async ({ browser, kani }) => {
  const person = await kani.person('leaving');
  const context = await browser.newContext({ baseURL: kani.url });
  await context.addCookies(person.cookies());
  await context.addInitScript(() => {
    const live = [];
    window.EventSource = class extends EventSource {
      constructor(...args) {
        super(...args);
        live.push(this);
      }
    };
    window.isLive = () => live.some((source) => source.readyState !== EventSource.CLOSED);
  });
  const page = await context.newPage();
  await page.goto('/settings');
  await expect.poll(() => page.evaluate(() => window.isLive())).toBe(true);
  await page.locator('#nav-logout').evaluate((button) => button.click());
  await expect(page).toHaveURL(/\/login/);
  await expect(page.getByRole('button', { name: /sign in/i }).first()).toBeVisible();
  expect(await page.evaluate(() => window.isLive())).toBe(false);
  await context.close();
});
