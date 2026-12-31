import { expect, test } from '../fixtures.mjs';

const update = (page, { title }) => page.getByRole('main').getByRole('listitem')
  .filter({ has: page.getByRole('button', { name: `Actions for ${title}` }) });
const cover = (page, title) => page.getByRole('main').getByRole('link', { name: title }).first();

test('a chapter released since the last scan shows up in Updates', async ({ page, kani }) => {
  const { id, title, chapters } = await kani.series();
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: chapters, is_read: true });
  const newest = kani.site.release(title.id, 1);

  await page.goto(`/manga/${id}`);
  await expect(page.getByRole('button', { name: 'Up to date' })).toBeVisible();
  await page.getByRole('button', { name: 'Scan', exact: true }).click();
  await expect(page.getByText('1 new chapter found')).toBeVisible();
  await expect(page.getByRole('button', { name: new RegExp(`^Continue Ch\\. ${newest}$`) })).toBeVisible();
  await expect(page.getByRole('link', { name: new RegExp(`Ch\\. ${newest}\\b`) })).toBeVisible();
  await expect(page.getByRole('tab', { name: `Chapters · ${newest}` })).toBeVisible();

  await page.goto('/updates');
  await expect(page.getByRole('main').getByText(title.title).first()).toBeVisible();
  await expect(page.getByRole('main').getByText(new RegExp(`Ch\\. ${newest}\\b`)).first()).toBeVisible();
});

test('Updates and the series say why a source could not be checked', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  const listed = title.chapters.splice(0);

  await page.goto(`/manga/${id}`);
  await page.getByRole('button', { name: 'Scan', exact: true }).click();
  await expect(page.getByText('no longer lists any chapters').first()).toBeVisible();

  await page.goto('/updates');
  const main = page.getByRole('main');
  await expect(main.getByText(/^Last checked /)).toBeVisible();
  await expect(main.getByText('shelf-one no longer lists any chapters.')).toBeVisible();
  await main.getByRole('link', { name: title.title }).first().click();
  await expect(page.getByRole('status').getByText('shelf-one no longer lists any chapters.')).toBeVisible();

  title.chapters.push(...listed);
  await page.getByRole('button', { name: 'Scan', exact: true }).click();
  await expect(page.getByText('No new chapters')).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: /^Start Ch\. / })).toBeVisible();
  await expect(page.getByText('no longer lists any chapters')).toHaveCount(0);
});

test('a scan shows on the scan button, and only a scan of the tab in a category', async ({ page, kani }) => {
  const inside = await kani.series();
  await kani.series();
  const { id } = await kani.admin.call('POST', '/categories', { name: 'Evenings', sort_order: 2 });
  await kani.admin.call('PUT', `/manga/${inside.id}/categories`, { category_ids: [id] });
  kani.site.state.slow = 1500;

  await page.goto('/');
  await page.getByRole('tab', { name: 'Evenings' }).click();
  await page.getByRole('button', { name: 'Scan these' }).click();
  await expect(page.getByRole('button', { name: 'Scanning…' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Refresh details' })).toBeEnabled();
  await expect(page.getByText('Scanned 1 manga — no new chapters')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Scan these' })).toBeEnabled();
});

test('first setup asks whether to look for new chapters automatically', async ({ page, kani }) => {
  await page.goto('/onboarding');
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page.getByRole('heading', { name: 'Look for new chapters automatically?' })).toBeVisible();
  await expect(page.getByRole('radio', { name: 'Yes, every hour' })).toBeChecked();
  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page.getByRole('heading', { name: 'Install your first source' })).toBeVisible();
  const settings = await kani.admin.call('GET', '/settings');
  expect(settings.auto_scan).toBe(true);
  await kani.admin.call('PATCH', '/settings', { Scan: { ...settings, auto_scan: false } });
});

test('a series found by searching every source can be added to the library', async ({ page, kani }) => {
  const title = kani.unusedTitle();
  title.title = 'Borrowed Thunder';
  await page.goto('/search');
  await page.getByRole('searchbox', { name: 'Search manga' }).fill(title.title);
  await page.getByRole('main').getByRole('link', { name: title.title }).first().click();
  await expect(page.getByRole('heading', { name: title.title, level: 1 })).toBeVisible();
  await page.getByRole('button', { name: 'Add to Library' }).click();
  await page.getByRole('link', { name: 'Go to Library Entry' }).click();
  await expect(page.getByRole('button', { name: /^Start Ch\. / })).toBeVisible();

  await page.goto('/');
  await page.getByRole('searchbox', { name: 'Search library' }).fill(title.title);
  await expect(cover(page, title.title)).toBeVisible();
});

test('a category shows only its own series', async ({ page, kani }) => {
  const inside = await kani.series();
  const outside = await kani.series();
  const { id } = await kani.admin.call('POST', '/categories', { name: 'Weekend', sort_order: 1 });
  await kani.admin.call('PUT', `/manga/${inside.id}/categories`, { category_ids: [id] });

  await page.goto('/');
  await expect(cover(page, outside.title.title)).toBeVisible();
  await page.getByRole('tab', { name: 'Weekend' }).click();
  await expect(cover(page, outside.title.title)).toHaveCount(0);
  await expect(cover(page, inside.title.title)).toBeVisible();
});

test('each person sees only their own reading progress', async ({ page, browser, kani }) => {
  const { id, chapters } = await kani.series();
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: chapters, is_read: true });
  const other = await kani.person('second');
  const context = await browser.newContext({ baseURL: kani.url });
  await context.addCookies(other.cookies());
  const theirs = await context.newPage();

  await page.goto(`/manga/${id}`);
  await expect(page.getByRole('button', { name: 'Up to date' })).toBeVisible();
  await theirs.goto(`/manga/${id}`);
  await expect(theirs.getByRole('button', { name: /^Start Ch\. / })).toBeVisible();
  await context.close();
});

