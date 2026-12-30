// @ts-check

/**
 * @param {Array<{ enabled: boolean, favourited?: boolean }>} sources
 * @returns {'FavouritedOnly'|'AllEnabled'}
 */
export function defaultSearchScope(sources) {
  return sources.some(s => s.enabled && s.favourited) ? 'FavouritedOnly' : 'AllEnabled';
}
