// @ts-check

import { h, render } from 'preact';
import htm from 'htm';
import * as api from '../api.js';
import { hasPermission } from '../session.js';
import { getState, setState, updateState, subscribe } from '../cache.js';
import { isReturning, keepScroll, navigate } from '../router.js';
import { hasNextPage, deferredSkeleton, addPullToRefresh, withBusy } from '../utils.js';
import { getTileSize, setTileSize } from '../tile-size.js';
import { mountIntoModalRoot } from '../components/modal.js';
import { BulkBar } from '../components/bulk-bar.js';
import { LibraryToolbar } from '../components/library/library-toolbar.js';
import { showCategoryAssignModal } from '../components/library/category-assign-modal.js';
import { mountContinueShelf } from '../components/library/continue-shelf.js';
import { getParam, pushState, replaceState } from '../url-params.js';
import {
  ANY_REMOVED_SOURCE, activeFilters, cleared, emptyFilters, filtersFromParams, filtersFromQuery, filtersToParams,
  filtersToQuery, isWholeLibrary,
} from '../library-filters.js';
import { getLibrarySort, setLibrarySort } from '../library-sort.js';

import { renderCategoryTabs } from '../components/tabs.js';
import { openBulkMigrationDialogue } from '../components/bulk-migration-dialogue.js';
import { renderPagination } from '../components/pagination.js';
import { renderMangaGrid, createMangaCard, mangaGridCell, setMangaCardScanning, setMangaCardDownloadProgress } from '../components/manga-card.js';
import { skeletonGridItems } from '../components/skeletons.js';
import { createGridPlace } from '../grid-place.js';
import { startLoading, finishLoading } from '../components/page-loading-bar.js';
import { createErrorState } from '../components/error-state.js';
import { createEmptyState } from '../components/empty-state.js';
import { iconBookOpen, iconRefresh, iconCheck } from '../icons.js';
import { showToast, showApiError } from '../components/toast.js';
import { showContextMenu } from '../components/menu.js';
import { trashSeries } from '../components/trash-series.js';
import { setPageHeader, clearPageHeader } from '../components/app-header.js';
import { t } from '../i18n.js';
import { prefersInfiniteScroll } from '../pagination-mode.js';
const html = htm.bind(h);


let _filters = emptyFilters();
let _sortOrder = '';
/** @type {number|null} */ let _libraryTotal = null;
/** @type {number|null} */ let _matching = null;
let _page = 1;
const PAGE_SIZE = 60;
/** @type {import('../tile-size.js').TileSize} */
let _tileSize = 'md';

/**
 * A search matches titles, alternative titles, descriptions and credited
 * people. Only a match the user cannot see on the card needs saying.
 * @param {{ match_field?: string | null, match_text?: string | null }} m
 * @returns {string | null}
 */
function _matchCaption(m) {
  if (!m.match_field || !m.match_text) return null;
  if (m.match_field === 'author') return t('library.match.author', { name: m.match_text });
  if (m.match_field === 'description') return t('library.match.description', { text: m.match_text });
  return null;
}
/** @type {ReturnType<typeof createGridPlace>|null} */ let _place = null;

/** @returns {HTMLElement|null} */
function _mangaGridEl() {
  return /** @type {HTMLElement|null} */ (_gridEl?.querySelector('.manga-grid') ?? null);
}

function _isInfinite() {
  return prefersInfiniteScroll('kani_library_pagination');
}

/** @type {AbortController|null} */ let _abort = null;
/** @type {(() => void)|null} */   let _removePullToRefresh = null;
/** @type {{ destroy: () => void }|null} */ let _shelfHandle = null;
/** @type {(() => void)|null} */   let _unsubRefresh = null;
/** @type {(() => void)|null} */   let _unsubInvalidation = null;
/** @type {(() => void)|null} */   let _unsubScanning = null;
/** @type {(() => void)|null} */   let _unsubDownloads = null;
/** @type {(() => void)|null} */   let _unsubScanResult = null;
/** True while a scan triggered from this page is in flight. */
let _scanInProgress = false;
let _scanSubmitting = false;
/** @type {(() => void)|null} */   let _paintHeader = null;
/** @type {(() => void)|null} */   let _renderToolbar = null;
/** @type {HTMLElement|null} */    let _toolbarEl = null;
/** @type {HTMLElement|null} */    let _shelfEl = null;
/** @type {(() => void)|null} */   let _unsubScanState = null;
/** @type {(() => void)|null} */   let _destroyPagination = null;
/** @type {(() => void)|null} */   let _destroyTabs = null;
/** @type {Map<number, { id: number, title: string, cover_url: string | null }>} */
const _mangaById = new Map();
/** @type {IntersectionObserver|null} */ let _sentinelObserver = null;

/** @type {HTMLElement|null} */    let _gridEl = null;
/** @type {HTMLElement|null} */    let _paginEl = null;
/** @type {HTMLElement|null} */    let _container = null;
/** @type {(() => void)|null} */   let _cancelInitSkeleton = null;

