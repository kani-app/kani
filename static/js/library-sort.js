// @ts-check

import { getLocal, setLocal } from './utils.js';

const KEY = 'kani_library_sort';

/** @returns {string} */
export function getLibrarySort() {
  return getLocal(KEY) || 'updated_desc';
}

/** @param {string} sort */
export function setLibrarySort(sort) {
  setLocal(KEY, sort);
}
