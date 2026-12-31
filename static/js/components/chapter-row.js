// @ts-check

import { h } from 'preact';
import { memo } from 'preact/compat';
import { useState, useEffect, useRef } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { cancelDownload, deleteChapter, markChaptersFrom, markChaptersUpTo, setChapterReadStatus } from '../api.js';
import { chapterMark } from '../chapter.js';
import { startDownloads } from '../chapter-downloads.js';
import { canRetryDownload } from '../download-error.js';
import { useChapterProgress } from '../hooks/use-chapter-progress.js';
import { t } from '../i18n.js';
import { iconEllipsisVertical } from '../icons.js';
import { cacheChapter, evictChapter } from '../offline.js';
import { hasPermission } from '../session.js';
import { clearChapterProgress } from '../sse.js';
import { upgradeReasonText } from '../upgrade-reason.js';
import { formatDate } from '../utils.js';
import { ChapterMark } from './chapter-mark.js';
import { Icon } from './icon.js';
import { ContextMenu } from './menu.js';
import { showConfirm } from './modal.js';
import { showApiError, showToast } from './toast.js';

const html = htm.bind(h);

/**
 * @param {{
 *   chapter: import('./virtual-chapter-list.js').VirtualChapter,
 *   readerHref: string,
 *   inLibrary: boolean,
 *   mangaId?: number | null,
 *   selectMode?: boolean,
 *   selected?: boolean,
 *   isCached?: boolean,
 *   kccAvailable?: boolean,
 *   isHere?: boolean,
 *   isKeyboardActive?: boolean,
 *   menuTick?: number,
 *   hasNote?: boolean,
 *   onToggleRead?: (id: number, isRead: boolean) => void,
 *   onMarkUpTo?: (chapterNumber: number, isRead: boolean) => void,
 *   onToggleSelect?: (id: number) => void,
 *   onEnterSelectWithChapter?: (id: number) => void,
 *   onDelete?: (id: number) => void,
 *   onCacheChange?: (id: number, cached: boolean) => void,
 *   onUpgradeApplied?: () => void,
 * }} props
 */
