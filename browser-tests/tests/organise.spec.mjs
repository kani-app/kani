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
  await editor.getByLabel('Description').evaluate(async (box) => {
    box.value = 'Not saved yet.';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    for (let turn = 0; turn < 5; turn++) await Promise.resolve();
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  });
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

test('notes are saved on the way out and stay with the person who wrote them', async ({ page, kani, context }) => {
  const { id } = await kani.series();
  await page.goto(`/manga/${id}`);
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByLabel('My notes').fill('Lend to Sam');
  await page.getByRole('tab', { name: 'Chapters' }).click();
  await page.getByRole('tab', { name: 'Manage' }).click();
  await expect(page.getByLabel('My notes')).toHaveValue('Lend to Sam');
  await expect.poll(async () => (await kani.admin.call('GET', `/manga/${id}/details`)).notes).toBe('Lend to Sam');

  const reader = await kani.person(`notes-${test.info().project.name}`);
  await context.addCookies(reader.cookies());
  await page.reload();
  await page.getByRole('tab', { name: 'Manage' }).click();
  await expect(page.getByLabel('My notes')).toHaveValue('');
});

test('a series has no reading status until one is chosen, and it can be taken away again', async ({ page, kani }) => {
  const { id } = await kani.series();
  await page.goto(`/manga/${id}`);
  const tracking = () => kani.admin.call('GET', `/manga/${id}/tracking`);
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByRole('tab', { name: 'Tracking' }).click();
  await page.getByRole('spinbutton', { name: 'Score' }).fill('8');
  await page.getByRole('spinbutton', { name: 'Score' }).blur();
  await expect.poll(async () => (await tracking()).score).toBe(8);
  expect((await tracking()).status).toBe(null);

  await page.getByRole('button', { name: 'Clear score' }).click();
  await expect.poll(async () => (await tracking()).score).toBe(null);
  await expect(page.getByRole('button', { name: 'Clear score' })).toHaveCount(0);
});

test('status, score and categories are set at the top of a series', async ({ page, kani }) => {
  const { id } = await kani.series();
  const { id: shelf } = await kani.admin.call('POST', '/categories', { name: `Cosy ${id}`, sort_order: 7 });
  const tracking = () => kani.admin.call('GET', `/manga/${id}/tracking`);
  await page.goto(`/manga/${id}`);

  await page.getByRole('button', { name: 'Reading status' }).click();
  await page.getByRole('option', { name: 'Plan to Read' }).click();
  await expect.poll(async () => (await tracking()).status).toBe('plan_to_read');
  await page.getByRole('button', { name: 'Score' }).click();
  await page.getByRole('option', { name: '★ 8' }).click();
  await expect.poll(async () => (await tracking()).score).toBe(8);

  const categories = page.getByRole('button', { name: 'Shared categories' });
  await categories.click();
  await page.getByRole('dialog').getByRole('checkbox', { name: `Cosy ${id}` }).check({ force: true });
  await page.getByRole('dialog').getByRole('button', { name: 'Apply' }).click();
  await expect(categories).toHaveText(`Cosy ${id}`);
  expect((await kani.admin.call('GET', `/manga/${id}/categories`)).map((c) => c.id)).toEqual([shelf]);

  await page.reload();
  await expect(page.getByRole('button', { name: 'Reading status' })).toHaveText('Plan to Read');
  await expect(page.getByRole('button', { name: 'Score' })).toHaveText('★ 8');
  await page.getByRole('button', { name: 'Score' }).click();
  await page.getByRole('option', { name: 'No score' }).click();
  await expect.poll(async () => (await tracking()).score).toBe(null);
  expect((await tracking()).status).toBe('plan_to_read');
});

