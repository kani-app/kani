import { expect, test } from '../fixtures.mjs';

test('a source can be switched off and on again', async ({ page, kani }) => {
  const id = await kani.source('switch');
  await page.goto(`/source/${id}`);
  await page.getByRole('tab', { name: 'Settings' }).click();
  await page.locator('.kani-toggle:has([aria-label$=" source"])').click();
  await expect(page.getByText('Switched off')).toBeVisible();
  await page.reload();
  await page.getByRole('tab', { name: 'Popular' }).click();
  await expect(page.getByText('This extension is disabled')).toBeVisible();

  await page.getByRole('tab', { name: 'Settings' }).click();
  await page.locator('.kani-toggle:has([aria-label$=" source"])').click();
  await expect(page.getByText('Loaded and ready to use')).toBeVisible();
  await page.getByRole('tab', { name: 'Popular' }).click();
  await expect(page.getByRole('link', { name: kani.site.titles[0].title }).first()).toBeVisible();
});

test('a pasted YAML definition becomes a source that can be browsed, and repaired by pasting it again', async ({ page, kani }) => {
  const good = kani.definition('pasted');
  const paste = async (definition) => {
    await page.goto('/sources');
    await page.getByRole('button', { name: 'Add source' }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByText('Paste YAML').click();
    await dialog.getByLabel('YAML definition').fill(definition);
    await dialog.getByRole('button', { name: 'Add source' }).click();
    await expect(dialog).toHaveCount(0);
  };
  await paste(good.replaceAll('/pasted/popular', '/pasted/moved'));
  const id = (await kani.admin.call('GET', '/sources')).find((s) => s.name === 'shelf-pasted').id;
  await kani.grant(id);
  await page.goto(`/source/${id}`);
  await expect(page.getByText('Failed to load manga. The site has nothing at this address. It may have moved.')).toBeVisible();

  await paste(good);
  await page.goto(`/source/${id}`);
  await expect(page.getByRole('link', { name: kani.site.titles[0].title }).first()).toBeVisible();
});

test('a series whose source was deleted can be moved to another source', async ({ page, kani }) => {
  const dying = await kani.source('dying');
  const { id, title } = await kani.series(dying);
  await kani.admin.call('DELETE', `/sources/${dying}`);

  await page.goto(`/manga/${id}`);
  await page.getByRole('tab', { name: 'Manage' }).click();
  await page.getByRole('tab', { name: 'Danger zone' }).click();
  await page.getByRole('button', { name: /^Migrate/ }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: title.title }).first().click();
  await dialog.getByRole('button', { name: 'Migrate', exact: true }).click();
  await expect(dialog.getByText('Migration complete!')).toBeVisible();
  const moved = await kani.admin.call('GET', `/manga/${id}/details`);
  expect(JSON.stringify(moved)).toContain('shelf-');
});