function ChapterRowInner({ chapter, readerHref, inLibrary, mangaId, onAssignVolume, selectMode, selected, isCached, kccAvailable, hasNote, showScanlator, isHere, isKeyboardActive, menuTick, onToggleRead, onMarkUpTo, onToggleSelect, onEnterSelectWithChapter, onDelete, onCacheChange, onUpgradeClick, onUpgradeApplied }) {
  const upgradeCandidate = chapter.upgrade_available?.candidates?.[0] ?? null;
  const upgradeIsReassurance = upgradeCandidate?.kind === 'source_downgraded';

  const progress = useChapterProgress(chapter.id);
  const [isRead, setIsRead] = useState(!!chapter.read);
  const [menuOpen, setMenuOpen] = useState(false);
  const btnRef = useRef(/** @type {HTMLButtonElement|null} */(null));
  const longPressTimer = useRef(/** @type {ReturnType<typeof setTimeout>|null} */ (null));
  // One-shot flag: absorbs the click from pointer-up that fires immediately after the
  // long-press timer calls onEnterSelectWithChapter and the row re-renders in select mode.
  const longPressFiredRef = useRef(false);

  useEffect(() => { setIsRead(!!chapter.read); }, [chapter.read]);

  function _startLongPress(/** @type {PointerEvent} */ e) {
    if (selectMode || !inLibrary || !onEnterSelectWithChapter) return;
    // Only primary pointer (touch or left mouse)
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    longPressTimer.current = setTimeout(() => {
      longPressTimer.current = null;
      longPressFiredRef.current = true;
      // Safety reset: if click never fires (mobile OS cancels after contextmenu), clear flag
      setTimeout(() => { longPressFiredRef.current = false; }, 300);
      onEnterSelectWithChapter(chapter.id);
    }, 400);
  }

  function _cancelLongPress() {
    if (longPressTimer.current != null) {
      clearTimeout(longPressTimer.current);
      longPressTimer.current = null;
    }
  }

  // Open context menu when the listbox keyboard handler signals it
  useEffect(() => { if (menuTick) setMenuOpen(true); }, [menuTick]);


  const mark = chapterMark(chapter, progress);
  const isActive = mark === 'downloading' || mark === 'waiting';
  const downloaded = mark === 'downloaded';
  const isBroken = mark === 'failed' || mark === 'damaged';

  const canDownload = hasPermission('chapter:download');
  const canDelete = hasPermission('chapter:delete');
  const canManage = hasPermission('library:manage');

  async function handleToggleRead() {
    const newRead = !isRead;
    setIsRead(newRead);
    try {
      await setChapterReadStatus([chapter.id], newRead);
      if (onToggleRead) onToggleRead(chapter.id, newRead);
    } catch (err) {
      setIsRead(!newRead);
      showApiError(err);
    }
  }

  async function handleMarkUpTo(markRead) {
    if (!mangaId || chapter.chapter_number == null) return;
    try {
      await (markRead ? markChaptersUpTo : markChaptersFrom)(mangaId, chapter.chapter_number, markRead);
      if (onMarkUpTo) onMarkUpTo(chapter.chapter_number, markRead);
    } catch (err) {
      showApiError(err);
    }
  }

  async function handleDownload() {
    try { await startDownloads([chapter.id]); } catch (err) { showApiError(err); }
  }

  async function handleDelete() {
    const sure = await showConfirm(t('manga.details.bulk.delete.body'), {
      title: t('chapter.delete.confirm', { name: chapter.title }),
      confirmLabel: t('common.delete'),
      danger: true,
    });
    if (!sure) return;
    try {
      await deleteChapter(chapter.id);
      clearChapterProgress(chapter.id);
      onDelete?.(chapter.id);
    } catch (err) { showApiError(err); }
  }

  async function handleCacheToggle() {
    if (isCached) {
      evictChapter(chapter.id);
      onCacheChange?.(chapter.id, false);
    } else {
      cacheChapter(chapter.id);
      onCacheChange?.(chapter.id, true);
    }
  }

  function handleExportDownload(url) {
    const a = document.createElement('a');
    a.href = url;
    a.download = '';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    setMenuOpen(false);
  }

  async function handlePutBack() {
    try {
      await api.putBackChapter(chapter.id);
      showToast(t('chapter.put_back.done'), { type: 'success' });
      onUpgradeApplied?.();
    } catch (err) { showApiError(err); }
  }

  async function handleCancel() {
    try {
      await cancelDownload(chapter.id);
      onDelete?.(chapter.id);
      clearChapterProgress(chapter.id);
    } catch (err) { showApiError(err); }
  }

  /** @type {import('./menu.js').MenuItem[]} */
  const menuItems = inLibrary ? [
    { label: t('chapter.menu.select'), action: () => { if (onEnterSelectWithChapter) onEnterSelectWithChapter(chapter.id); } },
    { divider: true },
    { label: isRead ? t('chapter.menu.mark_unread') : t('chapter.menu.mark_read'), action: handleToggleRead },
    ...(chapter.chapter_number != null ? [
      { label: t('chapter.menu.mark_read_up_to'), action: () => handleMarkUpTo(true) },
      { label: t('chapter.menu.mark_unread_from'), action: () => handleMarkUpTo(false) },
    ] : []),
    ...((canDownload || canDelete) ? [{ divider: /** @type {true} */ (true) }] : []),
    ...(isActive && canDownload ? [{ label: t('chapter.menu.cancel_download'), action: handleCancel }] : []),
    ...(isBroken && canDownload && canRetryDownload(chapter.download_error) ? [{ label: t('chapter.mark.again'), action: handleDownload }] : []),
    ...(mark === 'missing' && canDownload ? [{ label: t('chapter.menu.download'), action: handleDownload }] : []),
    ...(downloaded && canDelete ? [{ label: t('chapter.menu.delete_download'), action: handleDelete, danger: true }] : []),
    ...(!isActive && canManage && chapter.has_earlier_copy ? [{ label: t('chapter.menu.put_back'), action: handlePutBack }] : []),
    ...(downloaded && ('caches' in window) ? [
      { divider: /** @type {true} */ (true) },
      ...(isCached
        ? [{ label: t('chapter.menu.remove_offline'), action: handleCacheToggle }]
        : [{ label: t('chapter.menu.save_offline'), action: handleCacheToggle }]),
    ] : []),
    ...(mangaId ? [
      { divider: /** @type {true} */ (true) },
      { label: t('chapter.menu.assign_volume'), action: () => onAssignVolume?.(chapter) },
    ] : []),
    ...(downloaded ? [
      { divider: /** @type {true} */ (true) },
      { label: t('chapter.menu.download_cbz'), action: () => handleExportDownload(`/rest/chapters/${chapter.id}/cbz`) },
      { label: t('chapter.menu.export_epub'), action: () => handleExportDownload(`/rest/chapters/${chapter.id}/export/epub`) },
      { label: t('chapter.menu.export_epub_kindle'), action: () => handleExportDownload(`/rest/chapters/${chapter.id}/export/epub?profile=kindle-pw`) },
      { label: t('chapter.menu.export_kepub_kobo'), action: () => handleExportDownload(`/rest/chapters/${chapter.id}/export/kepub?profile=kobo-libra`) },
      ...(kccAvailable ? [{ label: t('chapter.menu.export_mobi_kindle'), action: () => handleExportDownload(`/rest/chapters/${chapter.id}/export/kcc?format=MOBI&profile=KPW5&manga=true`) }] : []),
    ] : []),
  ] : [];

  const menuBtn = inLibrary ? html`
    <div class="relative">
      <button
        ref=${btnRef}
        class="btn-icon btn-sm"
        aria-label=${t('chapter.list.more_actions')}
        aria-haspopup="menu"
        aria-expanded=${menuOpen}
        aria-controls=${menuOpen ? `chapter-menu-${chapter.id}` : undefined}
        tabindex="-1"
        onClick=${(e) => { e.preventDefault(); e.stopPropagation(); setMenuOpen(o => !o); }}
      ><${Icon} svg=${iconEllipsisVertical} class="icon-sm" /></button>
      ${menuOpen && html`<${ContextMenu} id=${`chapter-menu-${chapter.id}`} items=${menuItems} trigger=${btnRef} onClose=${() => setMenuOpen(false)} />`}
    </div>
  ` : null;

  const partlyRead = !isRead && Number(chapter.last_page_read) > 0;
  const page = Number(chapter.last_page_read) + 1;
  const pages = Number(chapter.page_count) || 0;
  const facts = [
    chapter.is_new && html`<span class="chapter-row__new">${t('chapter.badge.new')}</span>`,
    isRead && t('chapter.meta.read'),
    partlyRead && html`<span class="chapter-row__page">${pages > 0 ? t('chapter.meta.page_of', { page, pages }) : t('chapter.meta.page', { page })}</span>`,
    chapter.volume != null && t('chapter.meta.volume', { volume: chapter.volume }),
    formatDate(chapter.date_uploaded),
    showScanlator && chapter.scanlator,
    isCached && t('chapter.meta.on_device'),
    chapter.is_orphaned && t('chapter.badge.orphaned'),
    hasNote && t('chapter.meta.note'),
  ].filter(Boolean);
  const words = html`
    <p class="chapter-row__meta">${facts.map((fact, i) => html`${i > 0 && ' · '}${fact}`)}</p>
  `;
  const nameClass = `chapter-row__name${isRead ? ' chapter-row__name--read' : ''}`;
  const rowClass = `chapter-row${isHere ? ' chapter-row--here' : ''}${isKeyboardActive ? ' ring-2 ring-inset ring-accent/60' : ''}`;

  if (selectMode) {
    return html`
      <div
        id=${'chapter-opt-' + chapter.id}
        role="option"
        tabindex="-1"
        aria-selected=${!!selected}
        class=${`${rowClass} cursor-pointer select-none${selected ? ' bg-accent/10' : ''}`}
        onClick=${() => {
          if (longPressFiredRef.current) { longPressFiredRef.current = false; return; }
          onToggleSelect && onToggleSelect(chapter.id);
        }}
      >
        <span class="kani-checkbox pointer-events-none shrink-0" aria-hidden="true">
          <input type="checkbox" checked=${!!selected} tabindex="-1" readOnly />
          <span class="kani-checkbox__box">
            <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2"
              stroke-linecap="round" stroke-linejoin="round"><path d="m2.5 6.5 2.5 2.5 4.5-5.5"/></svg>
          </span>
        </span>
        <div class="chapter-row__text"><span class=${nameClass}>${chapter.title}</span>${words}</div>
      </div>
    `;
  }

  const canOpen = inLibrary && !isActive && (downloaded || canDownload);

  return html`
    <div
      id=${'chapter-opt-' + chapter.id}
      role="option"
      tabindex="-1"
      class=${rowClass}
      style=${menuOpen ? 'z-index: 50' : undefined}
      onPointerDown=${_startLongPress}
      onPointerUp=${_cancelLongPress}
      onPointerCancel=${_cancelLongPress}
      onContextMenu=${(/** @type {MouseEvent} */ e) => {
        _cancelLongPress();
        if (longPressFiredRef.current) e.preventDefault();
      }}
    >
      <div class="chapter-row__text">
        ${canOpen
          ? html`<a class=${`${nameClass} chapter-row__open`} href=${readerHref} tabindex="-1">${chapter.title}</a>`
          : html`<span class=${nameClass}>${chapter.title}</span>`}
        ${words}
      </div>
      <div class="chapter-row__side">
        ${upgradeCandidate && html`
          <button
            type="button"
            class=${`badge-button ${upgradeIsReassurance ? 'bg-success/20 text-success' : 'bg-accent/15 text-accent'}`}
            title=${upgradeReasonText(upgradeCandidate)}
            onClick=${() => onUpgradeClick?.(upgradeCandidate, chapter)}
          >${upgradeIsReassurance ? t('upgrade.badge.downgrade') : t('upgrade.badge')}</button>
        `}
        ${inLibrary && html`<${ChapterMark} chapter=${chapter} name=${chapter.title} />`}
        ${menuBtn}
      </div>
      ${partlyRead && pages > 0 && html`
        <span class="chapter-row__progress" aria-hidden="true"><span style=${{ width: `${Math.min(100, (page / pages) * 100)}%` }} /></span>
      `}
    </div>
  `;
}

export const ChapterRow = memo(ChapterRowInner);
