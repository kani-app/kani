import { expect, test } from '../fixtures.mjs';

const shownPage = (page) => page.locator('#reader-pages img').first();

const inView = (page, index) => page.locator(`#reader-pages :is([data-index="${index}"], img[src*="/page/${index}?"])`).first().evaluate((el) => {
  const box = el.getBoundingClientRect();
  return box.top < innerHeight / 2 && box.bottom > 0;
});
const saved = (kani, chapter) => kani.admin.call('GET', `/chapter/${chapter}/pages`).then((r) => r.last_page_read);
const read = async (kani, id) => {
  const found = [];
  for (let page = 1, more = true; more; page += 1) {
    const { chapters } = await kani.admin.call('GET', `/manga/${id}/chapters?page=${page}&page_size=200&sort_order=chapter_asc`);
    found.push(...chapters.filter((c) => c.is_read).map((c) => Number(c.id)));
    more = chapters.length === 200;
  }
  return found;
};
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
  await expect.poll(() => read(kani, id)).toEqual(chapters.slice(0, -1));
  await expect(page.getByRole('button', { name: new RegExp(`^Continue Ch\\. ${chapters.length}$`) })).toBeVisible();
});

const readerText = (page) => page.locator('#reader-top, #reader-canvas').evaluateAll((parts) => {
  const ctx = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  const light = (colour) => {
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = colour;
    ctx.fillRect(0, 0, 1, 1);
    const [r, g, b] = [...ctx.getImageData(0, 0, 1, 1).data].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const backdrop = (el) => {
    const colour = getComputedStyle(el).backgroundColor;
    return /^rgba\(.*, 0\)$|^transparent$/.test(colour) && el.parentElement ? backdrop(el.parentElement) : colour;
  };
  return parts.flatMap((part) => [...part.querySelectorAll('p, h2, button')])
    .filter((el) => el.textContent.trim() && el.checkVisibility())
    .map((el) => {
      const [text, back] = [light(getComputedStyle(el).color), light(backdrop(el))];
      return { text: el.textContent.trim(), contrast: (Math.max(text, back) + 0.05) / (Math.min(text, back) + 0.05) };
    });
});

const allReadable = async (page, wanted) => {
  await expect(page.getByRole('heading', { name: wanted })).toBeVisible();
  const lines = await readerText(page);
  expect(lines.map((line) => line.text)).toContain(wanted);
  expect(lines.filter((line) => line.contrast < 4.5)).toEqual([]);
};

const readerIn = (page, prefs) => page.addInitScript((stored) => {
  for (const [key, value] of Object.entries(stored)) {
    localStorage.setItem(key, typeof value === 'string' ? value : JSON.stringify(value));
  }
}, prefs);

const toTheEnd = async (page, mode) => {
  await expect(shownPage(page)).toBeVisible();
  if (mode === 'scroll' || mode === 'webtoon') {
    await page.locator('#reader-pages').evaluate((el) => el.scrollTo(0, el.scrollHeight));
  } else {
    await page.keyboard.press('ArrowDown');
  }
};

for (const bg of ['black', 'white', 'sepia']) {
  test(`every reader screen can be read on a ${bg} background, whatever the theme`, async ({ page, kani }) => {
    const { chapters } = await kani.series();
    await kani.download(chapters[0], chapters.at(-1));
    for (const theme of ['light', 'dark']) {
      await readerIn(page, { 'kani-theme': theme, kani_reader_mode: 'paged', kani_reader_prefs_global: { bg } });
      await page.goto(`/reader/${chapters[0]}?page=last`);
      await toTheEnd(page, 'paged');
      await allReadable(page, 'Ch. 2');
      await page.goto(`/reader/${chapters.at(-1)}?page=last`);
      await toTheEnd(page, 'paged');
      await allReadable(page, 'You are up to date');
      await page.route('**/rest/chapter/*/page/*', (route) => route.abort());
      await page.goto(`/reader/${chapters[0]}?page=1`);
      await allReadable(page, 'These pages could not be loaded');
      await page.unroute('**/rest/chapter/*/page/*');
      await page.goto('/reader/999999');
      await allReadable(page, 'This chapter no longer exists');
    }
  });
}

for (const mode of ['scroll', 'webtoon', 'paged', 'continuous-paged']) {
  test(`a chapter ends in ${mode} mode with what comes next`, async ({ page, kani }) => {
    const { id, title, chapters } = await kani.series();
    await kani.download(chapters[0], chapters[1], chapters.at(-1));
    await useMode(page, mode);

    await page.goto(`/reader/${chapters[0]}?page=last`);
    await toTheEnd(page, mode);
    await expect(page.getByRole('heading', { name: 'Ch. 2', exact: true })).toBeInViewport();
    await expect(page.getByText('Vol. 1 · 5 pages')).toBeInViewport();
    await expect(page.locator('#reader-top')).toBeInViewport();
    await expect(page.locator('#reader-bottom')).not.toBeInViewport();
    await expect.poll(() => read(kani, id)).toEqual([chapters[0]]);
    await page.getByRole('button', { name: 'Read Ch. 2' }).click();
    await expect(page).toHaveURL(new RegExp(`/reader/${chapters[1]}$`));
    await expect(shownPage(page)).toBeVisible();

    await page.goto(`/reader/${chapters.at(-1)}?page=last`);
    await toTheEnd(page, mode);
    await expect(page.getByRole('heading', { name: 'You are up to date' })).toBeInViewport();
    await expect(page.getByText(`Ch. ${title.chapters.length} is the newest chapter`)).toBeVisible();
    await page.locator('#reader-pages').getByRole('button', { name: 'Chapter list' }).click();
    await expect(page).toHaveURL(new RegExp(`/manga/${id}$`));
  });
}

test('turning a page at the end of a chapter goes on, and back returns to its last page', async ({ page, kani }) => {
  const { chapters } = await kani.series();
  await kani.download(chapters[0], chapters[1]);
  await useMode(page, 'paged');
  await page.goto(`/reader/${chapters[0]}?page=last`);
  await toTheEnd(page, 'paged');
  await expect(page.getByRole('heading', { name: 'Ch. 2', exact: true })).toBeVisible();
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => inView(page, 4)).toBe(true);
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('heading', { name: 'Ch. 2', exact: true })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await expect(page).toHaveURL(new RegExp(`/reader/${chapters[1]}$`));
});