test('Select all downloads every chapter of a long series, not only those on the page', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  const total = kani.site.release(title.id, 55);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  await expect.poll(async () => (await kani.admin.chapters(id)).length).toBe(total);

  await page.goto(`/manga/${id}`);
  await page.getByRole('button', { name: 'More for this page' }).click();
  await page.getByRole('menuitem', { name: 'Select chapters' }).click();
  await page.getByRole('button', { name: 'Select', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Select all' }).click();
  await expect(page.getByText(`${total} selected`)).toBeVisible();
  await page.getByRole('button', { name: 'Download', exact: true }).click();
  await expect(page.getByText(`Queued ${total} chapters for download`)).toBeVisible();
});

test('a series opens at the top of its page, however long its title is', async ({ page, kani }) => {
  const id = await kani.admin.add(kani.sources.two, kani.site.titles[8].id);
  await expect.poll(async () => (await kani.admin.chapters(id)).length).toBeGreaterThan(0);
  await page.goto(`/manga/${id}`);
  await expect(page.getByRole('listbox', { name: 'Chapters' }).getByRole('option').first()).toBeAttached();
  await page.waitForTimeout(500);
  expect(await page.locator('#page-content').evaluate((el) => el.scrollTop)).toBe(0);
});

test('open pages show a new series and new chapters without a reload', async ({ page, context, kani }) => {
  await kani.series();
  const updates = await context.newPage();
  await updates.goto('/updates');
  await page.goto('/');
  await page.waitForLoadState('networkidle').catch(() => {});

  const { id, title } = await kani.series();
  await expect(cover(page, title.title)).toBeVisible();

  await page.waitForTimeout(1100);
  kani.site.release(title.id, 2);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  await expect(page.locator(`[data-manga-id="${id}"]`).getByLabel('2 new chapters')).toBeVisible();
  await expect(updates.getByRole('main').getByText(title.title).first()).toBeVisible();
  await updates.close();
});

test('a chapter stays new until it is read or dismissed', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await page.waitForTimeout(1100);
  kani.site.release(title.id, 2);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  const card = page.locator(`[data-manga-id="${id}"]`);
  const menu = page.getByRole('navigation').getByRole('link', { name: 'Updates' });

  await page.goto('/');
  await expect(card.getByLabel('2 new chapters')).toBeVisible();
  await expect(menu.getByLabel(/ new$/)).toBeVisible();
  const spare = await menu.getByLabel(/ new$/).evaluate((el) => {
    const number = document.createRange();
    number.selectNodeContents(el);
    return el.getBoundingClientRect().width - number.getBoundingClientRect().width;
  });
  expect(spare).toBeLessThan(13);
  const before = Number(await menu.getByLabel(/ new$/).textContent());
  await cover(page, title.title).click();
  const more = page.getByRole('button', { name: 'More for this page' });
  await more.click();
  await expect(page.getByRole('menuitem', { name: 'Dismiss 2 new' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.goBack();
  await expect(card.getByLabel('2 new chapters')).toBeVisible();

  const newest = Math.max(...(await kani.admin.chapters(id)));
  await page.goto(`/manga/${id}`);
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: [newest], is_read: true });
  await page.reload();
  const marked = page.getByRole('listbox', { name: 'Chapters' }).getByText('New', { exact: true });
  await expect(marked).toHaveCount(1);
  await more.click();
  await page.getByRole('menuitem', { name: 'Dismiss 1 new' }).click();
  await expect(marked).toHaveCount(0);
  await more.click();
  await expect(page.getByRole('menuitem', { name: 'Select chapters' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: /^Dismiss/ })).toHaveCount(0);
  if (before > 2) await expect(menu.getByLabel(`${before - 2} new`)).toBeVisible();
  else await expect(menu.getByLabel(/ new$/)).toHaveCount(0);
});

test('Updates shows the series a person follows, and all of them on request', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await page.waitForTimeout(1100);
  kani.site.release(title.id, 1);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  const main = page.getByRole('main');

  await page.goto('/updates');
  await expect(main.getByText(title.title).first()).toBeVisible();
  await kani.admin.call('PUT', `/manga/${id}/tracking`, { followed: false });
  await page.reload();
  await expect(main.getByText(/^Last checked /)).toBeVisible();
  await page.waitForLoadState('networkidle').catch(() => {});
  await expect(main.getByText(title.title)).toHaveCount(0);
  const menu = page.getByRole('button', { name: 'More for this page' });
  await menu.click();
  await page.getByRole('menuitem', { name: 'Show all series' }).click();
  await expect(update(page, title)).toContainText('1 new');
  await menu.click();
  await page.getByRole('menuitem', { name: 'Dismiss all new' }).click();
  await expect(update(page, title)).toContainText('Dismissed');
  await menu.click();
  await expect(page.getByRole('menuitem', { name: 'Dismiss all new' })).toBeDisabled();
  await menu.click();
  await expect(menu).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('Updates opens the first new chapter, and lists every one of them on request', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await page.waitForTimeout(1100);
  const newest = kani.site.release(title.id, 3);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  const row = update(page, title);

  await page.goto('/updates');
  await expect(row).toContainText(`3 new · Ch. ${newest - 2} to ${newest}`);
  await expect(page.getByRole('heading', { name: 'Today' })).toBeVisible();
  await row.getByRole('button', { name: /^3 new/ }).click();
  const chapters = row.getByRole('list').getByRole('listitem');
  await expect(chapters).toHaveCount(3);
  await chapters.nth(1).getByRole('button', { name: /^Download/ }).click();
  await expect(chapters.nth(1).getByRole('img', { name: 'Downloaded' })).toBeVisible();
  await expect(chapters.nth(0).getByRole('button', { name: /^Download/ })).toBeEnabled();
  await row.getByRole('button', { name: /^3 new/ }).click();
  await expect(chapters).toHaveCount(0);

  await row.getByRole('link', { name: new RegExp(`Ch\\. ${newest - 2}\\b`) }).click();
  await expect(page).toHaveURL(/\/reader\/\d+/);
  await expect(page.locator('#reader-root, .reader, canvas, img').first()).toBeVisible();
  const opened = Number(page.url().match(/reader\/(\d+)/)[1]);
  await kani.admin.call('PUT', '/chapters/read_status', { chapter_ids: [opened], is_read: true });
  await page.goBack();
  await expect(row).toContainText(`2 new · Ch. ${newest - 1}, ${newest}`);

  await row.getByRole('button', { name: `Actions for ${title.title}` }).click();
  await page.getByRole('menuitem', { name: 'Mark as read' }).click();
  await expect(row).toContainText('Read · Ch.');
  await expect(page.getByRole('heading', { name: 'Earlier' })).toBeVisible();
});

test('Updates can look for new chapters', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await kani.admin.call('PUT', `/manga/${id}/tracking`, { followed: true });
  await page.waitForTimeout(1100);
  await page.goto('/updates');
  const newest = kani.site.release(title.id, 1);
  await page.getByRole('main').getByRole('button', { name: 'Scan' }).click();
  await expect(update(page, title)).toContainText(`1 new · Ch. ${newest}`);
  await expect(page.getByText(/^Last checked just now/)).toBeVisible();

  const choices = page.getByRole('menuitem');
  const open = () => update(page, title).getByRole('button', { name: /^Actions for/ }).click();
  if (test.info().project.name === 'phone') {
    await open();
    await choices.filter({ hasText: 'Download' }).click();
    await expect(page.getByText('Download queued.')).toBeVisible();
  } else {
    await update(page, title).getByRole('button', { name: /^Download/ }).click();
  }
  const chapters = () => kani.admin.call('GET', `/manga/${id}/chapters?page=1&page_size=1`);
  await expect.poll(async () => (await chapters()).chapters[0].download_status).toBe(2);
  await page.reload();
  await open();
  await expect(choices.filter({ hasText: 'Open series' })).toBeVisible();
  await expect(choices.filter({ hasText: 'Download' })).toHaveCount(0);
});

