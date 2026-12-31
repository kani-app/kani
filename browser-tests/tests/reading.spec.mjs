import { expect, test } from '../fixtures.mjs';

const shownPage = (page) => page.locator('#reader-pages img').first();

const inView = (page, index) => page.locator(`#reader-pages :is([data-index="${index}"], img[src*="/page/${index}?"])`).first().evaluate((el) => {
  const box = el.getBoundingClientRect();
  return box.top < innerHeight / 2 && box.bottom > 0;
});
const saved = (kani, chapter) => kani.admin.call('GET', `/chapter/${chapter}/pages`).then((r) => r.last_page_read);
const read = (kani, id) => kani.admin.call('GET', `/manga/${id}/chapters`)
  .then((r) => r.chapters.filter((c) => c.is_read).map((c) => Number(c.id)));
const useMode = (page, mode) => page.addInitScript((m) => localStorage.setItem('kani_reader_mode', m), mode);

for (const mode of ['scroll', 'webtoon', 'paged', 'continuous-paged']) {
  test(`${mode} mode opens at the page reached, and keeps it`, async ({ page, kani }) => {
    const { id, chapters } = await kani.series();
    await kani.download(chapters[0]);
    await kani.admin.call('PUT', `/chapter/${chapters[0]}/progress`, { page: 2 });
    await useMode(page, mode);

    await page.goto(`/manga/${id}`);
    await expect(page.getByRole('option').filter({ hasText: 'Page 3 of 5' })).toHaveCount(1);
    await page.getByRole('button', { name: /^Continue Ch\. \d+$/ }).click();
    await expect(page).toHaveURL(new RegExp(`/reader/${chapters[0]}$`));
    await expect.poll(() => inView(page, 2)).toBe(true);
    await page.waitForTimeout(2500);
    expect(await inView(page, 2)).toBe(true);
    await page.goBack();
    await expect(page.getByRole('option').filter({ hasText: 'Page 3 of 5' })).toBeVisible();
    expect(await saved(kani, chapters[0])).toBe(2);
  });
}

test('reaching the end of a chapter by scrolling marks it as read', async ({ page, kani }) => {
  const { id, chapters } = await kani.series();
  await kani.download(chapters[0]);
  await page.goto(`/reader/${chapters[0]}`);
  await expect(shownPage(page)).toBeVisible();
  await page.locator('#reader-pages').evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await page.waitForTimeout(300);
  await page.goBack();
  await page.goto(`/manga/${id}`);
  await expect.poll(() => read(kani, id)).toEqual([chapters[0]]);
});

test('Mark as unread from here keeps the chapters before it read', async ({ page, kani }) => {
  const { id, chapters } = await kani.series();
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: chapters, is_read: true });
  await page.goto(`/manga/${id}`);
  const rows = page.getByRole('listbox', { name: 'Chapters' }).getByRole('option');
  await rows.first().getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Mark as unread from here' }).click();
  await expect.poll(() => read(kani, id)).toEqual(chapters.slice(0, -1).reverse());
  await expect(page.getByRole('button', { name: new RegExp(`^Continue Ch\\. ${chapters.length}$`) })).toBeVisible();
});

for (const bg of ['black', 'white', 'sepia']) {
  test(`the reader's own text can be read on a ${bg} background, whatever the theme`, async ({ page, kani }) => {
    const { chapters } = await kani.series();
    await kani.download(chapters[0]);
    for (const theme of ['light', 'dark']) {
      await page.addInitScript(([t, b]) => {
        localStorage.setItem('kani-theme', t);
        localStorage.setItem('kani_reader_prefs_global', JSON.stringify({ bg: b }));
      }, [theme, bg]);
      await page.goto(`/reader/${chapters[0]}`);
      await expect(page.getByText('End of chapter')).toBeAttached();
      const contrast = await page.locator('#reader-pages p').evaluateAll((lines) => {
        const light = (colour) => {
          const ctx = new OffscreenCanvas(1, 1).getContext('2d');
          ctx.fillStyle = colour;
          ctx.fillRect(0, 0, 1, 1);
          const [r, g, b] = [...ctx.getImageData(0, 0, 1, 1).data].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const back = light(getComputedStyle(document.getElementById('reader-canvas')).backgroundColor);
        return Math.min(...lines.map((p) => {
          const text = light(getComputedStyle(p).color);
          return (Math.max(text, back) + 0.05) / (Math.min(text, back) + 0.05);
        }));
      });
      expect(contrast, `${theme} theme`).toBeGreaterThanOrEqual(4.5);
    }
  });
}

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

test('a series opens at the chapter being read, with the newer ones one step away', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  const total = kani.site.release(title.id, 55);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  await expect.poll(async () => (await kani.admin.chapters(id)).length).toBe(total);
  const { chapters } = await kani.admin.call('GET', `/manga/${id}/chapters?page=1&page_size=100&sort_order=chapter_asc`);
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: chapters.slice(0, 20).map((c) => Number(c.id)), is_read: true });

  await page.goto(`/manga/${id}`);
  await expect(page.getByText(`20 of ${total} read`)).toBeVisible();
  const list = page.getByRole('listbox', { name: 'Chapters' });
  const row = list.getByRole('option').filter({ hasText: /^Ch\. 21(?!\d)/ });
  await expect(row).toHaveCount(1);
  const above = page.getByRole('button', { name: /^Show \d+ newer$/ });
  if (page.viewportSize().width < 1024) {
    await expect(list.getByRole('option').nth(1)).toContainText('Ch. 21');
    const hidden = Number((await above.textContent()).match(/\d+/)[0]);
    await above.click();
    await expect(list.getByRole('option').nth(hidden + 1)).toContainText('Ch. 21');
    await expect(above).toHaveCount(0);
  } else {
    await expect(row).toBeInViewport();
    await expect(above).toHaveCount(0);
  }

  await page.goto(`/manga/${id}?page=1`);
  await expect(list.getByRole('option').first()).toContainText(`Ch. ${total}`);

  const go = await page.getByRole('button', { name: 'Continue Ch. 21' }).boundingBox();
  expect(go.height).toBeGreaterThan(30);
  const sort = page.getByRole('button', { name: 'Sort order' });
  await expect(sort).toBeVisible();
  await page.getByRole('tab', { name: 'Manage' }).click();
  await expect(sort).toBeHidden();
  await page.getByRole('tab', { name: /^Chapters/ }).click();
  await expect(sort).toBeVisible();
});