for (const [direction, on, back] of [['rtl', 'Left', 'Right'], ['ltr', 'Right', 'Left']]) {
  test(`reading ${direction}, everything on the ${on.toLowerCase()} leads forward`, async ({ page, kani }) => {
    const { id, chapters } = await kani.series();
    await kani.download(chapters[1]);
    await kani.admin.call('PUT', `/manga/${id}/tracking`, { reading_direction: direction });
    await useMode(page, 'paged');
    await page.goto(`/reader/${chapters[1]}`);
    await expect.poll(() => inView(page, 0)).toBe(true);

    const bar = page.locator('#reader-bottom');
    const step = (name) => bar.getByRole('button', { name }).evaluate((el) => el.getBoundingClientRect().left);
    const [next, previous] = [await step('Next chapter, Ch. 3'), await step('Previous chapter, Ch. 1')];
    expect(next < previous).toBe(on === 'Left');

    await page.keyboard.press(`Arrow${on}`);
    await expect.poll(() => inView(page, 1).catch(() => false)).toBe(true);
    await page.keyboard.press(`Arrow${back}`);
    await expect.poll(() => inView(page, 0).catch(() => false)).toBe(true);
    const { width, height } = page.viewportSize();
    const tap = (side) => page.mouse.click(side === 'Left' ? width / 8 : (width * 7) / 8, height / 2);
    await tap(on);
    await expect.poll(() => inView(page, 1).catch(() => false)).toBe(true);
    await tap(back);
    await expect.poll(() => inView(page, 0).catch(() => false)).toBe(true);
  });
}

test('sides chosen for tapping before stay as they were', async ({ page, kani }) => {
  const { chapters } = await kani.series();
  await kani.download(chapters[0]);
  await readerIn(page, {
    kani_reader_mode: 'paged', kani_reader_direction: 'rtl', kani_reader_prefs_global: { tapLeft: 'none', tapRight: 'next' },
  });
  await page.goto(`/reader/${chapters[0]}`);
  await expect.poll(() => inView(page, 0)).toBe(true);
  const { width, height } = page.viewportSize();
  await page.mouse.click((width * 7) / 8, height / 2);
  await expect.poll(() => inView(page, 1).catch(() => false)).toBe(true);
});

