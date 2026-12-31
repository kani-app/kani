// @ts-check

import { h } from 'preact';
import { useState, useEffect, useRef, useMemo, useCallback } from 'preact/hooks';
import htm from 'htm';
import { UpgradeCompare } from './upgrade-compare.js';
import { useBusy } from '../hooks/use-busy.js';
import { navigate } from '../router.js';
import * as api from '../api.js';
import { Modal } from './modal.js';
import { BulkBar } from './bulk-bar.js';
import { ChapterRow } from './chapter-row.js';
import { showApiError, showToast } from './toast.js';
import { t } from '../i18n.js';
const html = htm.bind(h);

/**
 * Row height for the windowed layout, from the --chapter-row-h token (56px
 * comfortable, denser in compact mode). Read per mount: `.chapter-row` in CSS
 * consumes the same token, so JS offsets and rendered heights stay in lockstep.
 */
export function readChapterRowHeight() {
  return _readRowH();
}

function _readRowH() {
  const v = parseInt(getComputedStyle(document.documentElement).getPropertyValue('--chapter-row-h'), 10);
  return Number.isFinite(v) && v > 0 ? v : 56;
}
const OVERSCAN = 5;

/**
 * @typedef {{
 *   id: number,
 *   title: string,
 *   chapter_number?: number | null,
 *   source_chapter_id?: string | null,
 *   scanlator?: string | null,
 *   date_uploaded?: string | null,
 *   volume?: number | null,
 *   downloaded: boolean,
 *   download_status?: number,
 *   download_error?: { kind?: string } | null,
 *   last_page_read?: number,
 *   page_count?: number | null,
 *   read?: boolean,
 *   is_orphaned?: boolean,
 * }} VirtualChapter
 */

/**
 * Chapter list with optional windowed rendering and infinite-scroll load-more.
 *
 * When `height` is provided, renders only the rows visible inside a fixed-height
 * scroll container. `onLoadMore` is triggered by the scroll handler when the user
 * approaches the bottom.
 *
 * Without `height`, all rows are rendered in normal document flow and an
 * IntersectionObserver sentinel triggers `onLoadMore` when it enters the viewport.
 *
 * @param {{
 *   chapters: VirtualChapter[],
 *   readerHrefFn: (ch: VirtualChapter) => string,
 *   inLibrary: boolean,
 *   mangaId?: number | null,
 *   height?: number,
 *   hereId?: number | null,
 *   startAt?: number | null,
 *   hiddenAbove?: number,
 *   aboveLabel?: string,
 *   onShowAbove?: () => void,
 *   hasMore?: boolean,
 *   loading?: boolean,
 *   selectMode?: boolean,
 *   selected?: Set<number>,
 *   canDownload?: boolean,
 *   canDelete?: boolean,
 *   onLoadMore?: () => void,
 *   onToggleRead?: (id: number, isRead: boolean) => void,
 *   onMarkUpTo?: (chapterNumber: number, isRead: boolean) => void,
 *   onToggleSelect?: (id: number) => void,
 *   isDownloaded?: (id: number) => boolean,
 *   onSelectAll?: () => void,
 *   onFlipSelection?: () => void,
 *   onSelectUndownloaded?: () => void,
 *   onSelectUnread?: () => void,
 *   onSelectOrphaned?: () => void,
 *   orphanCount?: number,
 *   onBulkRead?: (isRead: boolean) => void,
 *   onBulkDownload?: () => void,
 *   onBulkDelete?: () => void,
 *   onExitSelect?: () => void,
 *   onEnterSelectWithChapter?: (id: number) => void,
 *   onDelete?: (id: number) => void,
 *   cachedChapterIds?: Set<number>,
 *   kccAvailable?: boolean,
 *   onCacheChange?: (id: number, cached: boolean) => void,
 * }} props
 */
/**
 * Assigns a chapter to one of the manga's volumes, or clears the assignment.
 *
 * `assignChapterVolume` had no caller: volumes could be created, renamed,
 * listed and deleted, but nothing could put a chapter in one.
 */
