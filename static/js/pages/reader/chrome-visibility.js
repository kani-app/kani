// @ts-check
import { tapZones } from '../../reader-prefs.js';

const EDGE_PX = 64;
const LINGER_MS = 3000;

/**
 * @param {{
 *   root: HTMLElement, topBar: HTMLElement, bottomBar: HTMLElement,
 *   sidePanel: HTMLElement, backdrop: HTMLElement, miniStrip: HTMLElement, pagesEl: HTMLElement,
 *   state: { mode: string, direction: 'rtl'|'ltr' },
 *   engine: { goPage: (d: number) => void, isZoomed: () => boolean },
 *   getPrefs: () => import('../../reader-prefs.js').ReaderPrefs | null,
 *   isDesktop: () => boolean, isFinePointer: () => boolean,
 *   loadChapterList: () => void, panelOpenCallbacks: Array<() => void>,
 * }} deps
 */
export function createChromeVisibility({
  root, topBar, bottomBar, sidePanel, backdrop, miniStrip, pagesEl,
  state, engine, getPrefs, isDesktop, isFinePointer, loadChapterList, panelOpenCallbacks,
}) {
  let barsVisible = false;
  let atEnd = false;
  let panelOpen = false;
  let nearEdge = false;
  /** @type {ReturnType<typeof setTimeout>|undefined} */
  let hideTimer;
  /** @type {Element|null} */
  let panelTrigger = null;

  function place(/** @type {HTMLElement} */ bar, /** @type {boolean} */ shown, /** @type {string} */ away) {
    bar.style.transform = shown ? '' : `translateY(${away})`;
    bar.inert = !shown;
  }

  function placeBars() {
    place(topBar, barsVisible || atEnd, '-100%');
    place(bottomBar, barsVisible && !atEnd, '100%');
  }

  const inUse = () => panelOpen || nearEdge
    || [topBar, bottomBar].some((bar) => bar.querySelector(':focus-visible'));

  function hideLater() {
    clearTimeout(hideTimer);
    if (!isFinePointer()) return;
    hideTimer = setTimeout(() => { if (inUse()) hideLater(); else hideBars(); }, LINGER_MS);
  }

  function showBars() {
    barsVisible = true;
    placeBars();
    hideLater();
  }

  function hideBars() {
    clearTimeout(hideTimer);
    barsVisible = false;
    placeBars();
  }

  function setAtEnd(/** @type {boolean} */ value) {
    atEnd = value;
    placeBars();
  }

  function positionPanel() {
    const [near, far] = isDesktop() ? ['left', 'right'] : ['right', 'left'];
    sidePanel.style.setProperty(near, '0');
    sidePanel.style.removeProperty(far);
    sidePanel.style.setProperty(`border-${far}`, '1px solid var(--color-border)');
    sidePanel.style.removeProperty(`border-${near}`);
    sidePanel.style.transform = panelOpen ? 'translateX(0)' : `translateX(${isDesktop() ? '-100%' : '100%'})`;
    sidePanel.inert = !panelOpen;
    sidePanel.setAttribute('aria-modal', String(panelOpen));
    backdrop.classList.toggle('hidden', !panelOpen);
  }

  function openPanel() {
    panelTrigger = document.activeElement;
    panelOpen = true;
    positionPanel();
    loadChapterList();
    for (const fn of panelOpenCallbacks) fn();
    requestAnimationFrame(() => {
      const first = /** @type {HTMLElement|null} */ (sidePanel.querySelector('button:not(:disabled),a,select,input'));
      (first ?? sidePanel).focus();
    });
  }

  function closePanel() {
    if (!panelOpen) return;
    panelOpen = false;
    positionPanel();
    if (panelTrigger instanceof HTMLElement && document.contains(panelTrigger)) panelTrigger.focus();
    panelTrigger = null;
    hideLater();
  }

  function toggleBars() { if (barsVisible) hideBars(); else showBars(); }

  backdrop.addEventListener('click', closePanel);

  if (isFinePointer()) {
    root.addEventListener('pointermove', (e) => {
      nearEdge = e.clientY < EDGE_PX || e.clientY > root.clientHeight - EDGE_PX;
      if (nearEdge && !barsVisible) showBars();
    }, { passive: true });
  } else {
    miniStrip.style.pointerEvents = 'auto';
    miniStrip.addEventListener('click', (e) => { e.stopPropagation(); toggleBars(); });
    pagesEl.addEventListener('touchmove', () => { if (barsVisible) hideBars(); }, { passive: true });
  }

  function turnPage(/** @type {number} */ delta) {
    if (!isFinePointer()) hideBars();
    engine.goPage(delta);
  }

  function triggerZoneAction(/** @type {string} */ action) {
    if (action === 'prev') turnPage(-1);
    else if (action === 'next') turnPage(1);
    else if (action === 'menu') toggleBars();
  }

  pagesEl.addEventListener('click', (e) => {
    const target = /** @type {HTMLElement} */ (e.target);
    if (target.closest('button') || target.closest('a')) return;
    if (engine.isZoomed()) return;

    const rect = pagesEl.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const third = rect.width / 3;
    const zones = tapZones(getPrefs(), state.direction);

    if (x >= third && x <= 2 * third) triggerZoneAction(zones.center);
    else if (state.mode === 'paged' || state.mode === 'continuous-paged') {
      triggerZoneAction(x < third ? zones.left : zones.right);
    }
  });

  placeBars();
  positionPanel();

  return {
    openPanel, closePanel, showBars, setAtEnd,
    isPanelOpen: () => panelOpen,
    destroy: () => clearTimeout(hideTimer),
  };
}
