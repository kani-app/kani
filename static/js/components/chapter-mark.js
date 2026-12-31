// @ts-check
import { h } from 'preact';
import htm from 'htm';
import { chapterMark } from '../chapter.js';
import { startDownloads } from '../chapter-downloads.js';
import { canRetryDownload, downloadErrorText } from '../download-error.js';
import { useBusy } from '../hooks/use-busy.js';
import { useChapterProgress } from '../hooks/use-chapter-progress.js';
import { t } from '../i18n.js';
import { iconCloudCheck, iconDownload, iconWarning } from '../icons.js';
import { hasPermission } from '../session.js';
import { Icon } from './icon.js';
import { showAlert, showConfirm } from './modal.js';
import { ProgressRing } from './progress-ring.js';
import { showApiError } from './toast.js';

const html = htm.bind(h);

/** @param {{ mark: 'downloaded' | 'downloading' | 'waiting', share?: number }} props */
export function MarkSign({ mark, share = 0 }) {
  if (mark === 'waiting') return html`<span class="chapter-mark">${t('chapter.mark.waiting')}</span>`;
  return mark === 'downloaded'
    ? html`<span class="chapter-mark icon-sm" role="img" aria-label=${t('chapter.mark.downloaded')}><${Icon} svg=${iconCloudCheck} /></span>`
    : html`<span class="chapter-mark text-text"><${ProgressRing} share=${share} label=${t('chapter.mark.downloading')} /></span>`;
}

/** @param {{ chapter: import('../chapter.js').Stored & { id: number }, name: string }} props */
export function ChapterMark({ chapter, name }) {
  const progress = useChapterProgress(chapter.id);
  const { busy, run } = useBusy();
  const mark = chapterMark(chapter, progress);
  const start = () => run(() => startDownloads([chapter.id]).catch(showApiError));

  if (mark === 'downloaded' || mark === 'waiting') return html`<${MarkSign} mark=${mark} />`;
  if (mark === 'downloading') {
    return html`<${MarkSign} mark=${mark} share=${progress && progress.totalPages > 0 ? progress.completedPages / progress.totalPages : 0} />`;
  }

  if (mark === 'missing') {
    if (!hasPermission('chapter:download')) return null;
    return html`
      <button type="button" class="btn-icon btn-sm" aria-label=${t('chapter.mark.download', { name })} disabled=${busy} onClick=${start}>
        <span class="icon-sm"><${Icon} svg=${iconDownload} /></span>
      </button>
    `;
  }

  const explain = async () => {
    const reason = downloadErrorText(chapter.download_error);
    if (!hasPermission('chapter:download') || !canRetryDownload(chapter.download_error)) {
      await showAlert(reason, { title: name });
    } else if (await showConfirm(reason, { title: name, confirmLabel: t('chapter.mark.again') })) {
      await start();
    }
  };
  return html`
    <button type="button" class="chapter-mark chapter-mark--bad" disabled=${busy} onClick=${explain}>
      <span class="icon-sm"><${Icon} svg=${iconWarning} /></span>
      ${t(mark === 'damaged' ? 'chapter.mark.damaged' : 'chapter.mark.failed')}
    </button>
  `;
}
