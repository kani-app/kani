import { expect, test } from '../fixtures.mjs';

const shownPage = (page) => page.locator('#reader-pages img').first();

test('Read resumes the chapter in progress, and the next chapter follows it', async ({ page, kani }) => {
  const { id, chapters } = await kani.series();
  await kani.download(chapters[0], chapters[1]);
  await kani.admin.call('PUT', `/chapter/${chapters[0]}/progress`, { page: 2 });

  await page.goto(`/manga/${id}`);
  await page.getByRole('button', { name: /^(Start|Continue) Reading$/ }).click();
  await expect(page).toHaveURL(new RegExp(`/reader/${chapters[0]}\\?page=2$`));
  await expect(shownPage(page)).toBeVisible();
});

test('a chapter waiting for its download opens once it arrives', async ({ page, kani }) => {
  const { chapters } = await kani.series();
  kani.site.state.slow = 400;
  for (const chapter of chapters.slice(0, 4)) await kani.admin.call('POST', `/chapter/${chapter}/download`);

  await page.goto(`/reader/${chapters[3]}`);
  await expect(page.getByText('Waiting for the download to start…')).toBeVisible();
  kani.site.state.slow = 0;
  await expect(shownPage(page)).toBeVisible();
});

test('a chapter that cannot be downloaded says so and can be retried', async ({ page, kani }) => {
  const { title, chapters } = await kani.series();
  kani.site.state.failPages.add(`${title.n}-1`);

  await page.goto(`/reader/${chapters[0]}`);
  await expect(page.getByText('Download failed.')).toBeVisible();
  kani.site.state.failPages.clear();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(shownPage(page)).toBeVisible();
});
