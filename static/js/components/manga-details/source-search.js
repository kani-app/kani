// @ts-check
import * as api from '../../api.js';

/** @type {Map<string|number, Promise<any[]>>} */
const _sourceFilterDefsCache = new Map();

/**
 * @param {string|number} sid
 * @param {string} name
 * @param {'Author'|'Artist'|'Tag'} semantic
 * @returns {Promise<string>}
 */
export async function buildSourceMetaUrl(sid, name, semantic) {
  if (!_sourceFilterDefsCache.has(sid)) {
    _sourceFilterDefsCache.set(sid, api.getSourceFilters(sid)
      .then(fl => Array.isArray(fl?.filters) ? fl.filters : [])
      .catch(() => []));
  }
  const defs = await _sourceFilterDefsCache.get(sid);
  const match = defs.find(f => f.semantic === semantic);
  if (match) {
    return `/source/${sid}?filter_name=${encodeURIComponent(match.name)}&filter_value=${encodeURIComponent(name)}`;
  }
  return `/source/${sid}?q=${encodeURIComponent(name)}`;
}
