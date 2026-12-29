import { test } from 'node:test';
import assert from 'node:assert/strict';
import { defaultSearchScope } from './search-scope.js';

test('searches favourites once an enabled source is a favourite', () => {
  assert.equal(defaultSearchScope([{ enabled: true }, { enabled: true, favourited: true }]), 'FavouritedOnly');
});

test('searches every source while no enabled source is a favourite', () => {
  assert.equal(defaultSearchScope([]), 'AllEnabled');
  assert.equal(defaultSearchScope([{ enabled: true, favourited: false }]), 'AllEnabled');
  assert.equal(defaultSearchScope([{ enabled: false, favourited: true }]), 'AllEnabled');
});
