// @ts-check

import { MANGA_STATUSES } from './manga-status.js';

export const ANY_REMOVED_SOURCE = -1;

/**
 * @typedef {{
 *   search: string,
 *   status: string | null,
 *   readingStatus: number | null,
 *   tag: number | null,
 *   author: number | null,
 *   artist: number | null,
 *   source: number | null,
 *   hideRead: boolean,
 *   hideCompleted: boolean,
 *   category: number | null,
 *   collection: number | null,
 * }} LibraryFilters
 * @typedef {'status'|'readingStatus'|'tag'|'author'|'artist'|'source'|'hideRead'|'hideCompleted'} FilterName
 * @typedef {{ empty: any, fromParam: (raw: string) => any, toQuery: (value: any) => any, fromQuery: (value: any) => any }} Kind
 */

const same = (/** @type {any} */ value) => value;

/** @type {Kind} */
const TEXT = { empty: '', fromParam: same, toQuery: same, fromQuery: String };

/** @type {Kind} */
const ID = {
  empty: null,
  fromParam: (raw) => (/^\d+$/.test(raw) ? Number(raw) : null),
  toQuery: same,
  fromQuery: same,
};

/** @type {Kind} */
const FLAG = { empty: false, fromParam: (raw) => raw === '1', toQuery: same, fromQuery: Boolean };

/** @type {Kind} */
const STATUS = {
  empty: null,
  fromParam: (raw) => (MANGA_STATUSES.includes(raw) ? raw : null),
  toQuery: (value) => MANGA_STATUSES.indexOf(value),
  fromQuery: (value) => MANGA_STATUSES[value] ?? null,
};

/** @type {Array<{ name: keyof LibraryFilters, param: string, query: string, kind: Kind }>} */
const FIELDS = [
  { name: 'search', param: 'search', query: 'search', kind: TEXT },
  { name: 'status', param: 'status', query: 'status_filter', kind: STATUS },
  { name: 'readingStatus', param: 'reading_status', query: 'reading_status_filter', kind: ID },
  { name: 'tag', param: 'tag_id', query: 'tag_filter', kind: ID },
  { name: 'author', param: 'author_id', query: 'author_filter', kind: ID },
  { name: 'artist', param: 'artist_id', query: 'artist_filter', kind: ID },
  { name: 'source', param: 'source_id', query: 'source_id', kind: ID },
  { name: 'hideRead', param: 'hide_no_unread', query: 'hide_no_unread', kind: FLAG },
  { name: 'hideCompleted', param: 'hide_completed', query: 'hide_completed_status', kind: FLAG },
  { name: 'category', param: 'cat_id', query: 'category_filter', kind: ID },
  { name: 'collection', param: 'collection_id', query: 'collection_id', kind: ID },
];

/** @type {FilterName[]} */
const NARROWING = ['status', 'readingStatus', 'tag', 'author', 'artist', 'source', 'hideRead', 'hideCompleted'];

/** @returns {LibraryFilters} */
export function emptyFilters() {
  return /** @type {LibraryFilters} */ (Object.fromEntries(FIELDS.map(({ name, kind }) => [name, kind.empty])));
}

/**
 * @param {(name: string) => string | null} getParam
 * @returns {LibraryFilters}
 */
export function filtersFromParams(getParam) {
  const filters = /** @type {any} */ (emptyFilters());
  for (const { name, param, kind } of FIELDS) {
    const raw = getParam(param);
    if (raw) filters[name] = kind.fromParam(raw);
  }
  if (getParam('orphaned') === '1') filters.source = ANY_REMOVED_SOURCE;
  return filters;
}

/**
 * @param {LibraryFilters} filters
 * @returns {Record<string, string | number | null>}
 */
export function filtersToParams(filters) {
  const params = /** @type {Record<string, any>} */ ({ orphaned: null });
  for (const { name, param, kind } of FIELDS) {
    const value = filters[name];
    params[param] = value === kind.empty ? null : value === true ? '1' : value;
  }
  if (filters.source === ANY_REMOVED_SOURCE) Object.assign(params, { source_id: null, orphaned: '1' });
  return params;
}

/**
 * @param {LibraryFilters} filters
 * @returns {Record<string, any>}
 */
export function filtersToQuery(filters) {
  const query = /** @type {Record<string, any>} */ ({});
  for (const { name, query: key, kind } of FIELDS) {
    if (filters[name] !== kind.empty) query[key] = kind.toQuery(filters[name]);
  }
  if (filters.source === ANY_REMOVED_SOURCE) {
    delete query.source_id;
    query.orphaned = true;
  }
  return query;
}

/**
 * @param {Record<string, any>} query
 * @returns {LibraryFilters}
 */
export function filtersFromQuery(query) {
  const filters = /** @type {any} */ (emptyFilters());
  for (const { name, query: key, kind } of FIELDS) {
    if (query[key] != null) filters[name] = kind.fromQuery(query[key]);
  }
  if (query.orphaned) filters.source = ANY_REMOVED_SOURCE;
  return filters;
}

/**
 * @param {LibraryFilters} filters
 * @returns {FilterName[]}
 */
export function activeFilters(filters) {
  const empty = emptyFilters();
  return NARROWING.filter((name) => filters[name] !== empty[name]);
}

/**
 * @param {FilterName[]} [names]
 * @returns {Partial<LibraryFilters>}
 */
export function cleared(names = NARROWING) {
  const empty = emptyFilters();
  return Object.fromEntries(names.map((name) => [name, empty[name]]));
}

/**
 * @param {LibraryFilters} filters
 * @returns {boolean}
 */
export function isWholeLibrary(filters) {
  return !filters.search && filters.category == null && filters.collection == null
    && activeFilters(filters).length === 0;
}