test('the reader shows the series and chapter when it opens, then gets out of the way', async ({ page, kani }) => {
  const { id, title, chapters } = await kani.series();
  await kani.download(chapters[1], chapters[2]);
  await page.goto(`/reader/${chapters[1]}`);
  const [top, bottom] = [page.locator('#reader-top'), page.locator('#reader-bottom')];
  await expect(top.getByText(title.title)).toBeInViewport();
  await expect(top.getByText('Ch. 2', { exact: true })).toBeInViewport();
  await expect(bottom.getByRole('slider', { name: 'Page' })).toHaveAttribute('aria-valuetext', '1 of 5');

  const middle = () => page.mouse.click(page.viewportSize().width / 2, page.viewportSize().height / 2);
  await middle();
  await expect(top).not.toBeInViewport();
  await expect(bottom).not.toBeInViewport();
  await middle();
  await expect(top).toBeInViewport();
  if (test.info().project.name === 'desktop') {
    await expect(top).not.toBeInViewport();
    await page.mouse.move(700, 890);
    await expect(bottom).toBeInViewport();
  }

  await bottom.getByRole('button', { name: 'Jump to page' }).click();
  await bottom.getByRole('spinbutton').fill('4');
  await bottom.getByRole('spinbutton').press('Enter');
  await expect.poll(() => inView(page, 3)).toBe(true);
  await bottom.getByRole('button', { name: 'Next chapter, Ch. 3' }).click();
  await expect(page).toHaveURL(new RegExp(`/reader/${chapters[2]}$`));
  await expect(top.getByText('Ch. 3', { exact: true })).toBeInViewport();
  await top.getByRole('button', { name: 'Reader settings' }).click();
  await expect(page.getByRole('dialog', { name: 'Reader settings' }).getByRole('combobox')).toHaveValue(String(chapters[2]));
  await page.keyboard.press('Escape');
  await top.getByRole('button', { name: 'Chapter list' }).click();
  await expect(page).toHaveURL(new RegExp(`/manga/${id}$`));
});

for (const mode of ['scroll', 'paged']) {
  test(`pages that cannot be loaded say so in ${mode} mode, and can be tried again`, async ({ page, kani }) => {
    const { chapters } = await kani.series();
    await kani.download(chapters[0]);
    await useMode(page, mode);
    await page.route('**/page/0?*', (route) => route.abort());
    await page.goto(`/reader/${chapters[0]}`);
    await expect(page.getByText('Page 1 could not be loaded')).toBeVisible();
    await page.unroute('**/page/0?*');
    await page.getByRole('button', { name: 'Retry' }).click();
    await expect.poll(() => inView(page, 0)).toBe(true);
    await expect(page.getByText('Page 1 could not be loaded')).toHaveCount(0);

    await page.route('**/page/*?*', (route) => route.abort());
    await page.reload();
    await expect(page.getByRole('heading', { name: 'These pages could not be loaded' })).toBeVisible();
    await page.unroute('**/page/*?*');
    await page.getByRole('button', { name: 'Retry' }).click();
    await expect(shownPage(page)).toBeVisible();
    await expect.poll(() => shownPage(page).evaluate((img) => img.naturalWidth)).toBe(800);
  });
}

test('downloading ahead goes as far as asked', async ({ page, kani }) => {
  const { chapters } = await kani.series();
  await kani.download(chapters[0]);
  await readerIn(page, { kani_download_ahead_enabled: 'true', kani_download_ahead_count: '2' });
  await page.goto(`/reader/${chapters[0]}`);
  await expect(shownPage(page)).toBeVisible();
  for (const ahead of [chapters[1], chapters[2]]) {
    await expect.poll(() => kani.admin.call('GET', `/chapter/${ahead}/pages`).then(() => true, () => false)).toBe(true);
  }
  expect(await kani.admin.call('GET', `/chapter/${chapters[3]}/pages`).then(() => true, () => false)).toBe(false);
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
  await allReadable(page, 'This chapter could not be downloaded');
  await expect(page.locator('#reader-top').getByText(title.title)).toBeVisible();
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
