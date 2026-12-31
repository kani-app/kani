// @ts-check
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  ANY_REMOVED_SOURCE, activeFilters, cleared, emptyFilters, filtersFromParams, filtersFromQuery,
  filtersToParams, filtersToQuery, isWholeLibrary,
} from './library-filters.js';

/** @type {import('./library-filters.js').LibraryFilters} */
const EVERYTHING = {
  search: 'tide', status: 'hiatus', readingStatus: 0, tag: 3, author: 4, artist: 5, source: 6,
  hideRead: true, hideCompleted: true, category: 7, collection: 8,
};

/** @param {import('./library-filters.js').LibraryFilters} filters */
const throughTheAddress = (filters) => {
  const params = filtersToParams(filters);
  return filtersFromParams((name) => (params[name] == null ? null : String(params[name])));
};

test('every filter survives the address bar and a saved search', () => {
  for (const filters of [EVERYTHING, emptyFilters(), { ...EVERYTHING, source: ANY_REMOVED_SOURCE }]) {
    assert.deepEqual(throughTheAddress(filters), filters);
    assert.deepEqual(filtersFromQuery(JSON.parse(JSON.stringify(filtersToQuery(filters)))), filters);
  }
});

test('a removed source is asked for by its own name, never as a source number', () => {
  const filters = { ...emptyFilters(), source: ANY_REMOVED_SOURCE };
  assert.deepEqual(filtersToQuery(filters), { orphaned: true });
  assert.equal(filtersToParams(filters).source_id, null);
});

test('an address with nonsense in it filters nothing', () => {
  const typed = /** @type {Record<string, string>} */ ({ status: 'sleeping', tag_id: 'x', source_id: '-4', hide_completed: 'yes' });
  assert.deepEqual(filtersFromParams((name) => typed[name] ?? null), emptyFilters());
});

test('a tab and a search are not filters, but they are not the whole library either', () => {
  assert.equal(activeFilters(EVERYTHING).length, 8);
  assert.deepEqual(activeFilters({ ...emptyFilters(), search: 'tide', category: 7, collection: 8 }), []);
  assert.deepEqual(activeFilters({ ...emptyFilters(), readingStatus: 0 }), ['readingStatus']);

  assert.equal(isWholeLibrary(emptyFilters()), true);
  for (const part of [{ search: 'tide' }, { category: 7 }, { collection: 8 }, { hideRead: true }]) {
    assert.equal(isWholeLibrary({ ...emptyFilters(), ...part }), false, JSON.stringify(part));
  }
});

test('clearing the filters leaves the search and the tab alone', () => {
  assert.deepEqual(
    { ...EVERYTHING, ...cleared() },
    { ...emptyFilters(), search: 'tide', category: 7, collection: 8 },
  );
  assert.deepEqual({ ...EVERYTHING, ...cleared(['tag']) }, { ...EVERYTHING, tag: null });
});
