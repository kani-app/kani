import { expect, test } from '../fixtures.mjs';

test('a series an import could not place is found and added from the list', async ({ page, kani }) => {
  const title = kani.unusedTitle();
  await page.route('**/rest/library/pending-imports', (route) => route.fulfill({
    json: [{ id: 5, origin: 'tachiyomi', title: title.title, source_hint: 'Elsewhere', source_manga_id: '/m/1' }],
  }), { times: 1 });
  let chosen;
  await page.route('**/rest/library/pending-imports/5/resolve', async (route) => {
    chosen = route.request().postDataJSON();
    await route.fulfill({ json: { manga_id: 1 } });
  });
  await page.goto('/settings?section=manga-management');
  await page.getByRole('button', { name: 'Link…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Search' }).click();
  await page.getByRole('dialog').getByRole('button', { name: title.title }).first().click();
  await expect(page.getByText('Linked and added to your library.')).toBeVisible();
  expect(chosen.source_manga_id).toBeTruthy();
  expect([kani.sources.one, kani.sources.two].map(Number)).toContain(chosen.source_id);
  await expect(page.getByText('No pending imports')).toBeVisible();
});
