import { Client, PASSWORD, startInstance, until } from './instance.mjs';

const kani = await startInstance({ port: Number(process.env.PORT ?? 18250) });
const finish = (code) => kani.stop().then(() => process.exit(code));
process.once('SIGTERM', () => finish(0));
process.once('SIGINT', () => finish(0));

async function fill({ admin, site, sources, url }) {
  const saved = [];
  for (const title of site.titles.slice(0, 60)) {
    const shelf = title.n % 6 === 0 ? sources.two : sources.one;
    saved.push({ title, id: await admin.add(shelf, title.id) });
  }
  const chapters = new Map();
  for (const { id } of saved) {
    chapters.set(id, await until(`chapters of ${id}`, async () => {
      const ids = await admin.chapters(id);
      return ids.length > 0 && ids;
    }));
  }

  const categories = [];
  for (const [at, name] of ['Reading', 'Favourites', 'On hold'].entries()) {
    categories.push((await admin.call('POST', '/categories', { name, sort_order: at })).id);
  }
  for (const [at, { id }] of saved.entries()) {
    if (at % 2 === 0) await admin.call('PUT', `/manga/${id}/categories`, { category_ids: [categories[at % 3]] });
  }

  for (const [at, { id }] of saved.slice(0, 14).entries()) {
    const ids = chapters.get(id);
    const read = Math.min(1 + at * 2, ids.length - 1);
    await admin.call('PUT', '/chapters/read_status', { chapter_ids: ids.slice(0, read), is_read: true });
    if (at % 3 !== 2) await admin.call('PUT', `/chapter/${ids[read]}/progress`, { page: 2 });
  }

  site.state.failPages.add('2-4');
  for (const { id } of saved.slice(0, 5)) {
    for (const chapter of chapters.get(id).slice(0, 4)) await admin.call('POST', `/chapter/${chapter}/download`);
  }

  for (const at of [1, 4, 7, 9, 20, 33]) {
    site.release(saved[at].title.id, 1 + (at % 3));
    await admin.call('POST', `/manga/${saved[at].id}/scan`);
  }

  await admin.call('POST', '/admin/users', { username: 'reader', email: 'reader@example.test', password: PASSWORD });
  const reader = await new Client(url).login('reader');
  await reader.call('PUT', '/chapters/read_status', { chapter_ids: chapters.get(saved[0].id).slice(0, 3), is_read: true });
}

try {
  await fill(kani);
  console.log(`ready ${kani.url}  users: owner, reader  password: ${PASSWORD}`);
} catch (error) {
  console.error(error);
  await finish(1);
}
