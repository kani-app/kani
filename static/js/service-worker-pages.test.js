import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const SOURCE = readFileSync(new URL('../sw.js', import.meta.url), 'utf8');
const ORIGIN = 'https://kani.test';

function worker(network) {
  const stored = new Map();
  const full = (request) => new URL(request.url ?? request, ORIGIN).href;
  const bare = (url) => url.split('?')[0];
  const cache = {
    match: async (request, { ignoreSearch } = {}) => {
      const url = full(request);
      const key = [...stored.keys()].find((k) => (ignoreSearch ? bare(k) === bare(url) : k === url));
      return key && stored.get(key).clone();
    },
    put: async (request, response) => { stored.set(full(request), response); },
    delete: async (request, { ignoreSearch } = {}) => {
      for (const key of [...stored.keys()]) {
        if (ignoreSearch ? bare(key) === bare(full(request)) : key === full(request)) stored.delete(key);
      }
    },
  };
  const listeners = {};
  const self = {
    location: { origin: ORIGIN },
    addEventListener: (type, fn) => { listeners[type] = fn; },
    clients: { matchAll: async () => [] },
  };
  vm.runInNewContext(SOURCE, {
    self, URL, Response, navigator: {}, console,
    caches: { open: async () => cache },
    fetch: async (request) => network(full(request).slice(ORIGIN.length)),
  });
  const send = (type, event) => {
    let pending;
    listeners[type]({ ...event, respondWith: (p) => { pending = p; }, waitUntil: (p) => { pending = p; } });
    return pending;
  };
  return {
    stored: () => [...stored.keys()].map((url) => url.slice(ORIGIN.length)),
    page: async (path) => (await send('fetch', { request: { method: 'GET', url: ORIGIN + path } })).text(),
    save: (chapterId) => send('message', { data: { type: 'CACHE_CHAPTER', chapterId } }),
  };
}

test('a replaced chapter shows its new pages, and only those are kept', async () => {
  const sw = worker(async (path) => new Response(`from ${path}`));
  assert.equal(await sw.page('/rest/chapter/4/page/0?v=1'), 'from /rest/chapter/4/page/0?v=1');
  assert.equal(await sw.page('/rest/chapter/4/page/0?v=2'), 'from /rest/chapter/4/page/0?v=2');
  assert.deepEqual(sw.stored(), ['/rest/chapter/4/page/0?v=2']);
});

test('without a connection an older copy of the page is better than none', async () => {
  let online = true;
  const sw = worker(async (path) => {
    if (!online) throw new Error('offline');
    return new Response(`from ${path}`);
  });
  await sw.page('/rest/chapter/4/page/0?v=1');
  online = false;
  assert.equal(await sw.page('/rest/chapter/4/page/0?v=2'), 'from /rest/chapter/4/page/0?v=1');
  assert.equal(await sw.page('/rest/chapter/4/page/1?v=2'), 'Offline');
});

test('saving a chapter stores every page of its current version', async () => {
  const sw = worker(async (path) => (path === '/rest/chapter/4/pages'
    ? Response.json({ version: '9', pages: [{ index: 0 }, { index: 1 }] })
    : new Response('page')));
  await sw.save(4);
  assert.deepEqual(sw.stored(), ['/rest/chapter/4/page/0?v=9', '/rest/chapter/4/page/1?v=9']);
});
