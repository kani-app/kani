// @ts-check
import { h, render, Fragment } from 'preact';
import { signal, computed } from '@preact/signals';

function segColor(i, currentPage, loaded, failed) {
  if (failed.has(i))     return 'bg-danger/70';
  if (i === currentPage) return 'bg-accent';
  if (i < currentPage)   return 'bg-accent/40';
  if (loaded.has(i))     return 'seg-loaded';
  return 'seg-unloaded';
}

/** @param {HTMLElement} container */
export function createMiniStrip(container) {
  const currentPage = signal(0);
  const loaded      = signal(/** @type {Set<number>} */ (new Set()));
  const failed      = signal(/** @type {Set<number>} */ (new Set()));
  let total = 0;

  /** @param {{ total: number, currentPage: number, loaded: Set<number>, failed: Set<number>, rtl: boolean }} props */
  function update({ total: pages, currentPage: page, loaded: l, failed: f, rtl }) {
    currentPage.value = page;
    loaded.value = new Set(l);
    failed.value = new Set(f);
    container.style.flexDirection = rtl ? 'row-reverse' : 'row';
    if (pages === total) return;
    total = pages;
    render(h(Fragment, null, Array.from({ length: total }, (_, i) => (
      h('div', { class: computed(() => `flex-1 h-full ${segColor(i, currentPage.value, loaded.value, failed.value)}`) })
    ))), container);
  }

  return { update, destroy: () => render(null, container) };
}
