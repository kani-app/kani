// @ts-check
import { h } from 'preact';
import { useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { hasPermission } from '../session.js';
import { t } from '../i18n.js';
import { useBusy } from '../hooks/use-busy.js';
import { useCache } from '../hooks/use-cache.js';
import { iconCloudCheck, iconDownload, iconSpinner } from '../icons.js';
import { Icon } from './icon.js';
import { showApiError } from './toast.js';

const html = htm.bind(h);
const ENDED = new Set(['completed', 'failed', 'cancelled']);

/**
 * @param {{
 *   chapters: { id: number, is_downloaded: boolean }[],
 *   name: string,
 *   compact?: boolean,
 * }} props
 */
export function DownloadChapters({ chapters, name, compact = false }) {
  const progress = useCache('chaptersProgress');
  const { busy, run } = useBusy();
  const [asked, setAsked] = useState(/** @type {Map<number, any>} */ (new Map()));

  const left = chapters.filter((c) => !c.is_downloaded && progress.get(c.id)?.status !== 'completed');
  if (left.length === 0) {
    return html`<span
      role="img"
      aria-label=${t('updates.downloaded', { name })}
      class=${`inline-flex items-center justify-center text-text-muted ${compact ? 'w-9' : 'h-9 px-3'}`}
    ><span class="icon-sm"><${Icon} svg=${iconCloudCheck} /></span></span>`;
  }
  if (!hasPermission('chapter:download')) return null;

  const waiting = (/** @type {number} */ id) => {
    const now = progress.get(id);
    if (now && !ENDED.has(now.status)) return true;
    return asked.has(id) && asked.get(id) === now;
  };
  const working = busy || left.every((c) => waiting(c.id));
  const start = () => run(async () => {
    const ids = left.filter((c) => !waiting(c.id)).map((c) => c.id);
    try {
      await (ids.length === 1 ? api.downloadChapter(ids[0]) : api.downloadChapters(ids));
      setAsked((before) => new Map([...before, ...ids.map((id) => /** @type {[number, any]} */ ([id, progress.get(id)]))]));
    } catch (e) {
      showApiError(e);
    }
  });

  return html`
    <button
      type="button"
      class=${compact ? 'btn-icon btn-sm' : 'btn-secondary btn-sm flex items-center gap-2'}
      aria-label=${t('updates.action.download', { title: name })}
      disabled=${working}
      onClick=${start}
    >
      <span class="icon-sm shrink-0"><${Icon} svg=${working ? iconSpinner : iconDownload} /></span>
      ${!compact && html`<span>${t('updates.action.download_title')}</span>`}
    </button>
  `;
}
