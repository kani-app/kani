import { spawn } from 'node:child_process';
import { createWriteStream } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { networkInterfaces, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { startSite } from './site.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, '..');
export const PASSWORD = 'Browser-Tests-1234';

// Kani never lets a source reach loopback, so the site needs a private address it can be granted.
function privateAddress() {
  const found = Object.values(networkInterfaces()).flat()
    .find((a) => a.family === 'IPv4' && /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(a.address));
  if (!found) throw new Error('no private IPv4 address to serve the fake site on');
  return found.address;
}

function freePort() {
  return new Promise((resolve, reject) => {
    const probe = createServer().once('error', reject).listen(0, '127.0.0.1', () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });
}

export async function until(what, check, timeout = 30_000) {
  const deadline = Date.now() + timeout;
  for (;;) {
    const value = await check();
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await new Promise((resolve) => setTimeout(resolve, 150));
  }
}

export class Client {
  constructor(url) {
    this.url = url;
    this.jar = new Map();
  }

  async call(method, path, body) {
    const response = await fetch(`${this.url}/rest${path}`, {
      method,
      headers: {
        ...(body !== undefined && { 'content-type': 'application/json' }),
        cookie: [...this.jar].map(([k, v]) => `${k}=${v}`).join('; '),
        'x-csrf-token': decodeURIComponent(this.jar.get('kani_csrf') ?? ''),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    for (const line of response.headers.getSetCookie()) {
      const [pair] = line.split(';');
      const at = pair.indexOf('=');
      this.jar.set(pair.slice(0, at), pair.slice(at + 1));
    }
    const text = await response.text();
    if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${text.slice(0, 300)}`);
    try { return JSON.parse(text); } catch { return text; }
  }

  async login(username, password = PASSWORD) {
    await this.call('POST', '/auth/login', { username, password });
    return this;
  }

  cookies() {
    return [...this.jar].map(([name, value]) => ({ name, value, url: this.url }));
  }

  async chapters(mangaId) {
    const { ids } = await this.call('GET', `/manga/${mangaId}/chapter_ids?sort_order=chapter_asc`);
    return ids;
  }

  async add(sourceId, titleId) {
    return (await this.call('POST', `/sources/${sourceId}/save/${titleId}?force=true`)).db_id;
  }
}

export async function startInstance({ port, log = join(tmpdir(), 'kani-browser-tests.log') } = {}) {
  const dir = await mkdtemp(join(tmpdir(), 'kani-browser-'));
  await mkdir(join(dir, 'data'));
  await mkdir(join(dir, 'library'));
  const site = await startSite(privateAddress());
  const url = `http://127.0.0.1:${port ?? await freePort()}`;

  const env = Object.fromEntries(Object.entries(process.env)
    .filter(([name]) => !name.startsWith('KANI_') && name !== 'DATABASE_URL'));
  const server = spawn(process.env.KANI_BIN ?? join(ROOT, 'target/debug/kani-web'), [], {
    cwd: dir,
    env: {
      ...env,
      KANI_BIND: url.slice('http://'.length),
      KANI_DATA_DIR: join(dir, 'data'),
      KANI_LIBRARY_DIR: join(dir, 'library'),
      KANI_STATIC_DIR: join(ROOT, 'static'),
      KANI_API_RATE_PER_SECOND: '1000',
      KANI_API_BURST_SIZE: '5000',
      KANI_PROXY_RATE_PER_SECOND: '1000',
      KANI_PROXY_BURST_SIZE: '5000',
    },
  });
  const output = createWriteStream(log);
  server.stdout.pipe(output);
  server.stderr.pipe(output);
  let exited = null;
  server.once('exit', (code) => { exited = code ?? 'signal'; });

  const stop = async () => {
    if (exited === null) {
      server.kill();
      await until('Kani to stop', () => exited !== null);
    }
    await site.close();
    await rm(dir, { recursive: true, force: true });
  };

  try {
    await until('Kani to answer', async () => {
      if (exited !== null) throw new Error(`Kani exited with ${exited}; see ${log}`);
      return fetch(`${url}/rest/auth/setup-state`).then((r) => r.ok, () => false);
    });
    const admin = new Client(url);
    await admin.call('POST', '/auth/setup', { username: 'owner', email: 'owner@example.test', password: PASSWORD });
    await admin.login('owner');
    await admin.call('POST', '/system/first-run-complete');

    const template = await readFile(join(HERE, 'source.yaml'), 'utf8');
    const definition = (shelf, name = `Shelf ${shelf}`) => template.replaceAll('__ID__', `shelf-${shelf}`)
      .replaceAll('__NAME__', name).replaceAll('__SHELF__', shelf).replaceAll('__BASE__', site.base);
    const grant = (id) => admin.call('PUT', `/sources/${id}/local-hosts`, { hosts: [site.host] });
    const source = async (shelf, name) => {
      const { id } = await admin.call('POST', '/sources/yaml', { content: definition(shelf, name) });
      await grant(id);
      return id;
    };
    const sources = { one: await source('one', 'Shelf One'), two: await source('two', 'Shelf Two') };
    return { url, site, admin, sources, definition, grant, source, dir, stop };
  } catch (error) {
    await stop();
    throw error;
  }
}
