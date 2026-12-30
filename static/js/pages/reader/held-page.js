// @ts-check

/**
 * Keeps a page at the top of a scrolling reader until the person scrolls away,
 * while images above and around it change size as they load.
 *
 * @param {HTMLElement} pagesEl
 * @param {number} page
 * @returns {{ isHeld: () => boolean, release: () => void }}
 */
export function holdPage(pagesEl, page) {
  let held = true;
  let laidOut = '';

  const top = () => {
    if (page <= 0) return 0;
    const target = [...pagesEl.querySelectorAll('[data-index]')]
      .filter((el) => Number(/** @type {HTMLElement} */ (el).dataset.index) <= page)
      .pop();
    if (!target) return 0;
    const offset = target.getBoundingClientRect().top - pagesEl.getBoundingClientRect().top;
    return Math.max(0, Math.min(pagesEl.scrollTop + offset, pagesEl.scrollHeight - pagesEl.clientHeight));
  };
  const layout = () => `${pagesEl.scrollHeight}/${pagesEl.clientHeight}`;
  const align = () => {
    if (!held) return;
    pagesEl.scrollTo({ top: top(), behavior: 'instant' });
    laidOut = layout();
  };
  const onScroll = () => {
    if (layout() !== laidOut) align();
    else if (Math.abs(pagesEl.scrollTop - top()) > 2) release();
  };
  const resized = new ResizeObserver(align);
  const release = () => {
    held = false;
    resized.disconnect();
    pagesEl.removeEventListener('scroll', onScroll);
  };

  align();
  pagesEl.addEventListener('scroll', onScroll, { passive: true });
  resized.observe(pagesEl);
  for (const el of pagesEl.children) resized.observe(el);
  return { isHeld: () => held, release };
}
