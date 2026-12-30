import { expect, test } from '../fixtures.mjs';

test('cancelling a folder move changes nothing, and only a deliberate choice does', async ({ page, kani }) => {
  const setting = () => kani.admin.call('GET', '/settings').then((s) => s.wasm_storage_path);
  const before = await setting();
  const dialog = page.getByRole('dialog');
  const crumbs = dialog.getByRole('navigation', { name: 'Folder path' }).getByRole('button');
  const save = page.getByRole('button', { name: 'Save', exact: true });
  const choose = async (name) => {
    await page.getByRole('button', { name: 'Browse' }).click();
    await expect(crumbs.last()).toHaveAttribute('aria-current', 'location');
    const depth = await crumbs.count();
    await crumbs.nth(-2).click();
    await expect(crumbs).toHaveCount(depth - 1);
    await dialog.getByPlaceholder('New folder name').fill(name);
    await dialog.getByRole('button', { name: '+ New folder' }).click();
    await expect(dialog.getByPlaceholder('New folder name')).toHaveValue('');
    await dialog.getByRole('button', { name: 'Select' }).click();
    await save.click();
    await expect(dialog.getByRole('button', { name: 'Move files' })).toBeEnabled();
  };

  await page.goto('/settings?section=advanced');
  await expect(page.getByText(/^Set by KANI_LIBRARY_DIR/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Browse' })).toHaveCount(1);

  await choose('cancelled');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByText(before, { exact: true })).toBeVisible();
  await expect(save).toBeHidden();
  expect(await setting()).toBe(before);

  await choose('moved');
  await dialog.getByRole('button', { name: 'Move files' }).click();
  await expect.poll(setting).toMatch(/moved$/);
  await expect(save).toBeHidden();
});

test('an import ends with what happened to every series', async ({ page, kani }) => {
  await kani.series();
  await page.goto('/settings?section=library');
  const backup = await page.evaluate(async () => {
    const res = await fetch('/rest/library/backup');
    return { status: res.status, bytes: Array.from(new Uint8Array(await res.arrayBuffer())) };
  });
  expect(backup.status).toBe(200);
  await page.route(/\/rest\/library\/restore$/, (route) => route.fulfill({
    json: { imported_manga: 5, existing_manga: 2, trashed_manga: 1, pending_imports_added: 4, possible_duplicates: 0, warnings: [] },
  }));
  await page.locator('input[type=file][accept=".zip"]').setInputFiles({
    name: 'backup.zip', mimeType: 'application/zip', buffer: Buffer.from(backup.bytes),
  });
  const dialog = page.getByRole('dialog', { name: 'Restore Backup' });
  await dialog.getByRole('button', { name: 'Import' }).click();
  await expect(dialog.getByRole('status')).toHaveText(/3 series added.*2 were in your library already.*4 need a match.*1 are in the trash/s);
  await dialog.getByRole('link', { name: 'Match them' }).click();
  await expect(page).toHaveURL(/section=manga-management/);
  await expect(dialog).toHaveCount(0);
});