test('a selection always matches the cards that look selected', async ({ page, kani }) => {
  const [one, two] = [await kani.series(), await kani.series()];
  const card = (series) => page.locator(`.manga-grid [data-manga-id="${series.id}"]`);
  const mark = (series) => card(series).locator('.js-select-overlay');
  await page.goto('/');
  const box = await card(one).boundingBox();
  await page.mouse.move(box.x + 30, box.y + 60);
  await page.mouse.down();
  await expect(mark(one)).toBeVisible();
  await page.waitForTimeout(500);
  await page.mouse.up();
  await expect(page.getByText('1 selected')).toBeVisible();
  await card(two).click({ position: { x: 30, y: 60 } });
  await expect(page.getByText('2 selected')).toBeVisible();

  const { title } = await kani.series();
  await expect(page.getByRole('link', { name: title.title }).first()).toBeAttached();
  await expect(page.getByText('2 selected')).toBeVisible();
  await expect(mark(one)).toBeVisible();
  await expect(mark(two)).toBeVisible();

  await card(two).click({ position: { x: 30, y: 60 } });
  await expect(mark(two)).toHaveCount(0);
  await expect(page.getByText('1 selected')).toBeVisible();

  await page.getByLabel('Search library').filter({ visible: true }).fill(two.title.title);
  await expect(card(one)).toHaveCount(0);
  await expect(page.getByText('0 selected')).toBeVisible();
});

test('every way of removing a series moves it to the trash and can be undone', async ({ page, kani }) => {
  const one = await kani.series();
  const two = await kani.series();
  const card = (series) => page.locator(`[data-manga-id="${series.id}"]`);
  const trashed = async () => (await kani.admin.call('GET', '/trash')).map((m) => m.id);
  const confirm = async (text) => {
    const dialog = page.getByRole('dialog', { name: 'Move to trash' });
    await expect(dialog).toContainText(text);
    await dialog.getByRole('button', { name: 'Move to trash' }).click();
  };
  const undo = async () => {
    await page.getByRole('button', { name: 'Undo' }).click();
    await expect(page.getByText(/^Restored/)).toBeVisible();
    await expect.poll(trashed).not.toContain(one.id);
  };

  await page.goto('/');
  await card(one).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Move to trash' }).click();
  await confirm(`Move "${one.title.title}" to the trash? It leaves the library for everyone.`);
  await expect(card(one)).toHaveCount(0);
  expect(await trashed()).toContain(one.id);
  await undo();
  await expect(card(one)).toBeVisible();

  await page.reload();
  for (const series of [one, two]) {
    if (series === one) {
      await card(series).click({ button: 'right' });
      await page.getByRole('menuitem', { name: 'Select' }).click();
    } else await card(series).click({ position: { x: 30, y: 60 } });
  }
  await page.route(`**/rest/manga/${two.id}`, (route) => route.request().method() === 'DELETE'
    ? route.fulfill({ status: 500, contentType: 'application/json', body: '{"error":"disk is full"}' })
    : route.continue());
  const more = page.getByRole('button', { name: /^More \(/ });
  if (await more.isVisible()) await more.click();
  await page.getByRole('button', { name: 'Move to trash' }).or(page.getByRole('menuitem', { name: 'Move to trash' })).first().click();
  await confirm('Move 2 series to the trash? They leave the library for everyone.');
  await expect(page.getByText('disk is full')).toBeVisible();
  await expect(page.getByText(`Moved "${one.title.title}" to the trash.`)).toBeVisible();
  await expect(card(one)).toHaveCount(0);
  await expect(card(two)).toBeVisible();
  await undo();

  await page.goto(`/manga/${one.id}`);
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByRole('tab', { name: 'Danger' }).click();
  await page.getByRole('button', { name: 'Move to trash' }).click();
  await confirm('It leaves the library for everyone.');
  await expect.poll(trashed).toContain(one.id);
  await undo();
  await expect(page).toHaveURL(new RegExp(`/manga/${one.id}$`));
});

test('a series in the trash says so and can be brought back from its page or its source', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  const trash = () => kani.admin.call('DELETE', `/manga/${id}`);
  await trash();

  await page.goto(`/manga/${id}`);
  await expect(page.getByText('This series is in the trash.')).toBeVisible();
  await page.getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByText(`Restored "${title.title}".`)).toBeVisible();
  await expect(page.getByText('This series is in the trash.')).toHaveCount(0);

  await trash();
  await page.goto(`/source/${kani.sources.one}/manga/${title.id}`);
  await page.getByRole('button', { name: 'Add to Library' }).click();
  await page.getByRole('dialog', { name: 'Restore' }).getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByRole('link', { name: 'Go to Library Entry' })).toHaveAttribute('href', `/manga/${id}`);
  expect((await kani.admin.call('GET', '/trash')).map((m) => m.id)).not.toContain(id);
});
