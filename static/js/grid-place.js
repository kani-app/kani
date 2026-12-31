// @ts-check

const STORAGE_PREFIX = 'kani-grid-place:';

/** @typedef {{ href: string, offset: number }} Place `offset` is in card heights, from the top of the scroller. */

/** @param {Element} card */
function hrefOf(card) {
  return card.querySelector('a[href]')?.getAttribute('href') ?? null;
}

/**
 * Keeps the first visible title of a cover grid in view while the grid's
 * layout changes, and finds it again after going back to the page.
 *
 * @param {HTMLElement} container The page's container, which scrolls on a phone.
 * @param {{ watch: HTMLElement[], returning: boolean }} opts `watch` lists the elements whose size moves the grid.
 */
export function createGridPlace(container, { watch, returning }) {
  /** @type {Place | null} */
  let place = null;
  /** @type {number | null} */
  let ownScrollTop = null;
  let frame = 0;

  const storageKey = () => STORAGE_PREFIX + location.pathname + location.search;

  const visibleGrid = () => /** @type {HTMLElement | undefined} */ (
    [...container.querySelectorAll('.manga-grid')].find((grid) => grid.getClientRects().length > 0));

  /** @param {HTMLElement} grid */
  const scrollerOf = (grid) => {
    let el = grid.parentElement;
    while (el && el !== container && !/auto|scroll/.test(getComputedStyle(el).overflowY)) el = el.parentElement;
    return el ?? container;
  };

  const save = () => {
    try {
      if (place) sessionStorage.setItem(storageKey(), JSON.stringify(place));
      else sessionStorage.removeItem(storageKey());
    } catch { }
  };

  const note = () => {
    frame = 0;
    const grid = visibleGrid();
    if (!grid || !grid.querySelector('.manga-card')) return;
    const scroller = scrollerOf(grid);
    if (ownScrollTop !== null && Math.abs(scroller.scrollTop - ownScrollTop) < 2) return;
    ownScrollTop = null;
    place = null;
    if (scroller.scrollTop > 0) {
      const top = scroller.getBoundingClientRect().top;
      for (const card of grid.querySelectorAll('.manga-card')) {
        const box = card.getBoundingClientRect();
        const href = hrefOf(card);
        if (!href || box.bottom <= top + 1) continue;
        place = { href, offset: (box.top - top) / box.height };
        break;
      }
    }
    save();
  };

  const hold = () => {
    const grid = visibleGrid();
    const wanted = place;
    if (!grid || !wanted) return false;
    const card = [...grid.querySelectorAll('.manga-card')].find((c) => hrefOf(c) === wanted.href);
    if (!card) return false;
    const scroller = scrollerOf(grid);
    const box = card.getBoundingClientRect();
    scroller.scrollTop += box.top - scroller.getBoundingClientRect().top - wanted.offset * box.height;
    ownScrollTop = scroller.scrollTop;
    return true;
  };

  const onScroll = () => { frame ||= requestAnimationFrame(note); };
  container.addEventListener('scroll', onScroll, { capture: true, passive: true });

  /** @type {Map<Element, string>} */
  const sizes = new Map();
  const observer = new ResizeObserver((entries) => {
    let moved = false;
    for (const { target, contentRect } of entries) {
      const size = target.contains(visibleGrid() ?? null) ? `${contentRect.width}` : `${contentRect.width}x${contentRect.height}`;
      moved ||= sizes.has(target) && sizes.get(target) !== size;
      sizes.set(target, size);
    }
    if (moved) hold();
  });
  for (const el of watch) observer.observe(el);

  if (returning) {
    try { place = JSON.parse(sessionStorage.getItem(storageKey()) ?? 'null'); } catch { }
  } else {
    save();
  }

  return {
    hold,
    save,
    /** Shows the grid from its first title. */
    reset() {
      place = null;
      ownScrollTop = null;
      save();
      const grid = visibleGrid();
      if (grid) scrollerOf(grid).scrollTop = 0;
    },
    destroy() {
      if (frame) cancelAnimationFrame(frame);
      observer.disconnect();
      container.removeEventListener('scroll', onScroll, { capture: true });
    },
  };
}