function VolumePicker({ chapter, mangaId, onClose, onAssigned }) {
  const [volumes, setVolumes] = useState(/** @type {any[]|null} */ (null));
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!chapter || !mangaId) return;
    setVolumes(null);
    api.listVolumes(mangaId).then((v) => setVolumes(Array.isArray(v) ? v : [])).catch(() => setVolumes([]));
  }, [chapter, mangaId]);

  if (!chapter) return null;

  const assign = async (/** @type {number|null} */ volumeId) => {
    setBusy(true);
    try {
      await api.assignChapterVolume(mangaId, chapter.id, volumeId);
      showToast(t('chapter.volume.assigned'), { type: 'success' });
      onAssigned?.();
      onClose();
    } catch (e) {
      showApiError(e);
    } finally {
      setBusy(false);
    }
  };

  return html`
    <${Modal} open=${true} title=${t('chapter.menu.assign_volume')} onClose=${onClose}>
      <div class="flex flex-col gap-2 px-1">
        <p class="text-xs text-text-muted">${t('chapter.volume.desc')}</p>
        ${volumes === null
          ? html`<p class="text-sm text-text-muted">${t('common.loading')}</p>`
          : html`
              <button
                type="button"
                class="text-left px-1 py-2 border-b border-border-subtle hover:bg-surface-hover text-sm"
                disabled=${busy}
                onClick=${() => assign(null)}
              >
                ${t('chapter.volume.none')}
              </button>
              ${volumes.length === 0
                ? html`<p class="text-sm text-text-muted pt-2">${t('chapter.volume.empty')}</p>`
                : volumes.map(
                    (v) => html`
                      <button
                        type="button"
                        key=${v.id}
                        class="text-left px-1 py-2 border-b border-border-subtle hover:bg-surface-hover text-sm"
                        disabled=${busy}
                        onClick=${() => assign(v.id)}
                      >
                        ${v.name || t('chapter.volume.numbered', { n: v.volume_num })}
                      </button>
                    `,
                  )}
            `}
      </div>
    <//>
  `;
}

