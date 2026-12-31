// @ts-check
// Reader page — full-screen chapter reader with page-by-page and scroll modes.

import * as api from '../api.js';
import { navigate } from '../router.js';
import { formatChapterTitle } from '../chapter.js';
import { getLocal, getLocalJson, setLocalJson } from '../utils.js';
import { t } from '../i18n.js';
import { getState, subscribe } from '../cache.js';
import { clearChapterProgress } from '../sse.js';
import { registerShortcuts, getShortcuts, setF1Override } from '../shortcuts.js';
import { loadReaderPrefs, setReaderPref, cancelReaderPrefsSync, tapKey } from '../reader-prefs.js';
import { canRetryDownload, downloadErrorText } from '../download-error.js';
import { hasPermission } from '../session.js';
import { createReaderEngine } from './reader/engine.js';
import { awaitChapterDownload } from './reader/chapter-download.js';
import { createSlideshow } from './reader/slideshow.js';
import { createChromeVisibility } from './reader/chrome-visibility.js';
import { createMiniStrip } from '../components/reader/mini-strip.js';
import { createDownloadOverlay } from '../components/reader/download-overlay.js';
import { createTopBar, createBottomBar, createSidePanelHeader, createChapterNav } from '../components/reader/chrome.js';
import { signal, effect } from '@preact/signals';
import { h, render } from 'preact';
import { ReaderSettingsModal } from '../components/reader/settings-modal.js';
import { SegmentedRow } from '../components/reader/settings-controls.js';
import { mountPanelData } from './reader/panel-data.js';
import { ActionBtn, ToggleRow } from '../components/reader/settings-controls.js';
import {
  iconReaderScroll, iconReaderPaged, iconReaderWebtoon, iconReaderContinuous,
  iconFitBoth, iconFitWidth, iconFitHeight, iconArrowLeftLine, iconArrowRightLine,
} from '../icons.js';

/** @type {(() => void) | null} */
let _destroyFn = null;

