import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { test as base } from '@playwright/test';

import { Client, PASSWORD, startInstance, until } from './instance.mjs';

export { expect } from '@playwright/test';

export const test = base.extend({
  kani: [async ({}, use, { project }) => {
    const kani = await startInstance({ log: join(tmpdir(), `kani-browser-tests-${project.name}.log`) });
    const taken = new Set();
    const add = kani.admin.add.bind(kani.admin);
    kani.admin.add = (source, id) => {
      taken.add(id);
      return add(source, id);
    };
    kani.unusedTitle = () => {
      const title = kani.site.titles.find(({ id }) => !taken.has(id));
      if (!title) throw new Error('Every series of the test site is taken: add more in site.mjs');
      taken.add(title.id);
      return title;
    };
    kani.series = async (source = kani.sources.one) => {
      const title = kani.unusedTitle();
      const id = await kani.admin.add(source, title.id);
      const chapters = await until(`the chapters of ${title.title}`, async () => {
        const ids = await kani.admin.chapters(id);
        return ids.length >= title.chapters.length && ids;
      });
      return { id, title, chapters };
    };
    kani.download = async (...chapters) => {
      for (const id of chapters) await kani.admin.call('POST', `/chapter/${id}/download`);
      for (const id of chapters) {
        await until(`chapter ${id} to download`, () => kani.admin.call('GET', `/chapter/${id}/pages`).catch(() => null));
      }
      await until('the downloads to end', async () => {
        const { jobs } = await kani.admin.call('GET', '/jobs');
        return !jobs.some((job) => job.job_type === 'chapter_download' && ['pending', 'running'].includes(job.status));
      });
    };
    kani.person = async (username) => {
      await kani.admin.call('POST', '/admin/users', { username, email: `${username}@example.test`, password: PASSWORD });
      return new Client(kani.url).login(username);
    };
    await use(kani);
    await kani.stop();
  }, { scope: 'worker', timeout: 60_000 }],

  baseURL: async ({ kani }, use) => use(kani.url),

  page: async ({ page, context, kani }, use) => {
    await context.addCookies(kani.admin.cookies());
    const errors = [];
    page.on('pageerror', (error) => errors.push(error.stack));
    await use(page);
    kani.site.state.slow = 0;
    kani.site.state.failPages.clear();
    kani.site.state.refuse.clear();
    kani.site.state.noList.clear();
    kani.site.state.blank.clear();
    await kani.admin.call('DELETE', '/downloads/active');
    if (errors.length > 0) throw new Error(`the page threw:\n${errors.join('\n')}`);
  },
});
