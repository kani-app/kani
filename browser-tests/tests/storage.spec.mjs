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