test('a site that refuses Kani says so, and does not sign the person out', async ({ page, kani }) => {
  const id = await kani.source('refusing');
  kani.site.state.refuse.add('refusing');
  await page.goto(`/source/${id}`);
  await expect(page.getByText('Failed to load manga. The site refused the request.')).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/source/${id}`));

  kani.site.state.refuse.clear();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByRole('link', { name: kani.site.titles[0].title }).first()).toBeVisible();
});

test('an open source page shows the new listing when the source is replaced', async ({ page, kani }) => {
  const good = kani.definition('swapped');
  const install = (definition) => kani.admin.call('POST', '/sources/yaml', { content: definition });
  await install(good.replaceAll('/swapped/popular', '/swapped/moved'));
  const id = (await kani.admin.call('GET', '/sources')).find((s) => s.name === 'shelf-swapped').id;
  await kani.grant(id);
  await page.goto(`/source/${id}`);
  await expect(page.getByText('The site has nothing at this address.')).toBeVisible();

  await install(good);
  await expect(page.getByRole('link', { name: kani.site.titles[0].title }).first()).toBeVisible();
});

test('a series links to its page on the site, in the same place in the library as on its source', async ({ page, kani }) => {
  const { id, title } = await kani.series();
  const link = page.getByRole('menuitem', { name: 'View on source' });
  const seen = [];
  for (const path of [`/source/${kani.sources.one}/manga/${title.id}`, `/manga/${id}`]) {
    await page.goto(path);
    await expect(page.getByRole('heading', { name: title.title, level: 1 })).toBeVisible();
    await page.getByRole('button', { name: 'More for this page' }).click();
    await expect(link).toHaveAttribute('href', `${kani.site.base}/title/${title.id}`);
    seen.push(await link.boundingBox());
  }
  expect(seen[1]).toEqual(seen[0]);
});

test('a failed add says why, and an add without chapters can be tried again', async ({ page, kani }) => {
  const title = kani.unusedTitle();
  title.title = 'Quiet Arithmetic';
  const add = page.getByRole('button', { name: 'Add to Library' });
  await page.goto(`/source/${kani.sources.one}/manga/${title.id}`);
  await expect(add).toBeVisible();

  await page.route(/\/rest\/sources\/\d+\/save\//, (route) => route.fulfill({ status: 502, json: { error: 'The source did not answer.' } }), { times: 1 });
  await add.click();
  await expect(page.getByText('The source did not answer.')).toBeVisible();
  await expect(add).toBeEnabled();

  kani.site.state.noList.add(title.id);
  await add.click();
  await expect(page.getByText(/^Added, but without chapters\. /)).toBeVisible();
  kani.site.state.noList.clear();
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('Added to your library')).toBeVisible();
  await page.getByRole('link', { name: 'Go to Library Entry' }).click();
  await expect(page.getByRole('button', { name: /^Start Ch\. / })).toBeVisible();
});

test('the warning about a similar series names its source, and can be cancelled', async ({ page, kani }) => {
  const { title } = await kani.series();
  const add = page.getByRole('button', { name: 'Add to Library' });
  await page.goto(`/source/${kani.sources.two}/manga/${title.id}`);
  await add.click();
  const warning = page.getByRole('group', { name: 'Possible duplicate detected' });
  await expect(warning.getByText(/^shelf-one · 100% match/)).toBeVisible();
  await warning.getByRole('button', { name: 'Cancel' }).click();
  await expect(warning).toHaveCount(0);
  await expect(add).toBeEnabled();
  await add.click();
  await page.getByRole('button', { name: 'Add anyway' }).click();
  await expect(page.getByRole('link', { name: 'Go to Library Entry' })).toBeVisible();
});

test('after adding, the series can be put in a category', async ({ page, kani }) => {
  await kani.admin.call('POST', '/categories', { name: 'Just added', sort_order: 9 });
  const title = kani.unusedTitle();
  title.title = 'Forty Umbrellas';
  await page.goto(`/source/${kani.sources.one}/manga/${title.id}`);
  await page.getByRole('button', { name: 'Add to Library' }).click();
  await page.getByRole('button', { name: 'Just added' }).click();
  await expect(page.getByRole('button', { name: 'Just added', pressed: true })).toBeVisible();
  await page.goto('/');
  await page.getByRole('tab', { name: 'Just added' }).click();
  await expect(page.getByRole('main').getByRole('link', { name: title.title }).first()).toBeVisible();
});

test('a series that cannot be loaded offers to try again', async ({ page, kani }) => {
  const title = kani.unusedTitle();
  await page.route(/\/rest\/sources\/\d+\/details\//, (route) => route.fulfill({ status: 502, json: { error: 'No answer.' } }));
  await page.goto(`/source/${kani.sources.one}/manga/${title.id}`);
  await expect(page.getByText('The series could not be loaded.')).toBeVisible();
  await page.unroute(/\/rest\/sources\/\d+\/details\//);
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByRole('heading', { name: title.title, level: 1 })).toBeVisible();
});

test('a source that lists nothing, or is refused, says so where it is used and in its health', async ({ page, kani }) => {
  const source = kani.sources.two;
  const main = page.getByRole('main');
  kani.site.state.blank.add('two');
  await page.goto(`/source/${source}`);
  await expect(main.getByText('The page loaded, but nothing on it matched.')).toBeVisible();
  await page.goto('/settings?section=sources-health');
  await expect(main.getByText('Popular series: The page loaded, but nothing on it matched.')).toBeVisible();

  kani.site.state.blank.clear();
  kani.site.state.refuse.add('two');
  await page.goto(`/source/${source}`);
  await expect(main.getByText(/Failed to load manga\./)).toBeVisible();
  await page.goto('/settings?section=sources-health');
  await expect(main.getByText(/Popular series: HTTP 403/)).toBeVisible();
  await expect(main.getByText(/\/popular/)).toBeVisible();

  kani.site.state.refuse.clear();
  await page.goto(`/source/${source}`);
  await expect(main.getByRole('link', { name: kani.site.titles[0].title }).first()).toBeVisible();
  await page.goto('/settings?section=sources-health');
  await expect(main.getByRole('cell', { name: 'shelf-two' })).toBeVisible();
  await expect(main.getByText(/Popular series: HTTP 403/)).toHaveCount(0);
});

test('a source that does not exist says so', async ({ page }) => {
  await page.route(/\/rest\/sources$/, async (route) => {
    await expect(page.getByText('This source does not exist.')).toBeVisible();
    await route.continue();
  });
  const listed = page.waitForResponse(/\/rest\/sources$/);
  await page.goto('/source/999');
  await expect(page.getByText('This source does not exist.')).toBeVisible();
  await expect(page.getByRole('tab', { name: 'Popular' })).toHaveCount(0);
  await (await listed).finished();
  await page.waitForTimeout(200);
});

test('a saved password is not shown again, and can be replaced or removed', async ({ page, browser, kani }) => {
  const { id } = await kani.admin.call('POST', '/sources/yaml', {
    content: `${kani.definition('members')}
preferences:
  - { key: account, label: Account, kind: text }
  - { key: password, label: Password, kind: text, secret: true }
`,
  });
  const open = async (view) => {
    await view.goto(`/source/${id}`);
    await view.getByRole('tab', { name: 'Preferences' }).click();
  };
  const saved = () => kani.admin.call('GET', `/sources/${id}/preferences`);
  await open(page);
  const field = page.getByLabel('Password');
  await field.fill('hunter2');
  await field.locator('..').getByRole('button', { name: 'Save' }).click();
  await expect(field).toHaveAttribute('placeholder', 'Saved');
  await expect(field).toHaveValue('');
  const row = field.locator('..');
  for (const part of [page.getByText('Password', { exact: true }), field, row.getByRole('button', { name: 'Remove' }), row.getByRole('button', { name: 'Save' })]) {
    await expect(part).toBeInViewport({ ratio: 1 });
  }
  expect(await saved()).toEqual([{ key: 'password', value: '', saved: true }]);

  const reader = await kani.person('member');
  const context = await browser.newContext({ baseURL: kani.url });
  await context.addCookies(reader.cookies());
  const theirs = await context.newPage();
  await open(theirs);
  await expect(theirs.getByText('Saved', { exact: true })).toBeVisible();
  await expect(theirs.getByRole('textbox')).toHaveCount(0);
  await context.close();

  await page.reload();
  await page.getByRole('tab', { name: 'Preferences' }).click();
  await expect(field).toHaveAttribute('placeholder', 'Saved');
  await field.locator('..').getByRole('button', { name: 'Remove' }).click();
  await expect(field).not.toHaveAttribute('placeholder', 'Saved');
  expect(await saved()).toEqual([{ key: 'password', value: '', saved: false }]);
});

test('a download limit that cannot be used is refused where it was typed', async ({ page, kani }) => {
  const id = await kani.source('limited');
  await page.goto(`/source/${id}`);
  await page.getByRole('tab', { name: 'Settings' }).click();
  const field = page.getByPlaceholder('Global');
  await field.fill('0');
  await field.locator('..').getByRole('button', { name: 'Save' }).click();
  await expect(page.getByText('The download limit must be 1-16').first()).toBeVisible();
});