let _selectMode = false;
/** @type {Set<number>} */ let _selected = new Set();
/** @type {HTMLElement|null} */ let _bulkBarEl = null;
/** @type {(() => void)|null} */ let _closeCtxMenu = null;
/** @type {((e: KeyboardEvent) => void)|null} */ let _escHandler = null;
// Absorbs the click that ends the long-press which entered select mode, however long the card was
// held. The next press clears it.
let _absorbNextCardClick = false;
let _selectModeEnteredAt = 0;
const CONTEXT_MENU_AFTER_LONG_PRESS_GUARD_MS = 500;
/** @type {ReturnType<typeof setTimeout>|null} */ let _lpTimer = null;


/** @param {Partial<import('../library-filters.js').LibraryFilters>} change */
function _changeFilters(change) {
  _filters = { ..._filters, ...change };
  _page = 1;
  _updateUrl(Object.keys(change).join() === 'search');
  _renderToolbar?.();
  _fetchLibrary();
}

/** @param {HTMLElement} container */
export async function init(container) {
  _container = container;
  document.title = t('library.title');
  _tileSize = getTileSize();

  _page = parseInt(getParam('page') ?? '1', 10) || 1;
  _filters = filtersFromParams(getParam);
  _sortOrder = getParam('sort') ?? getLibrarySort();

  const canRefresh = hasPermission('library:refresh');
  const canManage = hasPermission('library:manage');
  const canOpenSettings = hasPermission('settings:view');

  const selectBtn = document.createElement('button');
  selectBtn.type = 'button';
  selectBtn.className = 'btn-secondary btn-sm header-select';
  selectBtn.textContent = t('library.menu.select');
  selectBtn.addEventListener('click', () => { if (_selectMode) _exitSelectMode(); else _enterSelectMode(); });

  const progressEl = document.createElement('span');
  progressEl.className = 'hidden items-center gap-1.5 text-sm text-text-muted whitespace-nowrap';
  progressEl.innerHTML = `<span class="icon-sm shrink-0 animate-spin" aria-hidden="true">${iconRefresh}</span>`
    + '<span class="js-progress-label" role="status"></span><span class="js-progress-share" aria-hidden="true"></span>';

  const _scan = async () => {
    _scanInProgress = true;
    _scanSubmitting = true;
    _paintHeader?.();
    try {
      await api.scanMangaMultiple('all', { categoryId: _filters.category, collectionId: _filters.collection });
    } catch (e) {
      showApiError(e);
      _scanInProgress = false;
    } finally {
      _scanSubmitting = false;
      _paintHeader?.();
    }
  };

  let _headerShown = '';
  _paintHeader = () => {
    const scan = getState('scanState');
    const refresh = getState('refreshState');
    const scanning = scan.type === 'running' || _scanSubmitting;
    const refreshing = refresh.type === 'running';
    const inTab = _filters.category != null || _filters.collection != null;

    const running = scan.type === 'running' ? scan : refreshing ? refresh : null;
    const label = scanning ? t('library.scanning') : refreshing ? t('library.refreshing') : '';
    const share = running && running.total > 0 ? Math.round((running.completed / running.total) * 100) : 0;
    const labelEl = /** @type {HTMLElement} */ (progressEl.querySelector('.js-progress-label'));
    if (labelEl.textContent !== label) labelEl.textContent = label;
    /** @type {HTMLElement} */ (progressEl.querySelector('.js-progress-share')).textContent = share > 0 ? `${share}%` : '';
    progressEl.classList.toggle('hidden', !label);
    progressEl.classList.toggle('inline-flex', !!label);

    const shown = JSON.stringify([scanning, refreshing, inTab, _libraryTotal]);
    if (shown === _headerShown) return;
    _headerShown = shown;
    setPageHeader({
      crumbs: [{ label: t('library.nav.title'), count: _libraryTotal }],
      actions: [progressEl, selectBtn],
      keepInBar: true,
      menu: [
        ...(canRefresh ? [
          { label: inTab ? t('library.scan_tab') : t('library.scan_all'), action: _scan, disabled: scanning },
          { label: t('library.refresh_all'), action: () => { api.startRefreshAll().catch(showApiError); }, disabled: refreshing },
          { divider: /** @type {const} */ (true) },
        ] : []),
        ...(canManage && canOpenSettings ? [
          { label: t('library.bulk.categories'), href: '/settings?section=library' },
          { label: t('settings.section.collections.label'), href: '/settings?section=collections' },
          { label: t('library.menu.duplicates'), href: '/settings?section=manga-management' },
        ] : []),
        ...(canOpenSettings ? [{ label: t('settings.section.trash.label'), href: '/settings?section=trash' }] : []),
      ],
    });
  };
  _paintHeader();

  // Desktop and tablet fill the shell exactly: the tabs, filters and pager
  // hold their place and only the grid moves. Mobile scrolls the document.
  container.classList.add('page-fixed');

  container.innerHTML = `
    <div class="max-w-page mx-auto w-full px-3 sm:px-4 md:px-6 py-4 md:py-6 flex flex-col gap-4 page-body-host page-col">

      <!-- Category tabs (horizontal scroll on mobile) -->
      <div class="js-tabs shrink-0 overflow-x-auto [scrollbar-width:none] [-webkit-overflow-scrolling:touch]"></div>

      <div class="js-toolbar shrink-0 flex flex-col gap-3"></div>

      <!-- The scrolling region. The shelf scrolls with the grid rather than
           pinning: on a 720 px screen a pinned shelf would leave the grid a
           single row deep. -->
      <div class="js-scroll page-body flex flex-col gap-4 min-w-0">
        <!-- Continue Reading shelf (component owns its internals) -->
        <div class="js-shelf"></div>

        <!-- Grid -->
        <div class="js-grid" aria-live="polite" aria-busy="false"><div class="manga-grid"></div></div>
      </div>

      <!-- Pagination -->
      <div class="js-pagination"></div>
    </div>
  `;

  _gridEl          = /** @type {HTMLElement} */ (container.querySelector('.js-grid'));
  _paginEl         = /** @type {HTMLElement} */ (container.querySelector('.js-pagination'));
  _toolbarEl       = /** @type {HTMLElement} */ (container.querySelector('.js-toolbar'));
  _shelfEl         = /** @type {HTMLElement} */ (container.querySelector('.js-shelf'));

  const tabsEl           = /** @type {HTMLElement} */ (container.querySelector('.js-tabs'));

  _gridEl.addEventListener('contextmenu', (e) => {
    const card = /** @type {HTMLElement|null} */ (/** @type {HTMLElement} */ (e.target)?.closest('[data-manga-id]'));
    if (!card) return;
    e.preventDefault();
    const id = parseInt(card.dataset.mangaId ?? '', 10);
    if (isNaN(id)) return;
    // A contextmenu emitted by the completed long-press must not toggle the new selection.
    if (_selectMode) {
      if (Date.now() - _selectModeEnteredAt < CONTEXT_MENU_AFTER_LONG_PRESS_GUARD_MS) return;
      _toggleMangaSelected(id);
      return;
    }
    const titleEl = card.querySelector('.title span');
    const title = titleEl?.textContent ?? '';
    _showMangaContextMenu({ id, title }, e.clientX, e.clientY, card);
  });

  // Long-press to enter select mode (touch / stylus / long right-hold)
  _gridEl.addEventListener('pointerdown', (e) => {
    _absorbNextCardClick = false;
    if (_selectMode) return;
    const card = /** @type {HTMLElement|null} */ (/** @type {HTMLElement} */ (e.target)?.closest('[data-manga-id]'));
    if (!card) return;
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    _lpTimer = setTimeout(() => {
      _lpTimer = null;
      const id = parseInt(card.dataset.mangaId ?? '', 10);
      if (!isNaN(id)) {
        _absorbNextCardClick = true;
        _enterSelectMode();
        _toggleMangaSelected(id);
      }
    }, 400);
  });
  const _cancelLp = () => { if (_lpTimer != null) { clearTimeout(_lpTimer); _lpTimer = null; } };
  _gridEl.addEventListener('pointerup', _cancelLp);
  _gridEl.addEventListener('pointercancel', _cancelLp);
  _gridEl.addEventListener('pointermove', _cancelLp);

  // Escape leaves select mode (only when no dialog/popover is capturing it).
  _escHandler = (e) => {
    if (e.key === 'Escape' && _selectMode) { _exitSelectMode(); }
  };
  document.addEventListener('keydown', _escHandler);

  let options = /** @type {import('../components/library/library-toolbar.js').FilterOptions} */ (
    { tags: [], authors: [], artists: [], sources: [] });
  _renderToolbar = () => {
    if (!_toolbarEl) return;
    render(html`<${LibraryToolbar}
      filters=${_filters}
      options=${options}
      sort=${_sortOrder}
      tileSize=${_tileSize}
      matching=${_matching}
      onFilters=${_changeFilters}
      onSort=${(/** @type {string} */ sort) => {
        _sortOrder = sort;
        setLibrarySort(sort);
        _page = 1;
        _updateUrl(true);
        _renderToolbar?.();
        _fetchLibrary();
      }}
      onTileSize=${(/** @type {import('../tile-size.js').TileSize} */ size) => {
        _tileSize = size;
        setTileSize(size);
        _place?.hold();
        _renderToolbar?.();
      }}
      onApplySaved=${_applySearchQuery}
      getSavedQuery=${_currentFiltersForSavedSearch}
    />`, _toolbarEl);
  };
  _renderToolbar();

  // Show skeleton only if data takes > 150 ms
  _cancelInitSkeleton = deferredSkeleton(() => {
    const grid = _mangaGridEl();
    if (grid) grid.innerHTML = skeletonGridItems(PAGE_SIZE);
  });
  _place = createGridPlace(container, { watch: [_gridEl, _shelfEl], returning: isReturning() });

  const [tags, authors, artists, categories, collectionsRaw, sourcesRaw] = await Promise.allSettled([
    api.getTags(), api.getAuthors(), api.getArtists(), api.getCategories(),
    api.listCollections(), api.getSources({ includeRemoved: true }),
  ]).then(r => r.map(s => s.status === 'fulfilled' ? s.value : []));

  const catList = Array.isArray(categories) ? categories : [];
  const collectionList = Array.isArray(collectionsRaw) ? collectionsRaw : [];

  const tabItems = [
    { id: null, name: t('library.tab.all') },
    ...catList.map(c => ({ id: c.id, name: c.name })),
    ...collectionList.map(c => ({ id: -(c.id), name: `★ ${c.name}` })),
  ];

  function _activeTabId() {
    if (_filters.collection != null) return -(_filters.collection);
    return _filters.category;
  }

  function _onTabSelect(id) {
    _changeFilters({
      category: id !== null && id > 0 ? id : null,
      collection: id !== null && id < 0 ? -id : null,
    });
    tabsHandle.update(_activeTabId());
  }

  const tabsHandle = renderCategoryTabs(tabsEl, {
    tabs: tabItems,
    activeId: _activeTabId(),
    onSelect: _onTabSelect,
  });
  _destroyTabs = tabsHandle.destroy;

  const sourceList = Array.isArray(sourcesRaw) ? sourcesRaw : [];
  const removedSources = sourceList.filter(src => src.status === 'removed');
  const named = (/** @type {any} */ list) => (Array.isArray(list) ? list : []).map(({ id, name }) => ({ id, name }));
  options = {
    tags: named(tags),
    authors: named(authors),
    artists: named(artists),
    sources: [
      ...sourceList.filter(src => src.status !== 'removed').map(src => ({ id: src.id, name: src.name })),
      ...(removedSources.length > 0 ? [{ id: ANY_REMOVED_SOURCE, name: t('library.filter.source.any_removed') }] : []),
      ...removedSources.map(src => ({ id: src.id, name: t('library.filter.source.removed', { name: src.name }) })),
    ],
  };
  _renderToolbar?.();

  _unsubRefresh = subscribe('refreshState', () => _paintHeader?.());
  _unsubScanState = subscribe('scanState', () => _paintHeader?.());
  _paintHeader?.();

  let _lastInvalidation = getState('libraryInvalidation');
  _unsubInvalidation = subscribe('libraryInvalidation', (val) => {
    if (val !== _lastInvalidation) {
      _lastInvalidation = val;
      _fetchLibrary({ reload: true });
    }
  });

  let _prevScanningIds = /** @type {Set<number>} */ (new Set());
  _unsubScanning = subscribe('scanningMangaIds', (/** @type {Set<number>} */ ids) => {
    if (!_gridEl) return;
    for (const id of ids) {
      if (!_prevScanningIds.has(id)) setMangaCardScanning(id, true, _gridEl);
    }
    for (const id of _prevScanningIds) {
      if (!ids.has(id)) setMangaCardScanning(id, false, _gridEl);
    }
    _prevScanningIds = ids;
  });

  _unsubDownloads = subscribe('chaptersProgress', (/** @type {Map<number, import('../cache.js').ChapterProgress>} */ map) => {
    if (!_gridEl) return;
    /** @type {Map<number, { completed: number, total: number }>} */
    const byManga = new Map();
    for (const ch of map.values()) {
      if (ch.status !== 'in_progress') continue;
      const cur = byManga.get(ch.mangaId) ?? { completed: 0, total: 0 };
      byManga.set(ch.mangaId, {
        completed: cur.completed + ch.completedPages,
        total: cur.total + ch.totalPages,
      });
    }
    for (const card of /** @type {NodeListOf<HTMLElement>} */ (_gridEl.querySelectorAll('[data-manga-id]'))) {
      const id = Number(card.dataset.mangaId);
      const prog = byManga.get(id);
      if (prog && prog.total > 0) {
        setMangaCardDownloadProgress(id, Math.round((prog.completed / prog.total) * 100), _gridEl);
      } else {
        setMangaCardDownloadProgress(id, null, _gridEl);
      }
    }
  });

  _unsubScanResult = subscribe('scanResult', (/** @type {{ total: number, failed: number, newChapters: number } | null} */ result) => {
    if (!result || !_scanInProgress) return;
    _scanInProgress = false;

    const parts = [t('library.scan.result', { count: result.total - result.failed })];
    if (result.newChapters > 0) parts.push(t('library.scan.new_chapters', { count: result.newChapters, s: result.newChapters === 1 ? '' : 's' }));
    else parts.push(t('library.scan.no_new_chapters'));
    if (result.failed > 0) parts.push(t('library.scan.failed', { count: result.failed }));
    showToast(parts.join(' — '), {
      type: result.failed > 0 ? 'warn' : 'success',
      action: result.failed > 0 ? { label: t('library.scan.show_problems'), href: '/updates' } : undefined,
    });
  });

  if (_shelfEl) {
    _shelfHandle = mountContinueShelf(_shelfEl, {
      loadItems: () => api.getContinueReadingShelf(12),
    });
  }

  _fetchLibrary({ reload: true });

  // Refreshing has to reset the page: _fetchLibrary appends while _page > 1, so
  // calling it bare re-appends whatever page the list happens to be on.
  _removePullToRefresh = addPullToRefresh(
    document.getElementById('page-content') ?? document.documentElement,
    () => { _page = 1; return _fetchLibrary(); },
    { subject: t('library.crumb') },
  );
}


