// @ts-check
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { awaitChapterDownload } from './chapter-download.js';

const refusal = (/** @type {number} */ status) => Object.assign(new Error('refused'), { status });

/** @param {Partial<Parameters<typeof awaitChapterDownload>[0]>} [overrides] */
function start(overrides = {}) {
  /** @type {any} */
  let progress;
  let notify = () => {};
  const shown = /** @type {any[]} */ ([]);
  const cancel = new AbortController();
  const outcome = awaitChapterDownload({
    requestDownload: async () => {},
    isDownloaded: async () => false,
    getProgress: () => progress,
    onProgressChange: (fn) => { notify = fn; return () => { notify = () => {}; }; },
    show: (p) => shown.push(p),
    signal: cancel.signal,
    stallMs: 5,
    ...overrides,
  });
  const report = (/** @type {string} */ status) => {
    progress = { status, totalPages: 4, completedPages: 1 };
    notify();
  };
  return { outcome, report, shown, cancel };
}

const settled = (/** @type {Promise<string>} */ outcome, ms = 60) =>
  Promise.race([outcome, new Promise((r) => { setTimeout(() => r('waiting'), ms); })]);

test('a chapter that is already queued is waited for', async () => {
  const run = start({ requestDownload: async () => { throw refusal(409); } });
  assert.equal(await settled(run.outcome), 'waiting');
  run.report('in_progress');
  assert.equal(run.shown.at(-1).completedPages, 1);
  run.report('completed');
  assert.equal(await run.outcome, 'completed');
});

test('a refused request fails at once', async () => {
  const run = start({ requestDownload: async () => { throw refusal(403); }, stallMs: 60000 });
  assert.equal(await settled(run.outcome), 'failed');
});

test('a download that finished unannounced is noticed', async () => {
  const run = start({ isDownloaded: async () => true });
  assert.equal(await settled(run.outcome), 'completed');
});

test('a download that keeps ending unannounced is restarted once, then reported', async () => {
  let requests = 0;
  const run = start({ requestDownload: async () => { requests++; } });
  assert.equal(await settled(run.outcome), 'failed');
  assert.equal(requests, 3);
});

test('leaving the reader stops the wait', async () => {
  const run = start({ requestDownload: async () => { throw refusal(409); } });
  run.cancel.abort();
  assert.equal(await run.outcome, 'aborted');
  const shown = run.shown.length;
  run.report('in_progress');
  assert.equal(run.shown.length, shown);
});
