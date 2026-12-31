import test from 'node:test';
import assert from 'node:assert/strict';

import { dayLabel } from './day-label.js';

const at = (...parts) => new Date(...parts).toISOString();

test('a chapter found late yesterday is not from today, however few hours have passed', () => {
  const now = new Date(2026, 2, 1, 1, 0);
  assert.equal(dayLabel(at(2026, 2, 1, 0, 5), now), 'Today');
  assert.equal(dayLabel(at(2026, 1, 28, 23, 50), now), 'Yesterday');
  assert.equal(dayLabel(at(2026, 1, 28, 0, 0), now), 'Yesterday');
  assert.match(dayLabel(at(2026, 1, 27, 23, 50), now), /2026/);
});