/** @param {HTMLElement} container @param {{ id?: string }} params */
export async function init(container, { id }) {
  const chapterId = Number(id);
  document.title = t('reader.title');

  /** @type {Array<() => void>} */
  const _cleanup = [];

  document.body.classList.add('overflow-hidden');

  container.innerHTML = `
    <div id="reader-root" class="fixed inset-0 z-40 flex flex-col select-none overflow-hidden" style="background-color:#000"><!-- audit-ignore: reader bg is its own black/white/sepia system -->

      <div id="reader-top" data-theme="reader"
        class="reader-bar absolute top-0 inset-x-0 flex items-center gap-2 px-2 min-h-14 bg-surface text-text border-b border-border-subtle transition-transform duration-150"
        style="padding-top: env(safe-area-inset-top, 0px)"></div>

      <!-- Page canvas: flex-col so pagesEl can use flex-1; isolation:isolate so
           tint blend modes blend within the canvas group, not against the root. -->
      <div id="reader-canvas" data-theme="reader" class="text-text flex-1 flex flex-col min-h-0 relative" style="isolation:isolate">
        <!-- Page viewer -->
        <div id="reader-pages"
          class="flex-1 overflow-y-auto overflow-x-hidden flex flex-col items-center"
          style="overscroll-behavior: none"
          tabindex="0" aria-label="${t('reader.aria.chapter_pages')}" aria-live="polite">
          <div class="flex items-center justify-center min-h-full w-full">
            <p class="text-text-muted text-sm">${t('common.loading')}</p>
          </div>
        </div>

        <!-- Page tint overlay: sibling of pagesEl inside the isolated canvas so it
             isn't destroyed by pagesEl.innerHTML = ''. The isolation:isolate on the
             canvas wrapper confines blend modes to the canvas group. -->
        <div id="reader-tint" class="absolute inset-0 pointer-events-none" style="z-index:1;display:none"></div>

        <div id="reader-dl-overlay" class="hidden absolute inset-0 overflow-y-auto bg-bg" style="z-index:3"></div>
      </div>

      <!-- Page-number overlay badge: shown when pageOverlay pref is enabled. -->
      <div id="reader-page-num" class="absolute bottom-20 right-3 pointer-events-none select-none" style="z-index:2;display:none">
        <span class="text-xs font-medium tabular-nums rounded-md px-2 py-1 bg-black/70 text-white backdrop-blur-sm ring-1 ring-white/15"></span><!-- audit-ignore: page-number badge over arbitrary page content -->
      </div>

      <div id="reader-mini-strip"
        class="absolute bottom-0 inset-x-0 z-20 h-1.5 flex gap-px pointer-events-none"></div>

      <!-- Page-count strip mode (miniStrip = 'pagecount'): small centred counter. -->
      <div id="reader-mini-count" class="absolute bottom-1 inset-x-0 z-20 flex justify-center pointer-events-none select-none" style="display:none">
        <span class="text-[11px] leading-tight tabular-nums rounded px-1.5 bg-black/55 text-white/85 backdrop-blur-sm"></span><!-- audit-ignore: counter chip over arbitrary page content -->
      </div>

      <div id="reader-bottom" data-theme="reader"
        class="reader-bar absolute bottom-0 inset-x-0 flex items-center gap-2 px-2 min-h-14 bg-surface text-text border-t border-border-subtle transition-transform duration-150"
        style="padding-bottom: env(safe-area-inset-bottom, 0px)"></div>

      <!-- Side panel backdrop -->
      <div id="reader-side-backdrop"
        class="hidden absolute inset-0 bg-scrim z-30">
      </div>

      <!-- Side panel — left on desktop (md+), right on mobile.
           JS sets the correct side on init. -->
      <div id="reader-side-panel" role="dialog" aria-modal="false" aria-label="${t('reader.settings.title')}" tabindex="-1"
        class="absolute top-0 bottom-0 w-72 bg-surface flex flex-col shadow-lg border-border z-40 transition-transform duration-150 outline-none"
        style="transform: translateX(-100%); left: 0">

        <div id="reader-side-header" class="flex items-center gap-2 px-3 h-14 border-b border-border shrink-0"></div>

        <div id="reader-side-scroll" class="flex flex-col flex-1 overflow-y-auto">

          <div id="reader-chapter-nav"></div>

          <div class="px-3 py-4 border-b border-border flex flex-col gap-3">
            <p class="text-xs font-medium text-text-muted uppercase tracking-wide">${t('reader.group.reading')}</p>
            <div id="reader-mode-mount"></div>
            <div id="reader-fit-mount"></div>
            <div id="reader-dir-row"></div>
            <div id="reader-double-mount"></div>
            <div id="reader-fs-mount"></div>
            <div id="reader-more-mount"></div>
          </div>

        </div>
      </div>

    </div>
  `;

  const readerRoot     = /** @type {HTMLElement}       */ (container.querySelector('#reader-root'));
  const canvasEl       = /** @type {HTMLElement}       */ (container.querySelector('#reader-canvas'));
  const tintOverlay    = /** @type {HTMLElement}       */ (container.querySelector('#reader-tint'));
  const dlOverlayEl    = /** @type {HTMLElement}       */ (container.querySelector('#reader-dl-overlay'));
  const pageNumOverlay = /** @type {HTMLElement}       */ (container.querySelector('#reader-page-num'));
  const topBar       = /** @type {HTMLElement}       */ (container.querySelector('#reader-top'));
  const pagesEl      = /** @type {HTMLElement}       */ (container.querySelector('#reader-pages'));
  const miniStrip    = /** @type {HTMLElement}       */ (container.querySelector('#reader-mini-strip'));
  const miniCount    = /** @type {HTMLElement}       */ (container.querySelector('#reader-mini-count'));
  const bottomBar    = /** @type {HTMLElement}       */ (container.querySelector('#reader-bottom'));
  const backdrop     = /** @type {HTMLElement}       */ (container.querySelector('#reader-side-backdrop'));
  const sidePanel    = /** @type {HTMLElement}       */ (container.querySelector('#reader-side-panel'));
  const sideHeaderEl = /** @type {HTMLElement}       */ (container.querySelector('#reader-side-header'));
  const chapterNavEl = /** @type {HTMLElement}       */ (container.querySelector('#reader-chapter-nav'));
  const panelScroll  = /** @type {HTMLElement}       */ (container.querySelector('#reader-side-scroll'));
  const modeMountEl  = /** @type {HTMLElement}       */ (container.querySelector('#reader-mode-mount'));
  const dirRow       = /** @type {HTMLElement}       */ (container.querySelector('#reader-dir-row'));
  const fitMountEl   = /** @type {HTMLElement}       */ (container.querySelector('#reader-fit-mount'));
  const doubleMountEl = /** @type {HTMLElement}      */ (container.querySelector('#reader-double-mount'));
  const moreMountEl  = /** @type {HTMLElement}       */ (container.querySelector('#reader-more-mount'));
  const fsMountEl    = /** @type {HTMLElement}       */ (container.querySelector('#reader-fs-mount'));

  /** @type {import('../reader-prefs.js').ReaderPrefs|null} */
  let _prefs        = null;
  /** @type {import('@preact/signals').Signal<import('../reader-prefs.js').ReaderPrefs|null>} */
  const prefsSignal = signal(null);
  const tapHintSignal = signal(false);
  const slideshowSignal = signal(false);
  const statsSignal = signal({ eta: '—', pace: '—' });

  // Initialised from localStorage as a fast pre-load; overwritten after loadReaderPrefs resolves.
  const _VALID_MODES = /** @type {const} */ (['scroll', 'paged', 'webtoon', 'continuous-paged']);
  const _storedMode = getLocal('kani_reader_mode') ?? '';
  const _storedFit = getLocal('kani_reader_fit') ?? '';

  /**
   * Shared state written by both the reader engine and the vanilla chrome.
   * @type {{
   *   pages: string[], currentPage: number,
   *   mode: import('../reader-prefs.js').ReadingMode,
   *   smoothScroll: boolean, doublePage: boolean,
   *   direction: 'rtl'|'ltr', fit: 'both'|'width'|'height',
   *   autoSpread: boolean,
   *   imgDims: Map<number, {w: number, h: number, edgeMatch?: boolean|null}>,
   *   lastLayoutPage: number, hasServerAnalysis: boolean,
   *   serverDoublePages: Set<number>,
   *   place: import('../components/reader/reader-screen.js').Place | null, loadFailed: boolean,
   *   scrollObs: IntersectionObserver|null,
   *   loaded: Set<number>, failed: Set<number>,
   *   cpTrack: HTMLElement|null, preloadDone: boolean,
   *   cachedPreloadN: number|null,
   * }}
   */
  const _sig = {
    pages:        signal(/** @type {string[]} */ ([])),
    currentPage:  signal(0),
    mode:         signal(/** @type {import('../reader-prefs.js').ReadingMode} */ (
                    _VALID_MODES.includes(/** @type {any} */ (_storedMode)) ? _storedMode : 'scroll')),
    smoothScroll: signal(getLocal('kani_reader_smooth') === 'true'),
    doublePage:   signal(getLocal('kani_reader_double') === 'true'),
    direction:    signal(/** @type {'rtl'|'ltr'} */ (getLocal('kani_reader_direction') === 'ltr' ? 'ltr' : 'rtl')),
    fit:          signal(/** @type {'both'|'width'|'height'} */ (['both', 'width', 'height'].includes(_storedFit) ? _storedFit : 'both')),
    autoSpread:   signal(getLocal('kani_reader_spread') !== 'false'),
    loadVersion:  signal(0),
  };
  const state = {
    get pages() { return _sig.pages.value; },
    set pages(v) { _sig.pages.value = v; },
    get currentPage() { return _sig.currentPage.value; },
    set currentPage(v) { _sig.currentPage.value = v; },
    get mode() { return _sig.mode.value; },
    set mode(v) { _sig.mode.value = v; },
    get smoothScroll() { return _sig.smoothScroll.value; },
    set smoothScroll(v) { _sig.smoothScroll.value = v; },
    get doublePage() { return _sig.doublePage.value; },
    set doublePage(v) { _sig.doublePage.value = v; },
    get direction() { return _sig.direction.value; },
    set direction(v) { _sig.direction.value = v; },
    get fit() { return _sig.fit.value; },
    set fit(v) { _sig.fit.value = v; },
    get autoSpread() { return _sig.autoSpread.value; },
    set autoSpread(v) { _sig.autoSpread.value = v; },
    get loadVersion() { return _sig.loadVersion.value; },
    set loadVersion(v) { _sig.loadVersion.value = v; },
    imgDims:      new Map(),
    lastLayoutPage: -2,
    hasServerAnalysis: false,
    serverDoublePages: new Set(),
    place:        /** @type {import('../components/reader/reader-screen.js').Place | null} */ (null),
    loadFailed:   false,
    scrollObs:    null,
    loaded:       new Set(),
    failed:       new Set(),
    cpTrack:      null,
    preloadDone:  false,
    cachedPreloadN: null,
  };
  let _mangaId      = /** @type {number|null} */ (null);
  let _atEnd        = false;
  /** All chapters for this manga, lazily loaded for the chapter dropdown. */
  let _allChapters  = /** @type {Array<{id:number,chapter_number:number,title:string,is_read:boolean}>|null} */ (null);
  let _progressTimer = /** @type {ReturnType<typeof setTimeout>|null} */ (null);
  let _lastReportedPage = -1;
  let _opened = false;

  const _engine = createReaderEngine({
    pagesEl, canvasEl, tintOverlay, readerRoot, pageNumOverlay,
    state, chapterId,
    getPrefs: () => _prefs,
    reportProgress: _reportProgress,
    navigateChapter: _navigateChapter,
    navigateToManga: _navigateToManga,
    navigateToLibrary: () => navigate('/'),
    reload: _reload,
    onEnd: (reached) => { if (reached !== _atEnd) { _atEnd = reached; _chrome.setAtEnd(reached); } },
  });
  _cleanup.push(() => _engine.destroy());

  const _dlOverlay = createDownloadOverlay(dlOverlayEl);
  _cleanup.push(() => _dlOverlay.hide());

  let _onSettings = () => {};
  const _topBar = createTopBar(topBar, { onBack: () => _navigateToManga(), onMenu: () => _openPanel() });
  const _bottomBar = createBottomBar(bottomBar, { onOpen: _navigateChapter, onPage: _jumpTo });
  const _sideHeader = createSidePanelHeader(sideHeaderEl, { onClose: () => _closePanel() });
  const _chapterNav = createChapterNav(chapterNavEl, {
    onSelect: (id) => { if (id && id !== chapterId) { _closePanel(); _navigateChapter(id); } },
  });
  _topBar.update();
  _bottomBar.update();
  _sideHeader.update();
  _chapterNav.update();


  function _reportProgress() {
    if (_progressTimer) clearTimeout(_progressTimer);
    _progressTimer = setTimeout(() => {
      _saveProgress();
    }, 2000);
  }

  function _saveProgress() {
    if (_progressTimer) clearTimeout(_progressTimer);
    _progressTimer = null;
    if (!_opened || state.pages.length === 0 || state.currentPage === _lastReportedPage) return;
    const page = state.currentPage;
    _lastReportedPage = page;
    api.setChapterProgress(chapterId, page).catch(() => {
      if (_lastReportedPage === page) _lastReportedPage = -1;
    });
  }

  const _onHidden = () => { if (document.visibilityState === 'hidden') _saveProgress(); };
  document.addEventListener('visibilitychange', _onHidden);
  window.addEventListener('online', _saveProgress);
  _cleanup.push(() => {
    document.removeEventListener('visibilitychange', _onHidden);
    window.removeEventListener('online', _saveProgress);
  });


  function _applyPresentation() { _engine.applyPresentation(); }

  function _applyTint() { _engine.applyTint(); }

  function _updatePageOverlay() { _engine.updatePageOverlay(); }

  function _applyMiniStrip() {
    const mode = _prefs?.miniStrip ?? 'full';
    miniStrip.style.display = mode === 'full' ? '' : 'none';
    miniCount.style.display = mode === 'pagecount' ? '' : 'none';
  }

  function _setPref(/** @type {string} */ key, /** @type {any} */ value) {
    if (_prefs) setReaderPref(_prefs, key, value);
  }



  const _isDesktop     = () => window.matchMedia('(min-width: 768px)').matches;
  const _isFinePointer = () => window.matchMedia('(pointer:fine)').matches;

  function _navigateToManga() {
    if (_mangaId) navigate(`/manga/${_mangaId}`);
    else history.length > 1 ? history.back() : navigate('/');
  }

  function _reload() {
    destroy(container);
    init(container, { id });
  }

  /** @returns {Promise<boolean>} whether the chapter can now be opened */
  async function _ensureDownloaded() {
    const next = state.place?.next;
    const list = { label: t('reader.end.list'), onClick: _navigateToManga };
    const skip = next && { label: t('reader.next_chapter'), onClick: () => _navigateChapter(next.id) };
    if (!hasPermission('chapter:download')) {
      _dlOverlay.show({ title: t('reader.not_downloaded'), primary: list, others: [skip] });
      return false;
    }

    const leaving = new AbortController();
    _cleanup.push(() => leaving.abort());
    clearChapterProgress(chapterId);
    const outcome = await awaitChapterDownload({
      requestDownload: () => api.downloadChapter(chapterId),
      isDownloaded: () => api.getChapterPages(chapterId).then(() => true, () => false),
      getProgress: () => /** @type {any} */ (getState('chaptersProgress').get(chapterId)),
      onProgressChange: (fn) => subscribe('chaptersProgress', fn),
      show: (progress) => _dlOverlay.showLoading({ progress, onList: _navigateToManga }),
      signal: leaving.signal,
    });
    if (outcome === 'completed') { _dlOverlay.hide(); return true; }
    if (leaving.signal.aborted) return false;

    const error = await api.getChapterPlace(chapterId).then((place) => place.download_error, () => null);
    if (leaving.signal.aborted) return false;
    return new Promise((resolve) => {
      leaving.signal.addEventListener('abort', () => resolve(false), { once: true });
      _dlOverlay.show({
        broken: true,
        title: t(outcome === 'cancelled' ? 'reader.dl.cancelled' : 'reader.dl.failed'),
        detail: outcome === 'failed' && error ? downloadErrorText(error) : undefined,
        primary: canRetryDownload(error)
          ? { label: t('common.retry'), onClick: () => resolve(_ensureDownloaded()) }
          : null,
        others: [skip, list],
      });
    });
  }

  /**
   * @param {number} chId
   * @param {number|'last'} [targetPage] — 0-based page index to jump to on arrival
   */
  function _navigateChapter(chId, targetPage) {
    const suffix = targetPage === 'last' || (targetPage != null && targetPage > 0) ? `?page=${targetPage}` : '';
    navigate(`/reader/${chId}${suffix}`);
  }

  /** Callbacks invoked each time the side panel opens — avoids MutationObserver hacks. */
  const _panelOpenCallbacks = /** @type {Array<() => void>} */ ([]);

  const _chrome = createChromeVisibility({
    root: readerRoot, topBar, bottomBar, sidePanel, backdrop, miniStrip, pagesEl,
    state, engine: _engine, getPrefs: () => _prefs,
    isDesktop: _isDesktop, isFinePointer: _isFinePointer,
    loadChapterList: _loadChapterList, panelOpenCallbacks: _panelOpenCallbacks,
  });
  const _openPanel  = () => _chrome.openPanel();
  const _closePanel = () => _chrome.closePanel();


  async function _loadChapterList() {
    if (!_mangaId || _allChapters !== null) return;
    _allChapters = [];
    try {
      // page_size is capped at 200 by the API; paginate to collect all chapters.
      const PAGE_SIZE = 200;
      let page = 1;
      const all = [];
      while (true) {
        const result = await api.getLocalChapters(_mangaId, page, PAGE_SIZE, 'chapter_asc');
        const batch = result?.chapters ?? [];
        all.push(...batch);
        if (!result?.has_next_page) break;
        page++;
      }
      _allChapters = all.map((/** @type {any} */ ch) => ({
        id:             Number(ch.id),
        chapter_number: ch.chapter_number ?? ch.number ?? 0,
        title:          formatChapterTitle(ch),
        is_read:        ch.is_read ?? ch.read ?? false,
      }));
      _populateChapterSelect();
    } catch { _allChapters = null; }
  }

  function _populateChapterSelect() {
    if (!_allChapters || _allChapters.length === 0) return;
    _chapterNav.update({
      chapters:  _allChapters.map(ch => ({ id: ch.id, title: ch.title })),
      currentId: chapterId,
    });
  }


  /** @param {number} page */
  function _jumpTo(page) {
    if (page === state.currentPage && !_atEnd) return;
    state.currentPage = page;
    _engine.render();
    _reportProgress();
    pagesEl.focus();
  }

  function _applyDoublePageVisibility() {
    dirRow.style.display = state.mode === 'webtoon' ? 'none' : '';
  }

  // Built post-prefs-load (after the await below) so `selected` reflects the
  // loaded preference. Mount points are injected here; rows are appended there.


  const _strip = createMiniStrip(miniStrip);
  _cleanup.push(() => _strip.destroy());

  // Signal reads subscribe the chrome to page state; loadVersion also covers load failures.
  _cleanup.push(effect(() => {
    void state.loadVersion;
    _updatePageOverlay();
    const sideways = state.mode === 'paged' || state.mode === 'continuous-paged';
    const rtl = sideways && state.direction === 'rtl';
    _strip.update({
      total:       state.pages.length,
      currentPage: state.currentPage,
      loaded:      state.loaded,
      failed:      state.failed,
      rtl,
    });
    _bottomBar.update({ page: state.currentPage, total: state.pages.length, rtl });
    if ((_prefs?.miniStrip ?? 'full') === 'pagecount') {
      const span = miniCount.querySelector('span');
      if (span) span.textContent = state.pages.length
        ? `${state.currentPage + 1} / ${state.pages.length}` : '';
    }
  }));

  function _toggleFullscreen() {
    if (document.fullscreenElement) {
      document.exitFullscreen().catch(() => {});
    } else {
      readerRoot.requestFullscreen().catch(() => {});
    }
  }

  const _slideshow = createSlideshow({
    state, pagesEl, engine: _engine,
    getPrefs: () => _prefs,
    slideshowSignal,
    navigateChapter: _navigateChapter,
    navigateToManga: _navigateToManga,
  });
  _cleanup.push(() => _slideshow.destroy());


  // keydown: browser doesn't normally fire for hardware volume, but PWA/some
  // Android WebViews do surface AudioVolume* keys.
  const _onVolumeKey = (/** @type {KeyboardEvent} */ e) => {
    if (e.key === 'AudioVolumeUp')   { e.preventDefault(); if (!_chrome.isPanelOpen()) _engine.goPage(-1); }
    if (e.key === 'AudioVolumeDown') { e.preventDefault(); if (!_chrome.isPanelOpen()) _engine.goPage(1);  }
  };
  document.addEventListener('keydown', _onVolumeKey);
  _cleanup.push(() => document.removeEventListener('keydown', _onVolumeKey));

  if ('mediaSession' in navigator) {
    try {
      navigator.mediaSession.setActionHandler('previoustrack', () => { if (!_chrome.isPanelOpen()) _engine.goPage(-1); });
      navigator.mediaSession.setActionHandler('nexttrack',     () => { if (!_chrome.isPanelOpen()) _engine.goPage(1);  });
    } catch { }
    _cleanup.push(() => {
      try {
        navigator.mediaSession.setActionHandler('previoustrack', null);
        navigator.mediaSession.setActionHandler('nexttrack',     null);
      } catch { }
    });
  }


  function _onPanelKeyDown(/** @type {KeyboardEvent} */ e) {
    if (_chrome.isPanelOpen() && e.key === 'Escape') { e.preventDefault(); _closePanel(); }
  }
  document.addEventListener('keydown', _onPanelKeyDown);
  _cleanup.push(() => document.removeEventListener('keydown', _onPanelKeyDown));

  const _whenReading = (/** @type {() => void} */ run) => () => { if (!_chrome.isPanelOpen()) run(); };
  const _openNearby = (/** @type {'previous' | 'next'} */ which) => {
    const chapter = state.place?.[which];
    if (chapter) _navigateChapter(chapter.id);
  };
  _cleanup.push(registerShortcuts('reader', [
    { key: ['ArrowRight', 'l', 'd'], description: t('reader.key.right'), handler: _whenReading(() => _engine.goToward('right')) },
    { key: ['ArrowLeft', 'h', 'a'], description: t('reader.key.left'), handler: _whenReading(() => _engine.goToward('left')) },
    { key: 'ArrowDown', description: t('reader.key.next'), handler: _whenReading(() => _engine.goPage(1)) },
    { key: 'ArrowUp', description: t('reader.key.previous'), handler: _whenReading(() => _engine.goPage(-1)) },
    { key: ']', description: t('reader.next_chapter'), handler: _whenReading(() => _openNearby('next')) },
    { key: '[', description: t('reader.previous_chapter'), handler: _whenReading(() => _openNearby('previous')) },
    { key: 'f', description: t('reader.key.fullscreen'), handler: _whenReading(_toggleFullscreen) },
    { key: 'Escape', description: t('reader.end.list'), handler: _whenReading(_navigateToManga) },
  ]));

  _chrome.showBars();

  const _landscapeMQ = window.matchMedia('(orientation: landscape) and (max-height: 600px)');
  const _onLandscapeChange = (/** @type {MediaQueryListEvent|MediaQueryList} */ mq) => {
    if (state.mode !== 'paged') return;
    // Landscape mobile changes only live state; portrait restores the persisted choice.
    const target = mq.matches ? true : (_prefs?.doublePage ?? false);
    if (state.doublePage !== target) {
      state.doublePage = target;
      _applyDoublePageVisibility(); _engine.render();
    }
  };
  _landscapeMQ.addEventListener('change', _onLandscapeChange);
  _cleanup.push(() => _landscapeMQ.removeEventListener('change', _onLandscapeChange));

  const _onSavePage = async () => {
    const canvas = /** @type {HTMLCanvasElement|null} */ (pagesEl.querySelector('canvas'));
    if (canvas) {
      canvas.toBlob((blob) => {
        if (!blob) return;
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = `page-${state.currentPage + 1}.png`;
        a.click();
        URL.revokeObjectURL(url);
      }, 'image/png');
      return;
    }
    // Single image: fetch the raw bytes so we get the original format.
    const pageUrl = state.pages[state.currentPage];
    if (!pageUrl) return;
    try {
      const resp = await fetch(pageUrl);
      const blob = await resp.blob();
      const ext  = blob.type.includes('png') ? 'png' : 'jpg';
      const url  = URL.createObjectURL(blob);
      const a    = document.createElement('a');
      a.href     = url;
      a.download = `page-${state.currentPage + 1}.${ext}`;
      a.click();
      URL.revokeObjectURL(url);
    } catch { }
  };

  const _modalOpenCallbacks = /** @type {Array<() => void>} */ ([]);

  // Side effects stay imperative here; fullscreen feeds the sidebar quick action,
  // wake-lock/orientation feed the settings-modal Controls tab, via these signals.
  const fullscreenLabelSignal = signal(t('reader.settings.fullscreen'));
  const _onFsChange = () => {
    fullscreenLabelSignal.value = document.fullscreenElement
      ? t('reader.settings.exit_fullscreen') : t('reader.settings.fullscreen');
  };
  document.addEventListener('fullscreenchange', _onFsChange);
  _cleanup.push(() => document.removeEventListener('fullscreenchange', _onFsChange));

  const _showWake = 'wakeLock' in navigator;
  const wakeCheckedSignal = signal(false);
  /** @type {(on: boolean) => void} */
  let _onWake = () => {};
  if (_showWake) {
    let _wakeLock = /** @type {WakeLockSentinel|null} */ (null);
    _onWake = async (on) => {
      if (on) {
        try {
          _wakeLock = await navigator.wakeLock.request('screen');
          _wakeLock.addEventListener('release', () => { _wakeLock = null; });
          wakeCheckedSignal.value = true;
        } catch { wakeCheckedSignal.value = false; }
      } else {
        await _wakeLock?.release();
        _wakeLock = null;
        wakeCheckedSignal.value = false;
      }
    };
    const _onVisibility = async () => {
      if (document.visibilityState === 'visible' && wakeCheckedSignal.value) {
        try {
          _wakeLock = await navigator.wakeLock.request('screen');
          _wakeLock.addEventListener('release', () => { _wakeLock = null; });
        } catch { }
      }
    };
    document.addEventListener('visibilitychange', _onVisibility);
    _cleanup.push(() => {
      document.removeEventListener('visibilitychange', _onVisibility);
      _wakeLock?.release().catch(() => {});
    });
  }

  // Orientation lock: only on touch/coarse-pointer devices — it requires mobile
  // fullscreen and always rejects on desktop browsers.
  const _showOrient = 'lock' in (screen.orientation ?? {}) && !_isFinePointer();
  const orientSignal = signal('auto');
  /** @type {(v: string) => void} */
  let _onOrient = () => {};
  if (_showOrient) {
    _onOrient = async (v) => {
      orientSignal.value = v;
      try {
        if (v === 'auto') screen.orientation.unlock();
        // @ts-ignore — OrientationLockType not in all TS libs
        else await screen.orientation.lock(v);
      } catch { }
    };
    _cleanup.push(() => { try { screen.orientation.unlock(); } catch { } });
  }

  _destroyFn = () => {
    if (_prefs) cancelReaderPrefsSync(_prefs);
    _chrome.destroy();
    _saveProgress();
    document.body.classList.remove('overflow-hidden');
    for (const fn of _cleanup) fn();
    container.innerHTML = '';
  };

  try {
    const pages = api.getChapterPages(chapterId).catch((err) => {
      if (err?.status === 404) return null;
      throw err;
    });
    const [place, stored] = await Promise.all([api.getChapterPlace(chapterId), pages]);
    state.place = place;
    _mangaId    = place.manga_id;
    const chapterTitle = formatChapterTitle(place);
    document.title = `${place.manga_title} ${chapterTitle} - Kani`;
    _topBar.update({ title: place.manga_title, detail: chapterTitle });
    _bottomBar.update({ previous: place.previous, next: place.next });
    _sideHeader.update({ title: chapterTitle });

    if (!stored && !(await _ensureDownloaded())) return;
    const data = stored ?? await api.getChapterPages(chapterId);

    state.pages = Array.isArray(data?.pages)
      ? data.pages.map(p => api.getChapterPageUrl(chapterId, p.index, data.version))
      : [];
    _loadChapterList();

    state.hasServerAnalysis = data?.spread_analysed === true;
    state.serverDoublePages = new Set(
      (data?.pages ?? []).filter(p => p.double_page).map(p => p.index)
    );

    const _cachedDims = getLocalJson(`kani_dims_${chapterId}`);
    if (Array.isArray(_cachedDims)) {
      for (const entry of _cachedDims) {
        const [i, w, h] = entry;
        if (typeof i === 'number' && typeof w === 'number' && typeof h === 'number') {
          state.imgDims.set(i, { w, h });
        }
      }
    }

    _prefs = await loadReaderPrefs(_mangaId);
    prefsSignal.value = { ..._prefs };
    _prefs = new Proxy(_prefs, {
      set(t, k, v) { /** @type {any} */ (t)[k] = v; prefsSignal.value = { ...t }; return true; },
    });
    state.mode        = _VALID_MODES.includes(_prefs.mode) ? _prefs.mode : 'scroll';
    state.smoothScroll = _prefs.smoothScroll;
    state.doublePage  = _prefs.doublePage;
    state.direction   = _prefs.direction;
    state.fit         = _prefs.fit;
    state.autoSpread  = _prefs.autoSpread;

    _applyPresentation();
    _applyTint();
    _applyMiniStrip();
    _topBar.update({ ready: true });

    const _layoutHandlers = {
      smooth: (/** @type {boolean} */ v) => {
        state.smoothScroll = v;
        if (_prefs) setReaderPref(_prefs, 'smoothScroll', v);
        if (state.mode === 'scroll' || state.mode === 'webtoon') _engine.render();
      },
      double: (/** @type {boolean} */ v) => {
        state.doublePage = v;
        if (_prefs) setReaderPref(_prefs, 'doublePage', v);
        _applyDoublePageVisibility(); _engine.render();
      },
      autoSpread: (/** @type {boolean} */ v) => {
        state.autoSpread = v;
        if (_prefs) setReaderPref(_prefs, 'autoSpread', v);
        _engine.render();
      },
      spreadOffset: (/** @type {boolean} */ v) => {
        if (_prefs) { setReaderPref(_prefs, 'spreadOffset', v); _engine.render(); }
      },
    };

    // Priming prevents the initially loaded value from being persisted as a user change.
    for (const key of /** @type {const} */ (['mode', 'fit', 'direction'])) {
      let primed = false;
      _cleanup.push(effect(() => {
        const v = state[key];
        if (primed) { if (_prefs) setReaderPref(_prefs, key, v); }
        else primed = true;
      }));
    }

    const _onFit = (/** @type {string} */ v) => {
      state.fit = /** @type {'both'|'width'|'height'} */ (v);
      _engine.render();
    };
    _cleanup.push(effect(() => render(h(SegmentedRow, {
      label: t('reader.settings.fit'),
      options: [
        { value: 'both',   label: t('reader.fit.both'),   icon: iconFitBoth },
        { value: 'width',  label: t('reader.fit.width'),  icon: iconFitWidth },
        { value: 'height', label: t('reader.fit.height'), icon: iconFitHeight },
      ],
      selected: state.fit,
      onSelect: _onFit,
    }), fitMountEl)));

    const _onDir = (/** @type {string} */ v) => {
      state.direction = /** @type {'rtl'|'ltr'} */ (v);
      for (const d of state.imgDims.values()) d.edgeMatch = undefined;
      _engine.render();
    };
    _cleanup.push(effect(() => render(h(SegmentedRow, {
      label: t('reader.settings.direction'),
      options: [
        { value: 'rtl', label: t('reader.dir.rtl'), icon: iconArrowLeftLine },
        { value: 'ltr', label: t('reader.dir.ltr'), icon: iconArrowRightLine },
      ],
      selected: state.direction,
      onSelect: _onDir,
    }), dirRow)));

    const _onMode = (/** @type {string} */ v) => {
      state.mode = /** @type {import('../reader-prefs.js').ReadingMode} */ (v);
      if (state.mode === 'webtoon' && state.fit === 'both') state.fit = 'width';
      _applyDoublePageVisibility();
      _engine.render();
    };
    _cleanup.push(effect(() => render(h(SegmentedRow, {
      options: [
        { value: 'scroll',           label: t('reader.mode.scroll'),     icon: iconReaderScroll },
        { value: 'paged',            label: t('reader.mode.paged'),      icon: iconReaderPaged },
        { value: 'webtoon',          label: t('reader.mode.webtoon'),    icon: iconReaderWebtoon },
        { value: 'continuous-paged', label: t('reader.mode.continuous'), icon: iconReaderContinuous },
      ],
      selected: state.mode,
      onSelect: _onMode,
    }), modeMountEl)));

    // Double-page quick toggle + Fullscreen quick action (sidebar Reading section).
    _cleanup.push(effect(() => render(h(ToggleRow, {
      label: t('reader.settings.double_page'),
      checked: prefsSignal.value?.doublePage ?? state.doublePage,
      onChange: (/** @type {boolean} */ v) => _layoutHandlers.double(v),
    }), doubleMountEl)));
    _cleanup.push(effect(() => render(h(ActionBtn, {
      label: fullscreenLabelSignal.value,
      onClick: () => _toggleFullscreen(),
    }), fsMountEl)));
    render(h(ActionBtn, { label: t('reader.settings.more'), onClick: () => _onSettings() }), moreMountEl);

    const _onZone = (/** @type {'tapLeft' | 'tapCenter' | 'tapRight'} */ side, /** @type {string} */ val) => {
      if (!_prefs) return;
      const key = tapKey(side, state.direction);
      const other1 = key === 'tapLeft'  ? _prefs.tapCenter : _prefs.tapLeft;
      const other2 = key === 'tapRight' ? _prefs.tapCenter : _prefs.tapRight;
      const wouldLockout = val !== 'menu' && other1 !== 'menu' && other2 !== 'menu';
      if (wouldLockout) {
        tapHintSignal.value = true;
        if (key === 'tapCenter') return;
        setReaderPref(_prefs, 'tapCenter', 'menu');
      } else {
        tapHintSignal.value = false;
      }
      setReaderPref(_prefs, key, val);
    };
    const _shortcuts = getShortcuts('reader');

    mountPanelData({
      panelScroll, data, chapterId, mangaId: _mangaId,
      state, engine: _engine, closePanel: _closePanel,
      panelOpenCallbacks: _panelOpenCallbacks, cleanup: _cleanup,
    });

    const _onOverlay = (/** @type {boolean} */ v) => {
      if (_prefs) { setReaderPref(_prefs, 'pageOverlay', v); _updatePageOverlay(); }
    };
    const _onMiniStrip = (/** @type {string} */ v) => {
      if (_prefs) { setReaderPref(_prefs, 'miniStrip', v); _applyMiniStrip(); }
    };
    const _onSleep = (/** @type {number} */ v) => {
      if (_prefs) { setReaderPref(_prefs, 'inactivityTimeout', v); _slideshow.resetInactivity(); }
    };
    const _onSlideshow = () => {
      if (_slideshow.isActive()) {
        _slideshow.stop();
      } else {
        _slideshow.play();
        _closeSettingsModal();
        _closePanel();
      }
    };

    const _updateStats = () => {
      const eta  = _engine.etaText();
      const rate = _engine.ppm();
      statsSignal.value = {
        eta: eta ?? '—',
        pace: rate ? `${rate.toFixed(1)} p/min` : '—',
      };
    };
    _modalOpenCallbacks.push(_updateStats);

    // null = closed; otherwise the active tab id.
    const settingsTabSignal = signal(/** @type {string|null} */ (null));

    const _settingsModalHost = document.createElement('div');
    (document.getElementById('modal-root') || document.body).appendChild(_settingsModalHost);
    _cleanup.push(() => { render(null, _settingsModalHost); _settingsModalHost.remove(); });

    _cleanup.push(effect(() => render(h(ReaderSettingsModal, {
      open: settingsTabSignal.value !== null,
      tab: settingsTabSignal.value ?? 'layout',
      onClose: _closeSettingsModal,
      onTab: (/** @type {string} */ id) => { settingsTabSignal.value = id; },
      ctx: {
        prefs: prefsSignal.value,
        setPref: _setPref,
        applyPresentation: _applyPresentation,
        applyCropToAll: () => _engine.applyCropToAll(),
        applyTint: _applyTint,
        layoutHandlers: _layoutHandlers,
        onSavePage: _onSavePage,
        onZone: _onZone,
        tapHint: tapHintSignal.value,
        shortcuts: _shortcuts,
        onOverlay: _onOverlay,
        onMiniStrip: _onMiniStrip,
        onSleep: _onSleep,
        slideshowActive: slideshowSignal.value,
        onSlideshow: _onSlideshow,
        stats: statsSignal.value,
        showWake: _showWake,
        wakeChecked: wakeCheckedSignal.value,
        onWake: _onWake,
        showOrient: _showOrient,
        orient: orientSignal.value,
        onOrient: _onOrient,
      },
    }), _settingsModalHost)));

    /** @param {string} [defaultTab] */
    function _openSettingsModal(defaultTab = 'layout') {
      settingsTabSignal.value = defaultTab;
      for (const fn of _modalOpenCallbacks) fn();
    }

    function _closeSettingsModal() {
      settingsTabSignal.value = null;
    }

    _onSettings = () => { _closePanel(); _openSettingsModal(); };
    setF1Override(() => _openSettingsModal('controls'));
    _cleanup.push(() => setF1Override(null));

    _slideshow.resetInactivity();

    if (data?.last_page_read != null) {
      state.currentPage = data.last_page_read;
    }
    if (state.currentPage === -1) state.currentPage = state.pages.length - 1;

    // ?page= query param overrides the server-stored last_page_read (used by chapter navigation).
    const _qp = new URLSearchParams(location.search);
    const _qpPage = parseInt(_qp.get('page') ?? '', 10);
    if (_qp.get('page') === 'last') state.currentPage = state.pages.length - 1;
    else if (!isNaN(_qpPage) && _qpPage >= 0) state.currentPage = _qpPage;
    if (_qp.has('page')) history.replaceState(history.state, '', location.pathname);

    state.currentPage = Math.max(0, Math.min(Math.max(state.pages.length - 1, 0), state.currentPage));

    _sideHeader.update({ detail: [data.source_name, data.scanlator].filter(Boolean).join(' · ') });
  } catch (err) {
    if (!state.place && /** @type {any} */ (err)?.status === 404) {
      _dlOverlay.show({
        broken: true,
        title: t('reader.missing'),
        primary: { label: t('nav.library'), onClick: () => navigate('/') },
      });
      return;
    }
    state.loadFailed = true;
  }

  _applyDoublePageVisibility();
  _engine.render();
  _opened = !state.loadFailed;
  _chrome.showBars();
  pagesEl.focus();

  if (getLocal('kani_download_ahead_enabled') === 'true' && state.place?.next) {
    const aheadCount = Math.max(1, Math.min(10, parseInt(getLocal('kani_download_ahead_count') || '3', 10)));
    const _downloadAheadTimer = setTimeout(async () => {
      let nextId = state.place?.next?.id;
      for (let i = 0; i < aheadCount && nextId; i++) {
        try {
          await api.downloadChapter(nextId);
        } catch { }
        if (i < aheadCount - 1) {
          try {
            nextId = (await api.getChapterPlace(nextId)).next?.id;
          } catch {
            break;
          }
        }
      }
    }, 1000);
    _cleanup.push(() => clearTimeout(_downloadAheadTimer));
  }
}

/** @param {HTMLElement} _container */
export function destroy(_container) {
  _destroyFn?.();
  _destroyFn = null;
}
