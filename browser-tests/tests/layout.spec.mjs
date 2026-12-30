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