test('a browser message about new chapters opens the series', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  await page.addInitScript(() => {
    localStorage.setItem('kani_browser_notifications', 'true');
    window.shown = [];
    window.Notification = class { constructor(name) { this.name = name; window.shown.push(this); } close() {} };
    window.Notification.permission = 'granted';
  });
  await page.goto('/updates');
  await expect(page.getByText(/^Last checked /)).toBeVisible();
  await page.waitForTimeout(1100);
  kani.site.release(title.id, 1);
  await kani.admin.call('POST', `/manga/${id}/scan`);
  await expect.poll(() => page.evaluate((name) => window.shown.some((n) => n.name === name), title.title)).toBe(true);
  await page.evaluate((name) => window.shown.find((n) => n.name === name).onclick(), title.title);
  await expect(page).toHaveURL(new RegExp(`/manga/${id}$`));
});

test('the library starts with the series that has the newest chapter, not the one last edited', async ({ page, kani }) => {
  const older = await kani.series();
  await page.waitForTimeout(1100);
  const newer = await kani.series();
  await page.waitForTimeout(1100);
  kani.site.release(older.title.id, 1);
  await kani.admin.call('POST', `/manga/${older.id}/scan`);
  await kani.admin.call('PATCH', `/manga/${newer.id}/notes`, { notes: 'x' });
  await page.goto('/');
  await expect(page.locator('.manga-card:visible').first()).toContainText(older.title.title);
});
