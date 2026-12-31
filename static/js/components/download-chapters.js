// @ts-check
import { h } from 'preact';
import htm from 'htm';
import { chapterMark } from '../chapter.js';
import { startDownloads } from '../chapter-downloads.js';
import { useBusy } from '../hooks/use-busy.js';
import { useCache } from '../hooks/use-cache.js';
import { t } from '../i18n.js';
import { iconDownload } from '../icons.js';
import { hasPermission } from '../session.js';
import { ChapterMark, MarkSign } from './chapter-mark.js';
import { Icon } from './icon.js';
import { showApiError } from './toast.js';

const html = htm.bind(h);

/** @param {{ chapters: Array<import('../chapter.js').Stored & { id: number }>, name: string }} props */
export function DownloadChapters({ chapters, name }) {
  const progress = useCache('chaptersProgress');
  const { busy, run } = useBusy();
  const marks = chapters.map((c) => chapterMark(c, progress.get(c.id)));

  if (chapters.length === 1 && marks[0] !== 'missing') return html`<${ChapterMark} chapter=${chapters[0]} name=${name} />`;
  const left = chapters.filter((_, i) => ['missing', 'failed', 'damaged'].includes(marks[i]));
  if (left.length === 0) {
    const active = ['downloading', 'waiting', 'downloaded'].find((mark) => marks.includes(/** @type {any} */ (mark)));
    return html`<${MarkSign} mark=${active} />`;
  }
  if (!hasPermission('chapter:download')) return null;

  return html`
    <button
      type="button"
      class="btn-secondary btn-sm flex items-center gap-2"
      aria-label=${t('updates.action.download', { title: name })}
      disabled=${busy}
      onClick=${() => run(() => startDownloads(left.map((c) => c.id)).catch(showApiError))}
    >
      <span class="icon-sm shrink-0"><${Icon} svg=${iconDownload} /></span>
      <span>${t('updates.action.download_title')}</span>
    </button>
  `;
}