function _updateUrl(replace = false) {
  _paintHeader?.();
  const params = {
    ...filtersToParams(_filters),
    page: _page > 1 ? _page : null,
    sort: _sortOrder === getLibrarySort() ? null : _sortOrder,
  };
  if (replace) replaceState(params);
  else pushState(params);
}


/** @param {{ reload?: boolean }} [opts] `reload` replaces what is on screen without moving it. */
function _fetchLibrary({ reload = false } = {}) {
  if (!_gridEl || !_paginEl) return;
  const infinite = _isInfinite();
  const isAppend = infinite && _page > 1 && !reload;
  const firstPage = infinite && reload ? 1 : _page;
  const pages = Array.from({ length: _page - firstPage + 1 }, (_, i) => firstPage + i);
  _placePagination(infinite);
  if (_shelfEl) _shelfEl.hidden = !isWholeLibrary(_filters);

  _abort?.abort();
  _abort = new AbortController();
  const { signal } = _abort;

  _sentinelObserver?.disconnect();
  _sentinelObserver = null;
  _destroyPagination?.();
  _destroyPagination = null;
  _paginEl.innerHTML = '';

  if (isAppend) {
    _paginEl.innerHTML = '<div class="h-14 mx-3 my-2 skeleton rounded-lg"></div>';
  } else if (!reload) {
    _gridEl.classList.add('opacity-50', 'pointer-events-none');
  }
  startLoading();

  Promise.all(pages.map((page) => api.getLibrary({
    ...filtersToQuery(_filters),
    page,
    page_size: PAGE_SIZE,
    sort_by: _sortOrder,
  }, signal))).then(results => {
    if (!_gridEl || !_paginEl) return;
    finishLoading();
    _paginEl.innerHTML = '';

    const itemsOf = (/** @type {any} */ r) => Array.isArray(r?.items) ? r.items
      : Array.isArray(r?.manga)                                       ? r.manga
      : Array.isArray(r)                                              ? r
      : [];
    const items = results.flatMap(itemsOf);
    const result = results[results.length - 1];
    _matching = result?.total ?? null;
    _renderToolbar?.();
    if (isWholeLibrary(_filters)) {
      _libraryTotal = _matching;
      _paintHeader?.();
    } else if (reload || _libraryTotal == null) {
      _countLibrary();
    }
    for (const m of items) _mangaById.set(Number(m.id), { id: Number(m.id), title: m.title, cover_url: m.cover_url ?? null });

    if (reload && !infinite && items.length === 0 && _page > 1) {
      _page = 1;
      _updateUrl(true);
      _fetchLibrary();
      return;
    }

    // Clear old content only once new data is ready — prevents blank-flash flicker
    _cancelInitSkeleton?.();
    _cancelInitSkeleton = null;
    if (!isAppend) _gridEl.innerHTML = '';

    if (items.length === 0 && !isAppend) {
      let emptyOpts;
      if (_filters.search || activeFilters(_filters).length > 0) {
        emptyOpts = { icon: iconBookOpen, title: t('library.empty.filters'), action: { label: t('library.empty.filters.action'), onClick: () => _changeFilters({ search: '', ...cleared() }) } };
      } else if (_filters.category != null || _filters.collection != null) {
        emptyOpts = { icon: iconBookOpen, title: _filters.category != null ? t('library.empty.category') : t('library.empty.collection') };
      } else {
        emptyOpts = { icon: iconBookOpen, title: t('library.empty.title'), subtitle: t('library.empty.subtitle'), action: { label: t('library.empty.action'), href: '/sources' } };
      }
      _gridEl.appendChild(createEmptyState(emptyOpts));
    } else if (items.length > 0) {
      if (infinite) {
        _appendMangaCards(_gridEl, items);
      } else {
        renderMangaGrid(_gridEl, {
          items: items.map(m => ({ id: m.id, title: m.title, cover_image_url: m.cover_url ?? null, new_chapter_count: m.new_chapter_count ?? 0, resume: m.resume ?? null, match_field: m.match_field ?? null, match_text: m.match_text ?? null, import_link_status: m.import_link_status ?? null, is_orphaned: m.is_orphaned ?? false })),
          getHref: (m) => `/manga/${m.id}`,
          getCaption: _matchCaption,
          onCardClick: _onCardClick,
          onMenuClick: (m, btn) => {
            const cardEl = /** @type {HTMLElement} */ (btn.closest('[data-manga-id]'));
            if (_selectMode) { _toggleMangaSelected(m.id); return; }
            const rect = btn.getBoundingClientRect();
            _showMangaContextMenu({ id: m.id, title: m.title }, rect.left, rect.bottom + 4, cardEl);
          },
          onResumeClick: _onResumeClick,
        });
      }
    }

    _keepSelectionInView();
    // Remove dim only after new content is in place
    _gridEl.classList.remove('opacity-50', 'pointer-events-none');
    if (reload) {
      if (_place?.hold()) keepScroll();
    } else if (isAppend) {
      _place?.save();
    } else {
      _place?.reset();
    }

    const hasNext = hasNextPage(result, itemsOf(result).length, PAGE_SIZE);
    if (infinite) {
      _setupSentinel(hasNext);
    } else if (_page > 1 || hasNext) {
      const { destroy } = renderPagination(_paginEl, {
        page: _page,
        hasNext,
        total: result?.total_pages ?? undefined,
        onPageChange: (p) => { _page = p; _updateUrl(); _fetchLibrary(); },
      });
      _destroyPagination = destroy;
    }
  }).catch(e => {
    _cancelInitSkeleton?.();
    _cancelInitSkeleton = null;
    if (e?.name === 'AbortError') return;
    if (!_gridEl) return;
    finishLoading();
    _paginEl.innerHTML = '';
    if (!isAppend) {
      _gridEl.classList.remove('opacity-50', 'pointer-events-none');
      _gridEl.innerHTML = '';
      _gridEl.appendChild(createErrorState({
        message: t('library.error.load'),
        onRetry: () => _fetchLibrary(),
      }));
    }
  });
}

