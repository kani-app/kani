import { createServer } from 'node:http';
import { deflateSync, crc32 } from 'node:zlib';

const DIGITS = {
  0: ['###', '# #', '# #', '# #', '###'], 1: [' # ', '## ', ' # ', ' # ', '###'],
  2: ['###', '  #', '###', '#  ', '###'], 3: ['###', '  #', '###', '  #', '###'],
  4: ['# #', '# #', '###', '  #', '  #'], 5: ['###', '#  ', '###', '  #', '###'],
  6: ['###', '#  ', '###', '# #', '###'], 7: ['###', '  #', '  #', '  #', '  #'],
  8: ['###', '# #', '###', '# #', '###'], 9: ['###', '# #', '###', '  #', '###'],
  '-': ['   ', '   ', '###', '   ', '   '],
};

const PLACES = ['Lantern', 'Orchard', 'Tidewater', 'Vermilion', 'Clockwork', 'Paperback', 'Midnight', 'Glasshouse', 'Saltmarsh', 'Winter Road',
  'Copper Mill', 'Rooftop', 'Marigold', 'Snowfield', 'Attic', 'Compass', 'Thimble', 'Quarry', 'Riverbank', 'Night Ferry'];
const SHAPES = [
  (p) => `${p} Diaries`, (p) => `Beyond the ${p}`, (p) => `My Neighbour Owns a ${p}`, (p) => `${p}!`,
  (p) => `Knights of ${p}`, (p) => `Who Broke the ${p}?`, (p) => `${p} Cooking Club`, (p) => `Zero ${p} Protocol`,
  (p) => `Reborn as the Third Princess's Accountant in ${p}, I Would Rather Have Stayed at Home`, (p) => `Ghost Train to ${p}`,
];
const TAGS = ['Action', 'Adventure', 'Comedy', 'Drama', 'Fantasy', 'Mystery', 'Romance', 'Slice of Life', 'Sci-Fi', 'Sports'];
const GROUPS = ['Harbour Scans', 'Night Shift', 'Paper Crane'];
const DAY = 86_400_000;

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
}

