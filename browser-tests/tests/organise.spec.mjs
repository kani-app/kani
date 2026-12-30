import { expect, test } from '../fixtures.mjs';

const openEditor = async (page) => {
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByRole('button', { name: 'Edit metadata' }).click();
  return page.getByRole('dialog', { name: 'Edit metadata' });
};

const setCategories = async (page, id) => {
  await page.locator(`[data-manga-id="${id}"]`).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Set Categories' }).click();
  return page.getByRole('dialog', { name: 'Shared categories' });
};

test('edits to a series stay when another field is edited, and show without a reload', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await page.goto(`/manga/${id}`);
  const heading = page.getByRole('heading', { level: 1 });

  let editor = await openEditor(page);
  await expect(editor.getByLabel('Title')).toHaveValue(title.title);
  await editor.getByLabel('Title').fill('A better title');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(heading).toHaveText('A better title');

  await page.getByRole('button', { name: 'Edit metadata' }).click();
  editor = page.getByRole('dialog', { name: 'Edit metadata' });
  await editor.getByLabel('Description').fill('My own words.');
  await editor.getByLabel('Publication status').selectOption({ label: 'Hiatus' });
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editor).toHaveCount(0);
  await expect(heading).toHaveText('A better title');
  await expect(page.getByText('My own words.').first()).toBeAttached();
  await expect(page.getByRole('link', { name: 'Hiatus' }).first()).toBeAttached();

  await page.getByRole('button', { name: 'Edit metadata' }).click();
  await editor.locator('label[for="meta-title"] + button').click();
  await expect(editor.getByLabel('Title')).toHaveValue(title.title);
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(heading).toHaveText(title.title);
  await expect(page.getByText('My own words.').first()).toBeAttached();
});

test('the editor asks before it drops a change, and keeps it when saving fails', async ({ page, kani }) => {
  const { id } = await kani.series();
  await page.goto(`/manga/${id}`);
  const editor = await openEditor(page);
  await editor.getByLabel('Description').fill('Not saved yet.');
  await page.keyboard.press('Escape');
  await page.getByRole('dialog', { name: 'Unsaved changes' }).getByRole('button', { name: 'Cancel' }).click();
  await expect(editor.getByLabel('Description')).toHaveValue('Not saved yet.');

  await page.route('**/local_metadata', (route) => route.fulfill({ status: 500, json: { error: 'No space left' } }));
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editor.getByRole('alert')).toBeVisible();
  await expect(editor.getByLabel('Description')).toHaveValue('Not saved yet.');
  await page.unroute('**/local_metadata');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Not saved yet.').first()).toBeAttached();
});

test('setting categories shows the current ones and leaves the others alone', async ({ page, kani }) => {
  const one = await kani.series();
  const two = await kani.series();
  const make = async (name) => (await kani.admin.call('POST', '/categories', { name, sort_order: 5 })).id;
  const [slow, late] = [await make('Slow burn'), await make('Late night')];
  await kani.admin.call('PUT', `/manga/${one.id}/categories`, { category_ids: [slow] });
  const names = async (id) => (await kani.admin.call('GET', `/manga/${id}/categories`)).map((c) => c.name).sort();

  await page.goto('/');
  const dialog = await setCategories(page, one.id);
  await expect(dialog.getByLabel('Slow burn')).toBeChecked();
  await expect(dialog.getByLabel('Late night')).not.toBeChecked();
  await dialog.getByText('Late night').click();
  await dialog.getByRole('button', { name: 'Apply' }).click();
  await expect(dialog).toHaveCount(0);
  expect(await names(one.id)).toEqual(['Late night', 'Slow burn']);

  await page.locator(`[data-manga-id="${one.id}"]`).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Select', exact: true }).click();
  await page.waitForTimeout(1000);
  await page.locator(`[data-manga-id="${two.id}"]`).click();
  await page.getByRole('button', { name: /^More \(/ }).click();
  await page.getByRole('menuitem', { name: 'Categories', exact: true }).click();
  await expect.poll(() => dialog.getByLabel('Slow burn').evaluate((box) => box.indeterminate)).toBe(true);
  await dialog.getByText('Late night').click();
  await dialog.getByRole('button', { name: 'Apply' }).click();
  await expect(dialog).toHaveCount(0);
  expect(await names(one.id)).toEqual(['Late night', 'Slow burn']);
  expect(await names(two.id)).toEqual(['Late night']);
  expect(late).toBeGreaterThan(slow);
});

test('categories that could not be loaded cannot be changed by mistake', async ({ page, kani }) => {
  const { id } = await kani.series();
  await kani.admin.call('POST', '/categories', { name: 'Fragile', sort_order: 9 });
  await page.route(`**/rest/manga/${id}/categories`, (route) => route.fulfill({ status: 500, json: { error: 'no' } }));
  await page.goto(`/manga/${id}`);
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByRole('tab', { name: 'Library' }).click();
  await expect(page.getByRole('button', { name: 'Retry' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Fragile' })).toHaveCount(0);
  await page.unroute(`**/rest/manga/${id}/categories`);
  await page.getByRole('button', { name: 'Retry' }).click();
  await page.getByRole('tab', { name: 'Library' }).click();
  await expect(page.getByRole('button', { name: 'Fragile' })).toBeVisible();
});