function _countLibrary() {
  api.getLibrary({ page: 1, page_size: 1 }).then((all) => {
    _libraryTotal = all?.total ?? null;
    _paintHeader?.();
  }).catch(() => {});
}

/** Appends manga cards to the persistent grid inside `_gridEl`. */
function _appendMangaCards(gridEl, items) {
  let grid = /** @type {HTMLElement|null} */ (gridEl.querySelector('.manga-grid'));
  if (!grid) {
    grid = document.createElement('div');
    grid.className = 'manga-grid';
    gridEl.appendChild(grid);
  }
  for (const m of items) {
    const card = createMangaCard({
      manga: { id: m.id, title: m.title, cover_image_url: m.cover_url ?? null, new_chapter_count: m.new_chapter_count ?? 0, resume: m.resume ?? null, import_link_status: m.import_link_status ?? null, is_orphaned: m.is_orphaned ?? false },
      href: `/manga/${m.id}`,
      onCardClick: _onCardClick,
      onMenuClick: (manga, btn) => {
        const cardEl = /** @type {HTMLElement} */ (btn.closest('[data-manga-id]'));
        if (_selectMode) { _toggleMangaSelected(manga.id); return; }
        const rect = btn.getBoundingClientRect();
        _showMangaContextMenu({ id: manga.id, title: manga.title }, rect.left, rect.bottom + 4, cardEl);
      },
      onResumeClick: _onResumeClick,
    });
    grid.appendChild(mangaGridCell(card, _matchCaption(m)));
  }
}

