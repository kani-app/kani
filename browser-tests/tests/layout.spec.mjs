import { expect, test } from '../fixtures.mjs';

const PAGES = ['/', '/sources', '/search', '/updates', '/downloads', '/stats', '/settings'];

async function placed(page) {
  return page.evaluate(() => {
    const box = (element) => {
      const { x, y, width, height } = element.getBoundingClientRect();
      return width > 0 && height > 0 ? [x, y, width, height].map(Math.round).join(' ') : null;
    };
    const found = {};
    for (const nav of document.querySelectorAll('nav[aria-label="Main navigation"]')) {
      for (const link of nav.querySelectorAll('a[href], button')) {
        const at = box(link);
        if (at) found[link.getAttribute('href') ?? link.getAttribute('aria-label') ?? link.textContent.trim()] = at;
      }
    }
    const bell = [...document.querySelectorAll('button[aria-label^="Notifications"]')].map(box).find(Boolean);
    found.notifications = bell ?? 'missing';
    const crumb = [...document.querySelectorAll('nav[aria-label="Breadcrumb"]')].map(box).find(Boolean);
    found.breadcrumb = crumb?.split(' ').slice(0, 2).join(' ') ?? 'missing';
    return found;
  });
}

test('the navigation, page title and notifications stay put from page to page', async ({ page, kani }) => {
  await kani.series();
  await page.goto(PAGES[0]);
  await page.waitForLoadState('networkidle').catch(() => {});
  const first = await placed(page);
  expect(Object.keys(first).length).toBeGreaterThan(4);
  for (const path of PAGES.slice(1)) {
    await page.goto(path);
    await expect(page.locator('nav[aria-label="Breadcrumb"]')).not.toBeEmpty();
    await expect.poll(() => placed(page), { message: path }).toEqual(first);
  }
});

test('every page scrolls at the edge of the window, with its content in line', async ({ page, kani }, info) => {
  test.skip(info.project.name === 'phone', 'the whole page scrolls on a phone');
  const { id, title, chapters } = await kani.series();
  await kani.download(chapters[0]);
  title.chapters.push({ number: 1, upload: 961, group: 'Better Group', date: new Date().toISOString() });
  await kani.admin.call('POST', `/manga/${id}/scanlator_preferences`, { scanlator: 'Better Group', priority: 10, blocked: false });
  await kani.admin.call('POST', `/manga/${id}/refresh`, { fetch_chapters: true });

  const scroller = page.locator('.page-body:visible, .page-body--fit:visible').first();
  const measure = () => scroller.evaluate((el) => {
    const right = (element) => {
      const { paddingRight, borderRightWidth } = getComputedStyle(element);
      return element.getBoundingClientRect().right - parseFloat(paddingRight) - parseFloat(borderRightWidth);
    };
    const scrollbar = el.offsetWidth - el.clientWidth;
    return {
      scrollbarFromEdge: Math.round(innerWidth - el.getBoundingClientRect().right),
      contentOutOfLine: Math.round(right(el.parentElement) - (right(el) - scrollbar)),
    };
  });
  for (const path of ['/', '/updates', '/upgrades', '/downloads', '/jobs', '/stats', '/search', `/source/${kani.sources.one}`, `/manga/${id}`]) {
    await page.goto(path);
    for (const width of [1440, 2200]) {
      await page.setViewportSize({ width, height: 900 });
      await expect.poll(measure, { message: `${path} at ${width}` }).toEqual({ scrollbarFromEdge: 0, contentOutOfLine: 0 });
    }
  }
});

test('addresses people type for the library, statistics and logs lead there', async ({ page }) => {
  for (const [typed, shown] of [['/library?sort=name_asc', '/?sort=name_asc'], ['/statistics', '/stats'], ['/logs', '/admin/logs']]) {
    await page.goto(typed);
    await expect.poll(() => page.evaluate(() => location.pathname + location.search)).toBe(shown);
    await expect(page.getByText('Page not found')).toHaveCount(0);
    await expect(page.getByRole('main')).not.toBeEmpty();
  }
});

test('messages at the top of a page can be read and used', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('main')).not.toBeEmpty();
  await page.evaluate(() => dispatchEvent(new CustomEvent('kani:sse-disconnected')));
  await page.getByText('Kani cannot be reached').click({ trial: true });
  await page.evaluate(() => dispatchEvent(new CustomEvent('kani:server-restart')));
  const reloaded = page.waitForEvent('load');
  await page.getByRole('button', { name: 'Reload' }).click();
  await reloaded;
  await expect(page.getByText('Server restarted')).toHaveCount(0);
});

const slowSettings = (page, ms) => page.route('**/rest/settings', async (route) => {
  await new Promise((resolve) => setTimeout(resolve, ms));
  await route.continue().catch(() => {});
});

const goTo = (page, path) => page.evaluate((to) => {
  const link = Object.assign(document.createElement('a'), { href: to });
  document.body.append(link);
  link.click();
  link.remove();
}, path);

test('a placeholder makes way for the page, also on a second visit', async ({ page }) => {
  await slowSettings(page, 600);
  const content = page.locator('#page-content');
  const filter = content.getByRole('searchbox', { name: /Filter/ }).and(page.locator(':visible'));
  await page.goto('/settings');
  await expect(filter).toBeVisible();
  for (const other of ['/downloads', '/updates']) {
    await goTo(page, other);
    await expect(filter).toHaveCount(0);
    await goTo(page, '/settings');
    await expect(content.locator('.skeleton').first()).toBeVisible();
    await expect(filter).toBeVisible();
    await expect(content.locator('.skeleton')).toHaveCount(0);
  }
});

test('a page that loads slowly does not appear on the page opened after it', async ({ page }) => {
  await slowSettings(page, 1500);
  await page.goto('/downloads');
  const answered = page.waitForResponse('**/rest/settings');
  await goTo(page, '/settings');
  await expect(page.locator('#page-content .skeleton').first()).toBeVisible();
  await goTo(page, '/updates');
  await expect(page).toHaveTitle(/Updates/);
  await answered;
  await page.waitForTimeout(300);
  await expect(page.locator('#page-content').getByPlaceholder(/Filter/)).toHaveCount(0);
  await expect(page.locator('#page-content > *')).toHaveCount(1);
});
