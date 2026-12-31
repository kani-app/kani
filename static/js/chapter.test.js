// @ts-check
import test from 'node:test';
import assert from 'node:assert/strict';
import { chapterMark, formatChapterTitle, liveStatus } from './chapter.js';

test('a name never repeats the number', () => {
  for (const [number, title, name] of /** @type {[number, string | null, string][]} */ ([
    [40, 'Salt and paper', 'Ch. 40 · Salt and paper'],
    [40, null, 'Ch. 40'],
    [40, ' ', 'Ch. 40'],
    [40, 'Chapter 40', 'Ch. 40'],
    [40, 'ch. 40: Salt and paper', 'Ch. 40 · Salt and paper'],
    [40, '40. Salt and paper', 'Ch. 40 · Salt and paper'],
    [18.5, 'Chapter 18.5 - Extra', 'Ch. 18.5 · Extra'],
    [100, '100 days', 'Ch. 100 · 100 days'],
    [3, 'Chapter 12', 'Ch. 3 · Chapter 12'],
    [4, 'Chance', 'Ch. 4 · Chance'],
    [1, '潮', 'Ch. 1 · 潮'],
  ])) {
    assert.equal(formatChapterTitle({ number, title }), name);
    assert.equal(formatChapterTitle({ chapter_number: number, chapter_name: title }), name);
  }
});

test('a chapter has one mark, and what happens now counts before what is stored', () => {
  const damaged = { kind: 'damaged' };
  const failed = { kind: 'network' };
  for (const [stored, live, mark] of /** @type {[any, string | null, string][]} */ ([
    [{ download_status: 0 }, null, 'missing'],
    [{ download_status: 1 }, null, 'waiting'],
    [{ download_status: 2 }, null, 'downloaded'],
    [{ download_status: 0, download_error: failed }, null, 'failed'],
    [{ download_status: 0, download_error: damaged }, null, 'damaged'],
    [{ download_status: 1, download_error: damaged }, null, 'waiting'],
    [{ download_status: 0, download_error: failed }, 'waiting', 'waiting'],
    [{ download_status: 2 }, 'in_progress', 'downloading'],
    [{ download_status: 0 }, 'completed', 'downloaded'],
    [{ download_status: 1 }, 'cancelled', 'missing'],
    [{ download_status: 1 }, 'failed', 'failed'],
    [{ download_status: 2 }, 'failed', 'downloaded'],
  ])) {
    assert.equal(chapterMark(stored, live ? { status: live } : null), mark, `${JSON.stringify(stored)} ${live}`);
  }
});

test('a failure the server reports with its reason is still a failure', () => {
  assert.equal(liveStatus({ failed: 'HTTP 400' }), 'failed');
  assert.equal(liveStatus('failed'), 'failed');
  assert.equal(liveStatus('in_progress'), 'in_progress');
  assert.equal(liveStatus('completed'), 'completed');
  assert.equal(liveStatus('cancelled'), 'cancelled');
});