/** @param {{ resume?: { chapter_id: number } | null }} manga */
function _onResumeClick(manga) {
  if (manga.resume) navigate(`/reader/${manga.resume.chapter_id}`);
}

/**
 * Puts the pagination slot on the right side of the scroll boundary.
 *
 * A pager is chrome and pins below the grid. The infinite-scroll sentinel
 * lives in the same slot, and a pinned sentinel is permanently on screen —
 * the observer would fire, fetch, and fire again until it had loaded every
 * page in the library. In infinite mode the slot goes back inside the
 * scroller, where reaching it means the reader actually reached the end.
 *
 * @param {boolean} infinite
 */
function _placePagination(infinite) {
  if (!_paginEl) return;
  const scroller = _paginEl.closest('.page-col')?.querySelector('.js-scroll');
  const wanted = infinite ? scroller : scroller?.parentElement;
  if (wanted && _paginEl.parentElement !== wanted) wanted.appendChild(_paginEl);
}

/** Sets up (or clears) the IntersectionObserver sentinel for infinite scroll. */
function _setupSentinel(hasNext) {
  _sentinelObserver?.disconnect();
  _sentinelObserver = null;
  if (!_paginEl || !hasNext) return;

  const sentinel = document.createElement('div');
  sentinel.className = 'js-sentinel h-px';
  _paginEl.appendChild(sentinel);

  _sentinelObserver = new IntersectionObserver((entries) => {
    if (entries[0].isIntersecting) {
      _sentinelObserver?.disconnect();
      _sentinelObserver = null;
      _page++;
      _updateUrl(true);
      _fetchLibrary();
    }
  }, { rootMargin: '200px' });
  _sentinelObserver.observe(sentinel);
}


