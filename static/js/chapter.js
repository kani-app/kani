// @ts-check

/** @typedef {'missing' | 'waiting' | 'downloading' | 'downloaded' | 'failed' | 'damaged'} Mark */
/** @typedef {{ download_status?: number | null, download_error?: { kind?: string } | null }} Stored */

/**
 * @param {number | string} number
 * @param {string} title
 */
function ownTitle(number, title) {
  const trimmed = title.trim();
  const found = /^(?:chapter|ch\.?)?\s*(\d+(?:\.\d+)*)\s*(?:$|[:\-–—.]\s*(.*)$)/i.exec(trimmed);
  return found && Number(found[1]) === Number(number) ? (found[2] ?? '').trim() : trimmed;
}

/**
 * @param {{ number?: number | null, chapter_number?: number | null, title?: string | null, chapter_name?: string | null }} ch
 * @returns {string}
 */
export function formatChapterTitle(ch) {
  const number = ch.number ?? ch.chapter_number ?? '?';
  const title = ownTitle(number, ch.title ?? ch.chapter_name ?? '');
  return title ? `Ch. ${number} · ${title}` : `Ch. ${number}`;
}

/**
 * @param {string | { failed: string } | null | undefined} raw
 * @returns {'in_progress' | 'completed' | 'failed' | 'cancelled'}
 */
export function liveStatus(raw) {
  if (raw === 'in_progress' || raw === 'completed') return raw;
  if (raw === 'failed' || (typeof raw === 'object' && raw && 'failed' in raw)) return 'failed';
  return 'cancelled';
}

/**
 * @param {Stored} chapter
 * @param {{ status?: string } | null} [progress]
 * @returns {Mark}
 */
export function chapterMark(chapter, progress) {
  const live = progress?.status;
  if (live === 'in_progress') return 'downloading';
  if (live === 'waiting') return 'waiting';
  if (live === 'completed' || Number(chapter.download_status) >= 2) return 'downloaded';
  if (live === 'cancelled') return 'missing';
  if (live !== 'failed' && Number(chapter.download_status) === 1) return 'waiting';
  if (chapter.download_error?.kind === 'damaged') return 'damaged';
  return live === 'failed' || chapter.download_error ? 'failed' : 'missing';
}
