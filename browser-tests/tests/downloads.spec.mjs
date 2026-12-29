import { expect, test } from '../fixtures.mjs';

const rows = (page, name) => page.getByRole('listbox', { name: 'Chapters' }).getByRole('option', { name });

test('Download All fetches every chapter, and the list shows it without a reload', async ({ page, kani }) => {
  const { id, chapters } = await kani.series();
  await page.goto(`/manga/${id}`);
  await expect(rows(page, /^Not downloaded/)).toHaveCount(chapters.length);
  await page.getByRole('button', { name: 'Download All' }).click();
  await expect(rows(page, /^Not downloaded/)).toHaveCount(0);
  await expect(rows(page)).toHaveCount(chapters.length);
});

test('a failed download is listed with its reason and can be retried', async ({ page, kani }) => {
  const { title, chapters } = await kani.series();
  kani.site.state.failPages.add(`${title.n}-2`);
  await kani.admin.call('POST', `/chapter/${chapters[1]}/download`);

  await page.goto('/downloads');
  await page.getByRole('tab', { name: 'History' }).click();
  await expect(page.getByRole('main').getByText(title.title).first()).toBeVisible();
  await expect(page.getByRole('main').getByText('The source could not be reached.')).toBeVisible();
  kani.site.state.failPages.clear();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect.poll(() => kani.admin.call('GET', `/chapter/${chapters[1]}/pages`).then((r) => r.pages.length, () => 0)).toBe(5);
});