/**
 * Per-card click handler — handles both navigation (normal mode) and selection toggling
 * (select mode). Using per-card callbacks means the click is processed directly on the
 * <a> element, which is completely isolated from the context-menu button's event path,
 * eliminating any ghost-click interaction.
 * @param {{ id: number|string }} manga
 */
function _onCardClick(manga) {
  // Absorb the click that fires on pointer-up after a long-press that entered select mode
  if (_absorbNextCardClick) { _absorbNextCardClick = false; return; }
  if (_selectMode) {
    _toggleMangaSelected(manga.id);
  } else {
    navigate('/manga/' + manga.id);
  }
}

function _enterSelectMode() {
  _selectModeEnteredAt = Date.now();
  _selectMode = true;
  _selected.clear();
  _gridEl?.classList.add('cursor-pointer', 'select-none', 'is-select-mode');
  if (!_bulkBarEl) {
    _bulkBarEl = document.createElement('div');
    document.body.appendChild(_bulkBarEl);
  }
  _renderBulkBar();
}

function _exitSelectMode() {
  _selectMode = false;
  _selected.clear();
  _paintSelection();
  _gridEl?.classList.remove('cursor-pointer', 'select-none', 'is-select-mode');
  if (_bulkBarEl) render(null, _bulkBarEl);
  _bulkBarEl?.remove();
  _bulkBarEl = null;
}

