// @ts-check
import * as api from './api.js';
import { getState, updateState } from './cache.js';

/**
 * @param {number[]} ids
 * @returns {Promise<{ done: number, failed: number }>}
 */
export async function startDownloads(ids) {
  const before = getState('chaptersProgress');
  const outcome = ids.length === 1
    ? await api.downloadChapter(ids[0]).then(() => ({ done: 1, failed: 0 }))
    : await api.downloadChapters(ids);
  updateState('chaptersProgress', (/** @type {Map<number, any>} */ now) => {
    const next = new Map(now);
    for (const id of ids) {
      if (now.get(id) !== before.get(id)) continue;
      next.set(id, { id, name: '', mangaId: 0, mangaTitle: '', totalPages: 0, completedPages: 0, status: 'waiting' });
    }
    return next;
  });
  return outcome;
}