export function png(width, height, label, [r, g, b]) {
  const row = 1 + width * 3;
  const raw = Buffer.alloc(row * height);
  const cell = Math.floor(width / (label.length * 4 + 3));
  const left = Math.floor((width - (label.length * 4 - 1) * cell) / 2);
  const top = Math.floor((height - 5 * cell) / 2);
  for (let y = 0; y < height; y++) {
    const shade = 1 - (y / height) * 0.45;
    const glyphRow = Math.floor((y - top) / cell);
    for (let x = 0; x < width; x++) {
      const column = Math.floor((x - left) / cell);
      const inside = y >= top && x >= left && glyphRow < 5 && column < label.length * 4 - 1;
      const ink = inside && DIGITS[label[Math.floor(column / 4)]]?.[glyphRow]?.[column % 4] === '#';
      const at = y * row + 1 + x * 3;
      raw[at] = ink ? 250 : r * shade;
      raw[at + 1] = ink ? 250 : g * shade;
      raw[at + 2] = ink ? 250 : b * shade;
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(raw, { level: 1 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

function catalogue() {
  const now = Date.now();
  return Array.from({ length: 200 }, (_, i) => {
    const count = i === 3 ? 320 : 4 + ((i * 7) % 36);
    const title = SHAPES[i % 10](PLACES[((i + Math.floor(i / 10)) % 10) + 10 * Math.floor(i / 100)]);
    return {
      id: `t${i + 1}`,
      n: i + 1,
      title,
      author: i % 9 === 4 ? null : `Author ${1 + (i % 23)}`,
      status: ['ongoing', 'ongoing', 'completed', 'hiatus'][i % 4],
      description: i % 13 === 6 ? null : `${title} follows its hero through ${count} chapters.`,
      tags: [TAGS[i % 10], TAGS[(i * 3 + 1) % 10], TAGS[(i * 7 + 4) % 10]].filter((t, at, all) => all.indexOf(t) === at),
      cover: i % 19 !== 8,
      chapters: Array.from({ length: count }, (_, c) => ({
        number: c + 1,
        group: i === 3 && c % 5 === 0 ? GROUPS[2] : GROUPS[i % 2],
        date: new Date(now - (count - c) * 3 * DAY - i * 3_600_000).toISOString(),
      })),
    };
  });
}

export async function startSite(host, port = 0) {
  const titles = catalogue();
  const state = { down: new Set(), failPages: new Set(), refuse: new Set(), noList: new Set(), blank: new Set(), slow: 0 };
  const find = (id) => titles.find((t) => t.id === id);
  let base = '';

  const listing = (list, params) => {
    const page = Number(params.get('page') ?? 1);
    const size = Number(params.get('size') ?? 20);
    const items = list.slice((page - 1) * size, page * size);
    return { items: items.map((t) => ({ id: t.id, title: t.title, cover: t.cover ? `${base}/cover/${t.n}.png` : null })), more: page * size < list.length };
  };

  const answer = (url) => {
    const parts = url.pathname.split('/').filter(Boolean);
    if (parts[0] === 'cover') {
      const n = Number.parseInt(parts[1], 10);
      return png(300, 450, String(n), [60 + ((n * 53) % 150), 50 + ((n * 97) % 140), 70 + ((n * 31) % 150)]);
    }
    if (parts[0] === 'page') {
      const [n, chapter, page] = parts.slice(1).map((p) => Number.parseInt(p, 10));
      if (state.failPages.has(`${n}-${chapter}`)) return 400;
      return png(800, 1200, `${chapter}-${page}`, [70 + ((n * 41) % 60), 80, 90]);
    }
    if (parts[0] === 'chapter') {
      const [id, chapter] = parts[1].split('-');
      return { pages: Array.from({ length: 5 }, (_, p) => ({ url: `${base}/page/${id.slice(1)}/${chapter}/${p + 1}.png` })) };
    }
    if (state.down.has(parts[0])) return null;
    if (state.refuse.has(parts[0])) return 403;
    if (parts[1] === 'popular') return listing(state.blank.has(parts[0]) ? [] : titles, url.searchParams);
    if (parts[1] === 'search') {
      const q = (url.searchParams.get('q') ?? '').toLowerCase();
      return listing(titles.filter((t) => t.title.toLowerCase().includes(q)), url.searchParams);
    }
    const title = parts[1] === 'title' ? find(parts[2]) : null;
    if (!title) return null;
    if (parts[3] !== 'chapters') return { ...title, cover: title.cover ? `${base}/cover/${title.n}.png` : null, chapters: undefined };
    if (state.noList.has(title.id)) return 500;
    const page = Number(url.searchParams.get('page') ?? 1);
    const size = Number(url.searchParams.get('size') ?? 100);
    const newest = [...title.chapters].reverse();
    return {
      items: newest.slice((page - 1) * size, page * size).map((c) => ({
        id: `${title.id}-${c.upload ?? c.number}`,
        number: c.number,
        title: c.number % 4 === 0 ? `Part ${c.number}` : null,
        volume: Math.ceil(c.number / 8),
        group: c.group,
        date: c.date,
      })),
      more: page * size < newest.length,
    };
  };

  const server = createServer((request, response) => {
    const url = new URL(request.url, base);
    setTimeout(() => {
      const body = answer(url);
      if (body === null) return response.writeHead(404).end();
      if (typeof body === 'number') return response.writeHead(body).end();
      const image = Buffer.isBuffer(body);
      response.writeHead(200, { 'content-type': image ? 'image/png' : 'application/json' });
      return response.end(image ? body : JSON.stringify(body));
    }, state.slow);
  });
  await new Promise((resolve) => server.listen(port, host, resolve));
  base = `http://${host}:${server.address().port}`;

  return {
    base,
    host: `${host}:${server.address().port}`,
    titles,
    state,
    release(id, count = 1) {
      const title = find(id);
      for (let i = 0; i < count; i++) {
        title.chapters.push({ number: title.chapters.length + 1, group: title.chapters.at(-1).group, date: new Date().toISOString() });
      }
      return title.chapters.length;
    },
    close: () => new Promise((resolve) => { server.closeAllConnections(); server.close(resolve); }),
  };
}