function _paintSelection() {
  for (const card of /** @type {NodeListOf<HTMLElement>} */ (_gridEl?.querySelectorAll('[data-manga-id]') ?? [])) {
    const on = _selected.has(Number(card.dataset.mangaId));
    card.classList.toggle('ring-2', on);
    card.classList.toggle('ring-accent', on);
    card.classList.toggle('rounded-sm', on);
    const mark = card.querySelector('.js-select-overlay');
    if (!on) mark?.remove();
    else if (!mark) {
      const overlay = document.createElement('div');
      overlay.className = 'js-select-overlay manga-card__selected';
      overlay.innerHTML = iconCheck;
      card.querySelector('.relative')?.appendChild(overlay);
    }
  }
}


function _keepSelectionInView() {
  if (!_selectMode) return;
  const shown = new Set([...(_gridEl?.querySelectorAll('[data-manga-id]') ?? [])]
    .map(card => Number(/** @type {HTMLElement} */ (card).dataset.mangaId)));
  for (const id of [..._selected]) if (!shown.has(id)) _selected.delete(id);
  _paintSelection();
  _renderBulkBar();
}

/** @param {number|string} id */
function _toggleMangaSelected(id) {
  const key = Number(id);
  if (!_selected.delete(key)) _selected.add(key);
  _paintSelection();
  _renderBulkBar();
}

function _renderBulkBar() {
  if (!_bulkBarEl) return;

  const _onSelectAll = () => {
    const cards = /** @type {NodeListOf<HTMLElement>} */ (_gridEl?.querySelectorAll('[data-manga-id]') ?? []);
    for (const card of cards) _selected.add(Number(card.dataset.mangaId));
    _paintSelection();
    _renderBulkBar();
  };

  /** @param {(id: number) => Promise<any>} action @param {string} doneKey */
  const _forEachSelected = async (action, doneKey) => {
    let done = 0;
    let error = null;
    for (const id of [..._selected]) {
      try { await action(id); done++; } catch (e) { error = e; }
    }
    if (done > 0) showToast(t(doneKey, { count: done }));
    if (error) showApiError(error);
  };

  const _onDownload = async () => {
    await _forEachSelected((id) => api.downloadAll(id), 'library.bulk.toast.downloaded');
    _exitSelectMode();
  };

  const _onScan = async () => {
    const ids = [..._selected];
    _scanInProgress = true;
    try {
      // withBusy disables all bulk actions for the duration and restores them after.
      await withBusy(/** @type {HTMLElement} */ (_bulkBarEl).querySelectorAll('.js-bulk-action'), () => api.scanMangaMultiple(ids));
      // Card spinners and completion toast driven by SSE events.
      // Exit select mode so the user can see scan progress on cards.
      _exitSelectMode();
    } catch (e) {
      showApiError(e);
      _scanInProgress = false;
      setState('scanningMangaIds', new Set());
    }
  };

  const _onMarkRead = async () => {
    await _forEachSelected((id) => api.markChaptersUpTo(id, 99999, true), 'library.bulk.toast.read');
    _exitSelectMode();
  };

  const _onMarkUnread = async () => {
    await _forEachSelected((id) => api.markChaptersUpTo(id, 99999, false), 'library.bulk.toast.unread');
    _exitSelectMode();
  };

  const _onCategories = () => {
    _showBulkCategoryModal([..._selected]);
  };

  const _onDelete = () => trashSeries(
    [..._selected].map(id => ({ id, title: _mangaById.get(id)?.title ?? String(id) })),
    {
      onTrashed: () => { _exitSelectMode(); return _fetchLibrary({ reload: true }); },
      onRestored: _reloadIfShown,
    },
  );

  const _onMigrate = () => {
    const manga = [..._selected].map(id => _mangaById.get(id) ?? { id, title: String(id), cover_url: null });
    _exitSelectMode();
    openBulkMigrationDialogue({ manga, onMigrated: () => _fetchLibrary({ reload: true }) });
  };

  const hasSelection = _selected.size > 0;
  render(html`<${BulkBar}
    countLabel=${t('library.bulk.selected', { count: _selected.size })}
    helpers=${[{ label: t('library.bulk.select_all'), onClick: _onSelectAll }]}
    actions=${[
      ...(hasPermission('library:manage') ? [{ label: t('library.bulk.categories'), onClick: _onCategories, disabled: !hasSelection }] : []),
      { label: t('library.bulk.mark_read'), onClick: _onMarkRead, disabled: !hasSelection },
      { label: t('library.bulk.mark_unread'), onClick: _onMarkUnread, disabled: !hasSelection },
      ...(hasPermission('chapter:download') ? [{ label: t('library.bulk.download'), title: t('library.bulk.download.title'), onClick: _onDownload, disabled: !hasSelection }] : []),
      ...(hasPermission('library:refresh') ? [{ label: t('library.bulk.scan'), title: t('library.bulk.scan.title'), onClick: _onScan, disabled: !hasSelection }] : []),
      ...(hasPermission('library:manage') ? [{ label: t('library.bulk.migrate'), title: t('library.bulk.migrate.title'), onClick: _onMigrate, disabled: !hasSelection }] : []),
      ...(hasPermission('library:delete') ? [{ label: t('trash.action.move'), short: t('common.remove'), kind: 'danger', onClick: _onDelete, disabled: !hasSelection }] : []),
    ]}
    onCancel=${_exitSelectMode}
  />`, _bulkBarEl);
}

