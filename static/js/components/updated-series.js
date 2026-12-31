// @ts-check
import { h } from 'preact';
import { useRef, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { applyCoverQuality } from '../cover-quality.js';
import { t } from '../i18n.js';
import { iconChevronDown, iconEllipsisVertical } from '../icons.js';
import { navigate } from '../router.js';
import { hasPermission } from '../session.js';
import { formatChapterTitle } from '../chapter.js';
import { startDownloads } from '../chapter-downloads.js';
import { ChapterMark } from './chapter-mark.js';
import { DownloadChapters } from './download-chapters.js';
import { Icon } from './icon.js';
import { ContextMenu } from './menu.js';
import { showApiError, showToast } from './toast.js';

const html = htm.bind(h);

/**
 * @typedef {{ id: number, number: number, title: string | null, volume: number | null, is_read: boolean } & import('../chapter.js').Stored} UpdatedChapter
 * @typedef {{
 *   manga_id: number, name: string, cover_url: string | null,
 *   state: 'new' | 'read' | 'dismissed' | 'earlier', found_at: string, chapters: UpdatedChapter[],
 * }} UpdatedSeries
 */

/** @param {number[]} numbers */
function chapterRange(numbers) {
  if (numbers.length <= 2) return t('updates.group.chapter_one', { n: numbers.join(', ') });
  return t('updates.group.chapter_range', { from: numbers[0], to: numbers[numbers.length - 1] });
}

/** @param {UpdatedSeries} series */
function summary({ state, chapters }) {
  const range = chapterRange(chapters.map((c) => c.number));
  if (state === 'new') return `${t('updates.state.new', { count: chapters.length })} · ${range}`;
  if (state === 'earlier') return range;
  return `${t(state === 'read' ? 'updates.state.read' : 'updates.state.dismissed')} · ${range}`;
}

/** @param {UpdatedSeries} series */
function foundAt({ state, found_at }) {
  const at = new Date(found_at);
  return state === 'new'
    ? at.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
    : at.toLocaleDateString(undefined, { day: 'numeric', month: 'short' });
}

/** @param {{ series: UpdatedSeries, onChange: () => void }} props */
export function UpdatedSeriesRow({ series, onChange }) {
  const { manga_id: id, name, state, chapters } = series;
  const [open, setOpen] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuBtn = useRef(null);
  const isNew = state === 'new';
  const next = chapters.find((c) => !c.is_read) ?? chapters[0];
  const several = isNew && chapters.length > 1;
  const unread = chapters.filter((c) => !c.is_read);
  const listId = `updates-${id}`;

  const change = async (/** @type {() => Promise<any>} */ request) => {
    try {
      await request();
      onChange();
    } catch (e) {
      showApiError(e);
    }
  };
  const missing = chapters.filter((c) => Number(c.download_status) === 0).map((c) => c.id);
  const buttonShown = window.matchMedia('(min-width: 768px)').matches;
  const download = async () => {
    try {
      await startDownloads(missing);
      showToast(t('library.toast.download_queued'), { type: 'success' });
    } catch (e) {
      showApiError(e);
    }
  };
  const items = [
    { label: t('updates.menu.open_series'), action: () => navigate(`/manga/${id}`) },
    ...(!buttonShown && missing.length > 0 && hasPermission('chapter:download')
      ? [{ label: t('updates.action.download_title'), action: download }]
      : []),
    ...(unread.length > 0
      ? [{ label: t('chapter.menu.mark_read'), action: () => change(() => api.setChapterReadStatus(unread.map((c) => c.id), true)) }]
      : []),
    ...(isNew
      ? [{ label: t('updates.menu.dismiss'), action: () => change(() => api.markMangaSeen(id)) }]
      : []),
  ];

  return html`
    <li class="border-b border-border-subtle">
      <div class="relative flex items-center gap-2 md:gap-3 py-2">
        <img
          src=${applyCoverQuality(series.cover_url ?? api.getMangaCoverUrl(id, 'sm'))}
          alt=""
          loading="lazy"
          class=${`w-10 h-15 shrink-0 rounded-sm object-cover bg-surface-2 ${isNew ? '' : 'opacity-60'}`}
        />
        <div class="flex-1 min-w-0 pl-1 md:pl-0">
          <a
            href=${`/reader/${next.id}`}
            aria-label=${`${name}, ${formatChapterTitle(next)}`}
            class=${`block truncate font-medium after:absolute after:inset-0 ${isNew ? 'text-text' : 'text-text-muted'}`}
          >${name}</a>
          ${several ? html`
            <button
              type="button"
              class="relative inline-flex items-center gap-1 max-w-full text-sm text-text-muted hover:text-text before:absolute before:-inset-x-2 before:-inset-y-3"
              aria-expanded=${open}
              aria-controls=${listId}
              onClick=${() => setOpen((o) => !o)}
            >
              <span class="truncate">${summary(series)}</span>
              <span class=${`icon-xs shrink-0 transition-transform ${open ? 'rotate-180' : ''}`}><${Icon} svg=${iconChevronDown} /></span>
            </button>
          ` : html`<span class="block truncate text-sm text-text-muted">${summary(series)}</span>`}
        </div>
        <time class="shrink-0 text-sm text-text-muted" datetime=${series.found_at}>${foundAt(series)}</time>
        <div class="relative hidden md:block shrink-0"><${DownloadChapters} chapters=${chapters} name=${name} /></div>
        <button
          ref=${menuBtn}
          type="button"
          class="relative btn-icon btn-sm shrink-0"
          aria-label=${t('updates.menu.aria', { name })}
          aria-haspopup="menu"
          aria-expanded=${menuOpen}
          onClick=${() => setMenuOpen((o) => !o)}
        ><span class="icon-sm"><${Icon} svg=${iconEllipsisVertical} /></span></button>
        ${menuOpen && html`<${ContextMenu} items=${items} trigger=${menuBtn} onClose=${() => setMenuOpen(false)} />`}
      </div>
      ${several && open && html`
        <ul id=${listId} class="flex flex-col">
          ${chapters.map((c) => html`
            <li key=${c.id} class="relative flex items-center gap-3 min-h-11 pl-13 border-t border-border-subtle">
              <a
                href=${`/reader/${c.id}`}
                class="flex-1 min-w-0 truncate text-sm text-text after:absolute after:inset-0"
              >${formatChapterTitle(c)}</a>
              <div class="relative shrink-0"><${ChapterMark} chapter=${c} name=${`${name}, ${formatChapterTitle(c)}`} /></div>
            </li>
          `)}
        </ul>
      `}
    </li>
  `;
}
