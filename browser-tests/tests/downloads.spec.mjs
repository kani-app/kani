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

test("a chapter is replaced by a preferred group's version, and the earlier copy can be put back", async ({ page, kani }) => {
  const { id, title, chapters } = await kani.series();
  await kani.download(chapters[0]);
  title.chapters.push({ number: 1, upload: 901, group: 'Better Group', date: new Date().toISOString() });
  await kani.admin.call('POST', `/manga/${id}/scanlator_preferences`, { scanlator: 'Better Group', priority: 10, blocked: false });
  await kani.admin.call('POST', `/manga/${id}/refresh`, { fetch_chapters: true });

  await page.goto(`/manga/${id}`);
  await page.getByRole('button', { name: 'Upgrade', exact: true }).click();
  await expect(page.getByText('From a group you prefer.')).toBeVisible();
  await page.getByRole('button', { name: 'Replace', exact: true }).click();
  await page.getByRole('dialog').filter({ hasText: 'Replace this chapter?' }).getByRole('button', { name: 'Replace', exact: true }).click();
  await expect(page.getByText('The chapter was replaced.')).toBeVisible();
  const downloaded = () => kani.admin.call('GET', `/chapter/${chapters[0]}/pages`).then(() => true, () => false);
  expect(await downloaded()).toBe(false);

  await rows(page).filter({ hasText: 'Better Group' }).getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Put back the earlier copy…' }).click();
  await page.getByRole('button', { name: 'Put it back' }).click();
  await expect(page.getByText('The earlier copy is back.')).toBeVisible();
  expect(await downloaded()).toBe(true);
});
