// @ts-check
import test from 'node:test';
import assert from 'node:assert/strict';
import { tapKey, tapZones } from './reader-prefs.js';

const prefs = /** @type {any} */ ({ tapLeft: 'prev', tapCenter: 'menu', tapRight: 'next' });

test('the sides for tapping swap with the reading direction', () => {
  assert.deepEqual(tapZones(prefs, 'ltr'), { left: 'prev', center: 'menu', right: 'next' });
  assert.deepEqual(tapZones(prefs, 'rtl'), { left: 'next', center: 'menu', right: 'prev' });
  assert.deepEqual(tapZones(null, 'rtl'), { left: 'next', center: 'menu', right: 'prev' });
});

test('a side changed in the settings is the side that changes', () => {
  for (const direction of /** @type {const} */ (['ltr', 'rtl'])) {
    const changed = { ...prefs, [tapKey('tapLeft', direction)]: 'none' };
    assert.equal(tapZones(changed, direction).left, 'none');
    assert.equal(tapZones(changed, direction).right, tapZones(prefs, direction).right);
  }
});