export function VirtualChapterList({ chapters, readerHrefFn, inLibrary, mangaId, height, hereId = null, startAt = null, hiddenAbove = 0, aboveLabel, onShowAbove, hasMore, loading, selectMode, selected, canDownload, canDelete, allSelectedProp, onLoadMore, onToggleRead, onMarkUpTo, onToggleSelect, isDownloaded, onSelectAll, onFlipSelection, onSelectUndownloaded, onSelectUnread, onSelectOrphaned, orphanCount = 0, onBulkRead, onBulkDownload, onBulkDelete, onExitSelect, onEnterSelectWithChapter, onDelete, cachedChapterIds, kccAvailable, onCacheChange, notedChapterIds, onUpgradeApplied }) {
  const [upgrade, setUpgrade] = useState(/** @type {any} */ (null));
  const [volumeFor, setVolumeFor] = useState(/** @type {any} */ (null));
  const openAssignVolume = useCallback((/** @type {any} */ ch) => setVolumeFor(ch), []);
  const openUpgrade = useCallback((/** @type {any} */ candidate, /** @type {any} */ ch) => {
    setUpgrade({ candidate, title: ch.title });
  }, []);

  const [scrollTop, setScrollTop] = useState(0);
  const [activeIndex, setActiveIndex] = useState(0);
  const [focused, setFocused] = useState(false);
  // Separate from `focused`: clicking a row focuses the listbox, and painting a
  // keyboard cursor over the row the user did not click reads as a stuck
  // selection. `aria-activedescendant` still follows real focus.
  const [keyboardCursor, setKeyboardCursor] = useState(false);
  const [menuSignal, setMenuSignal] = useState({ id: /** @type {number|null} */ (null), tick: 0 });
  const [ROW_H] = useState(_readRowH);
  const showScanlator = useMemo(() => {
    const seen = new Set();
    for (const c of chapters) {
      if (c.scanlator) seen.add(c.scanlator);
      if (seen.size > 1) return true;
    }
    return false;
  }, [chapters]);
  const sentinelRef = useRef(/** @type {HTMLDivElement | null} */(null));
  const scrollRef = useRef(/** @type {HTMLDivElement | null} */(null));
  const { busy: bulkBusy, run: runBulk } = useBusy();

  useEffect(() => {
    if (height || !hasMore || !onLoadMore || !sentinelRef.current) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries[0].isIntersecting) {
        observer.disconnect();
        onLoadMore();
      }
    }, { rootMargin: '200px' });
    observer.observe(sentinelRef.current);
    return () => observer.disconnect();
  }, [height, hasMore, onLoadMore, chapters.length]);

  useEffect(() => {
    if (startAt == null) return;
    setActiveIndex(startAt);
    const box = scrollRef.current;
    if (!box) return;
    box.scrollTop = Math.max(0, startAt - 1) * ROW_H;
    setScrollTop(box.scrollTop);
  }, [startAt]);

  // Clamp activeIndex when the list shrinks (e.g. after a delete or reload)
  useEffect(() => {
    if (chapters.length > 0 && activeIndex >= chapters.length) {
      setActiveIndex(chapters.length - 1);
    }
  }, [chapters.length]);

  const visibleCount = height ? Math.ceil(height / ROW_H) : chapters.length;

  /**
   * Moves the cursor to the row the pointer went down on, so the arrow keys
   * carry on from what the user just touched rather than from the top.
   *
   * @param {PointerEvent} e
   */
  const handlePointerDown = useCallback((e) => {
    const target = e.target instanceof Element ? e.target.closest('[id^="chapter-opt-"]') : null;
    if (!target) return;
    const id = Number(target.id.slice('chapter-opt-'.length));
    const index = chapters.findIndex(c => c.id === id);
    if (index >= 0) setActiveIndex(index);
  }, [chapters]);

  /** @param {KeyboardEvent} e */
  function handleListKeyDown(e) {
    if (!chapters.length) return;
    const len = chapters.length;
    let newIndex = activeIndex;

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      newIndex = Math.min(activeIndex + 1, len - 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      newIndex = Math.max(activeIndex - 1, 0);
    } else if (e.key === 'Home') {
      e.preventDefault();
      newIndex = 0;
    } else if (e.key === 'End') {
      e.preventDefault();
      newIndex = len - 1;
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      newIndex = Math.min(activeIndex + visibleCount, len - 1);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      newIndex = Math.max(activeIndex - visibleCount, 0);
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      const ch = chapters[activeIndex];
      if (!ch) return;
      if (selectMode && onToggleSelect) {
        onToggleSelect(ch.id);
      } else {
        const href = readerHrefFn(ch);
        if (href) navigate(href);
      }
      return;
    } else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      e.preventDefault();
      const ch = chapters[activeIndex];
      if (ch) setMenuSignal(s => ({ id: ch.id, tick: s.tick + 1 }));
      return;
    } else {
      return;
    }

    setActiveIndex(newIndex);
    setKeyboardCursor(true);

    if (!height) {
      document.getElementById('chapter-opt-' + chapters[newIndex].id)
        ?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    }
    if (height && scrollRef.current) {
      const top = newIndex * ROW_H;
      const bot = top + ROW_H;
      const st = scrollRef.current.scrollTop;
      let newSt = st;
      if (top < st) newSt = top;
      else if (bot > st + height) newSt = bot - height;
      if (newSt !== st) {
        scrollRef.current.scrollTop = newSt;
        setScrollTop(newSt);
      }
    }
  }

  const skeletonRow = html`<div class="h-14 mx-3 my-1 skeleton rounded-lg" />`;

  const selectedCount = selected ? selected.size : 0;
  const allSelected = allSelectedProp !== undefined
    ? allSelectedProp
    : (selectedCount === chapters.length && chapters.length > 0);

  const selectedDownloadedCount = selected
    ? (isDownloaded ? [...selected].filter(isDownloaded) : chapters.filter(ch => selected.has(ch.id) && ch.downloaded)).length
    : 0;
  const selectedUndownloadedCount = selectedCount - selectedDownloadedCount;

  const statParts = [];
  if (selectedDownloadedCount > 0) statParts.push(t('chapter.bulk.stat_downloaded', { count: selectedDownloadedCount }));
  if (selectedUndownloadedCount > 0) statParts.push(t('chapter.bulk.stat_not_downloaded', { count: selectedUndownloadedCount }));

  const bulkHelpers = [
    { label: allSelected ? t('chapter.bulk.deselect_all') : t('chapter.bulk.select_all'), onClick: () => onSelectAll && onSelectAll() },
    ...(onFlipSelection ? [{ label: t('chapter.bulk.flip'), onClick: () => onFlipSelection() }] : []),
    ...(onSelectUndownloaded ? [{ label: t('chapter.bulk.undownloaded'), onClick: () => onSelectUndownloaded() }] : []),
    ...(onSelectUnread ? [{ label: t('chapter.bulk.unread'), onClick: () => onSelectUnread() }] : []),
    // Kept from a previous source. Offered even at zero so the capability is
    // discoverable, but disabled with a reason rather than silently inert.
    ...(onSelectOrphaned
      ? [{
          label: t('chapter.bulk.orphaned'),
          title: orphanCount > 0
            ? t('chapter.bulk.orphaned.title', { count: orphanCount })
            : t('chapter.bulk.orphaned.none'),
          disabled: orphanCount === 0,
          onClick: () => onSelectOrphaned(),
        }]
      : []),
  ];
  const bulkActions = [
    { label: t('chapter.bulk.mark_read'), onClick: () => onBulkRead && runBulk(() => onBulkRead(true)), disabled: selectedCount === 0 },
    ...(canDownload && onBulkDownload
      ? [{ label: t('chapter.bulk.download'), onClick: () => runBulk(() => onBulkDownload()), disabled: selectedUndownloadedCount === 0 }]
      : []),
    { label: t('chapter.bulk.mark_unread'), onClick: () => onBulkRead && runBulk(() => onBulkRead(false)), disabled: selectedCount === 0 },
    ...(canDelete && onBulkDelete
      ? [{ label: t('common.delete'), kind: /** @type {'danger'} */ ('danger'), onClick: () => runBulk(() => onBulkDelete()), disabled: selectedDownloadedCount === 0 }]
      : []),
  ];

  const bulkBar = selectMode ? html`
    <${BulkBar}
      countLabel=${t('chapter.bulk.selected', { count: selectedCount })}
      statLine=${selectedCount > 0 && statParts.length ? statParts.join(', ') : null}
      helpers=${bulkHelpers}
      actions=${bulkActions}
      busy=${bulkBusy}
      onCancel=${() => onExitSelect && onExitSelect()}
    />
  ` : null;

  const startIdx = height ? Math.max(0, Math.floor(scrollTop / ROW_H) - OVERSCAN) : 0;
  const endIdx = height ? Math.min(chapters.length, startIdx + visibleCount + OVERSCAN * 2) : chapters.length;
  // Only emit aria-activedescendant when the active option's DOM node exists in the current slice
  const activeOptId = chapters[activeIndex] ? 'chapter-opt-' + chapters[activeIndex].id : undefined;
  const activeDescendant = (activeOptId && activeIndex >= startIdx && activeIndex < endIdx) ? activeOptId : undefined;

  const row = (/** @type {any} */ ch, /** @type {number} */ index) => html`
    <${ChapterRow}
      key=${ch.id}
      chapter=${ch}
      readerHref=${readerHrefFn(ch)}
      inLibrary=${inLibrary}
      mangaId=${mangaId}
      selectMode=${!!selectMode}
      selected=${selected ? selected.has(ch.id) : false}
      isHere=${hereId === ch.id}
      isKeyboardActive=${keyboardCursor && index === activeIndex}
      menuTick=${menuSignal.id === ch.id ? menuSignal.tick : 0}
      showScanlator=${showScanlator}
      onToggleRead=${onToggleRead}
      onMarkUpTo=${onMarkUpTo}
      onToggleSelect=${onToggleSelect}
      onEnterSelectWithChapter=${onEnterSelectWithChapter}
      onDelete=${onDelete}
      isCached=${cachedChapterIds ? cachedChapterIds.has(ch.id) : false}
      kccAvailable=${!!kccAvailable}
      onCacheChange=${onCacheChange}
      onUpgradeClick=${openUpgrade}
      onUpgradeApplied=${onUpgradeApplied}
      onAssignVolume=${openAssignVolume}
      hasNote=${notedChapterIds ? notedChapterIds.has(ch.id) : false}
    />
  `;

  const dialogs = html`
    <${VolumePicker}
      chapter=${volumeFor}
      mangaId=${mangaId}
      onClose=${() => setVolumeFor(null)}
      onAssigned=${() => onUpgradeApplied?.()}
    />
    <${UpgradeCompare}
      open=${!!upgrade}
      candidate=${upgrade?.candidate}
      chapterTitle=${upgrade?.title ?? ''}
      onClose=${() => setUpgrade(null)}
      onChanged=${() => onUpgradeApplied?.()}
    />
  `;

  if (!height) {
    return html`
      ${hiddenAbove > 0 && html`
        <button type="button" class="btn-ghost btn-sm w-full mb-2" onClick=${onShowAbove}>${aboveLabel}</button>
      `}
      <div
        class="flex flex-col"
        role="listbox"
        aria-label=${t('chapter.list.label')}
        tabindex="0"
        aria-activedescendant=${focused ? activeDescendant : undefined}
        onKeyDown=${handleListKeyDown}
        onPointerDown=${handlePointerDown}
        onFocus=${(/** @type {FocusEvent} */ e) => {
          setFocused(true);
          const el = /** @type {HTMLElement} */ (e.currentTarget);
          setKeyboardCursor(el.matches?.(':focus-visible') ?? false);
        }}
        onBlur=${() => { setFocused(false); setKeyboardCursor(false); }}
      >
        <div class="flex flex-col">
          ${chapters.slice(hiddenAbove).map((ch, i) => row(ch, hiddenAbove + i))}
          ${loading ? skeletonRow : (hasMore && html`<div ref=${sentinelRef} class="h-px" />`)}
        </div>
        ${bulkBar}
      </div>
      ${dialogs}
    `;
  }

  // Windowed rendering for fixed-height scroll containers
  const totalH = chapters.length * ROW_H;
  const visible = chapters.slice(startIdx, endIdx);

  function handleScroll(e) {
    const el = /** @type {HTMLElement} */ (e.currentTarget);
    setScrollTop(el.scrollTop);
    if (hasMore && onLoadMore && !loading &&
      el.scrollTop + el.clientHeight >= totalH - ROW_H * (OVERSCAN + 3)) {
      onLoadMore();
    }
  }

  return html`
    <div
      class="flex flex-col"
      role="listbox"
      aria-label=${t('chapter.list.label')}
      tabindex="0"
      aria-activedescendant=${focused ? activeDescendant : undefined}
      onKeyDown=${handleListKeyDown}
      onPointerDown=${handlePointerDown}
      onFocus=${(/** @type {FocusEvent} */ e) => {
        setFocused(true);
        const el = /** @type {HTMLElement} */ (e.currentTarget);
        setKeyboardCursor(el.matches?.(':focus-visible') ?? false);
      }}
      onBlur=${() => { setFocused(false); setKeyboardCursor(false); }}
    >
      <div
        ref=${scrollRef}
        class="overflow-y-auto"
        style=${{ height: height + 'px', scrollbarWidth: 'none' }}
        onScroll=${handleScroll}
      >
        <div style=${{ height: totalH + 'px', position: 'relative' }}>
          ${visible.map((ch, i) => html`
            <div
              key=${ch.id}
              style=${{ position: 'absolute', top: (startIdx + i) * ROW_H + 'px', width: '100%' }}
            >
              ${row(ch, startIdx + i)}
            </div>
          `)}
        </div>
        ${loading && html`<div class="px-3 py-2">${skeletonRow}</div>`}
      </div>
      ${bulkBar}
    </div>
    ${dialogs}
  `;
}