/**
 * @param {{ id: number, title: string }} manga
 * @param {number} x
 * @param {number} y
 * @param {HTMLElement} cardEl
 */
function _showMangaContextMenu(manga, x, y, cardEl) {
  _closeContextMenu();

  /** @type {import('../components/menu.js').MenuItem[]} */
  const items = [
    { label: t('library.menu.select'), action: () => {
      if (!_selectMode) _enterSelectMode();
      if (!_selected.has(Number(manga.id))) _toggleMangaSelected(manga.id);
    }},
    { divider: true },
    ...(hasPermission('chapter:download') ? [{ label: t('library.menu.download_all'), action: async () => {
      try { await api.downloadAll(manga.id); showToast(t('library.toast.download_queued')); }
      catch { showToast(t('library.toast.download_failed')); }
    }}] : []),
    { label: t('library.menu.mark_all_read'), action: async () => {
      try { await api.markChaptersUpTo(manga.id, 99999, true); showToast(t('library.toast.marked_read')); }
      catch { showToast(t('common.error.failed')); }
    }},
    { label: t('library.menu.mark_all_unread'), action: async () => {
      try { await api.markChaptersUpTo(manga.id, 99999, false); showToast(t('library.toast.marked_unread')); }
      catch { showToast(t('common.error.failed')); }
    }},
    ...(hasPermission('library:manage') ? [{ label: t('library.menu.set_categories'), action: () => _showBulkCategoryModal([manga.id]) }] : []),
    ...(hasPermission('library:delete') ? [{ divider: true }, { label: t('trash.action.move'), danger: true, action: () => trashSeries([manga], {
      onTrashed: () => _fetchLibrary({ reload: true }),
      onRestored: _reloadIfShown,
    }) }] : []),
  ];

  _closeCtxMenu = showContextMenu(items, { x, y });
}

function _reloadIfShown() {
  if (_container?.isConnected) return _fetchLibrary({ reload: true });
}

function _closeContextMenu() {
  _closeCtxMenu?.();
  _closeCtxMenu = null;
}

/** @param {number[]} mangaIds */
function _showBulkCategoryModal(mangaIds) {
  showCategoryAssignModal(mangaIds, {
    onApplied: () => {
      _exitSelectMode();
      _fetchLibrary({ reload: true });
    },
  });
}


/** @param {HTMLElement} container */
export function destroy(container) {
  clearPageHeader();
  mountIntoModalRoot(null);
  if (_toolbarEl) render(null, _toolbarEl);
  _toolbarEl = null;
  _shelfEl = null;
  _renderToolbar = null;
  _abort?.abort();
  _abort = null;
  _removePullToRefresh?.();
  _removePullToRefresh = null;
  _shelfHandle?.destroy();
  _shelfHandle = null;
  _unsubRefresh?.();
  _unsubRefresh = null;
  _unsubScanState?.();
  _unsubScanState = null;
  _paintHeader = null;
  _unsubInvalidation?.();
  _unsubInvalidation = null;
  _unsubScanning?.();
  _unsubScanning = null;
  _unsubDownloads?.();
  _unsubDownloads = null;
  _unsubScanResult?.();
  _unsubScanResult = null;
  _destroyPagination?.();
  _destroyPagination = null;
  _sentinelObserver?.disconnect();
  _sentinelObserver = null;
  _destroyTabs?.();
  _destroyTabs = null;
  _mangaById.clear();
  _place?.destroy();
  _place = null;
  _gridEl = null;
  _paginEl = null;
  _container = null;
  _cancelInitSkeleton?.();
  _cancelInitSkeleton = null;
  if (_bulkBarEl) render(null, _bulkBarEl);
  _bulkBarEl?.remove();
  _bulkBarEl = null;
  _closeContextMenu();
  if (_escHandler) { document.removeEventListener('keydown', _escHandler); _escHandler = null; }
  _selectMode = false;
  _selected.clear();
  container.innerHTML = '';
}


/** @param {string} queryJson */
function _applySearchQuery(queryJson) {
  try {
    _changeFilters(filtersFromQuery(JSON.parse(queryJson)));
  } catch (e) {
    showApiError(e);
  }
}

function _currentFiltersForSavedSearch() {
  return filtersToQuery({ ..._filters, collection: null });
}
