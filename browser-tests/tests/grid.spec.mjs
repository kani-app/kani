import { expect, test } from '../fixtures.mjs';

const card = (page, title) => page.locator('.manga-card:visible').filter({ hasText: title });
const top = async (page, title) => Math.round((await card(page, title).boundingBox()).y);

async function firstInView(page) {
  return page.evaluate(() => {
    const grid = [...document.querySelectorAll('.manga-grid')].find((g) => g.getClientRects().length);
    let scroller = grid.parentElement;
    while (!/auto|scroll/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    const edge = scroller.getBoundingClientRect().top;
    const first = [...grid.querySelectorAll('.manga-card')].find((c) => c.getBoundingClientRect().bottom > edge + 1);
    return first.querySelector('.title').textContent;
  });
}

async function scrollTo(page, title) {
  await expect(async () => {
    await page.locator('.manga-card:visible').last().scrollIntoViewIfNeeded();
    await expect(card(page, title)).toHaveCount(1, { timeout: 500 });
  }).toPass();
  await card(page, title).evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(300);
}

async function setCardSize(page, value) {
  const behind = page.getByRole('main').getByRole('button', { name: /^(Display|Sort and filter)/ });
  const inside = await behind.isVisible();
  if (inside) await behind.click();
  await page.getByLabel('Tile size').and(page.locator(':visible')).selectOption(value);
  if (inside) await page.keyboard.press('Escape');
}

async function keepsItsPlace(page, title, sizes = true) {
  await scrollTo(page, title);
  const first = await firstInView(page);
  const size = page.viewportSize();
  for (const change of [
    ...(sizes ? [() => setCardSize(page, 'sm'), () => setCardSize(page, 'lg')] : []),
    () => page.setViewportSize({ width: size.width - 80, height: size.height - 90 }),
    () => page.setViewportSize(size),
    ...(sizes ? [() => setCardSize(page, 'md')] : []),
  ]) {
    await change();
    await page.waitForTimeout(400);
    await expect(card(page, first)).toBeInViewport();
  }
}

test('changing the card size or the window keeps your place on a source, without loading anything twice', async ({ page, kani }) => {
  const asked = [];
  page.on('request', (r) => { if (/\/popular\?/.test(r.url())) asked.push(new URL(r.url()).searchParams.get('page')); });
  await page.goto(`/source/${kani.sources.one}`);
  await keepsItsPlace(page, kani.site.titles[21].title);
  expect(asked).toEqual([...new Set(asked)]);
});

test('going back to a source returns to the title that was opened', async ({ page, kani }, info) => {
  await page.goto(`/source/${kani.sources.one}`);
  if (info.project.name === 'desktop') await page.getByRole('button', { name: 'Next page' }).click();
  const { title } = kani.site.titles[47];
  await scrollTo(page, title);
  const before = await top(page, title);
  await card(page, title).click();
  await expect(page.getByRole('heading', { name: title, level: 1 })).toBeVisible();
  await page.goBack();
  await expect(card(page, title)).toBeInViewport();
  expect(Math.abs(await top(page, title) - before)).toBeLessThan(4);
  await page.reload();
  await expect(card(page, title)).toBeInViewport();
});

test('Popular and Search in a source each keep their own page', async ({ page, kani }, info) => {
  test.skip(info.project.name === 'phone', 'a phone has no page numbers');
  await page.goto(`/source/${kani.sources.one}`);
  await page.getByRole('button', { name: 'Next page' }).click();
  await expect(card(page, kani.site.titles[30].title)).toBeVisible();
  await page.getByRole('tab', { name: 'Search' }).click();
  await expect(page).not.toHaveURL(/page=2/);
  await page.getByRole('tab', { name: 'Popular' }).click();
  await expect(page).toHaveURL(/page=2/);
  await expect(card(page, kani.site.titles[30].title)).toBeVisible();
});

test('the library keeps your place through a new card size, a new window size and Back', async ({ page, kani }, info) => {
  const added = kani.site.titles.slice(40).filter((t) => !t.title.includes('Glasshouse')).slice(0, 36);
  for (const { id } of added) await kani.admin.add(kani.sources.two, id);
  await page.goto('/?sort=name_asc');
  const { title } = [...added].sort((a, b) => a.title.localeCompare(b.title))[25];
  await keepsItsPlace(page, title, info.project.name === 'desktop');

  await scrollTo(page, title);
  const before = await top(page, title);
  await card(page, title).click();
  await expect(page.getByRole('heading', { name: title, level: 1 })).toBeVisible();
  await page.goBack();
  await expect(card(page, title)).toBeInViewport();
  await expect.poll(async () => Math.abs(await top(page, title) - before)).toBeLessThan(4);
});

test('the card size control is in the same place in every tab of a source', async ({ page, kani }) => {
  await page.goto(`/source/${kani.sources.one}`);
  const size = page.getByLabel('Tile size').and(page.locator(':visible'));
  const popular = await size.boundingBox();
  await page.getByRole('tab', { name: 'Search' }).click();
  await expect.poll(() => size.boundingBox()).toEqual(popular);
});

test('the controls of the library share one height and text size', async ({ page }, info) => {
  await page.goto('/');
  const main = page.getByRole('main');
  const phone = info.project.name === 'phone';
  const look = (control) => control.evaluate((el) => ({
    height: el.offsetHeight, fontSize: getComputedStyle(el.querySelector('span:not([aria-hidden])') ?? el).fontSize,
  }));
  const wanted = await look(main.getByRole('searchbox', { name: 'Search library' }));
  if (phone) {
    expect((await look(main.getByRole('button', { name: 'Sort and filter' }))).height).toBe(wanted.height);
  } else {
    for (const name of ['Filters', 'Sort order', 'Display']) {
      expect(await look(main.getByRole('button', { name, exact: true })), name).toEqual(wanted);
    }
  }
  await main.getByRole('button', { name: phone ? 'Sort and filter' : 'Filters' }).click();
  const fields = page.getByRole('dialog').locator('.input');
  await expect(fields).toHaveCount(phone ? 8 : 6);
  for (const field of await fields.all()) expect(await look(field)).toEqual(wanted);
});

test('a large library comes back whole after scrolling far down it', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('kani_library_pagination', 'infinite'));
  await page.route(/\/rest\/library\?/, (route) => {
    const params = new URL(route.request().url()).searchParams;
    const at = Number(params.get('page'));
    const size = Number(params.get('page_size'));
    if (size > 200) return route.continue();
    const items = Array.from({ length: 400 }, (_, i) => ({ id: String(9000 + i), title: `Series ${i + 1}.`, cover_url: null, new_chapter_count: 0 }));
    return route.fulfill({ json: { items: items.slice((at - 1) * size, at * size), has_next_page: at * size < items.length } });
  });
  await page.goto('/');
  await scrollTo(page, 'Series 230.');
  const first = await firstInView(page);
  await page.getByRole('link', { name: 'Updates' }).and(page.locator(':visible')).first().click();
  await expect(page).toHaveURL(/updates/);
  await page.goBack();
  await expect(card(page, first)).toBeInViewport();
  await expect(card(page, 'Series 1.')).toHaveCount(1);
});
