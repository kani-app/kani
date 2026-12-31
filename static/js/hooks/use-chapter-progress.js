// @ts-check
import { useEffect, useState } from 'preact/hooks';
import { getState, subscribe } from '../cache.js';

/**
 * @param {number} id
 * @returns {import('../cache.js').ChapterProgress | null}
 */
export function useChapterProgress(id) {
  const [progress, setProgress] = useState(() => getState('chaptersProgress').get(id) ?? null);
  useEffect(() => {
    const read = () => setProgress(getState('chaptersProgress').get(id) ?? null);
    read();
    return subscribe('chaptersProgress', read);
  }, [id]);
  return progress;
}
