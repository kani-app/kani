// @ts-check

import { h, render } from 'preact';
import { useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { t } from '../../i18n.js';
import { EmptyState } from '../empty-state.js';
import { showApiError } from '../toast.js';
const html = htm.bind(h);

/**
 * @param {HTMLElement} bodyEl
 * @param {any[]} allCats
 * @param {any[]} mangaCats
 * @param {number} dbId
 */
export function mountCategoryPicker(bodyEl, allCats, mangaCats, dbId) {
  const mount = document.createElement('div');
  bodyEl.appendChild(mount);
  render(html`<${CategoryPicker} allCats=${allCats} mangaCats=${mangaCats} dbId=${dbId} />`, mount);
}

/** @param {{ allCats: any[], mangaCats: any[], dbId: number }} props */
export function CategoryPicker({ allCats, mangaCats, dbId }) {
  const [memberIds, setMemberIds] = useState(() => new Set(mangaCats.map(c => c.id)));

  if (allCats.length === 0) {
    return html`<${EmptyState} title=${t('manga.categories.empty')} />`;
  }

  /** @param {number} catId @param {boolean} on */
  const mark = (catId, on) => setMemberIds(prev => {
    const next = new Set(prev);
    if (on) next.add(catId); else next.delete(catId);
    return next;
  });

  /** @param {number} catId */
  async function handleToggle(catId) {
    const on = !memberIds.has(catId);
    mark(catId, on);
    try {
      await api.changeMangaCategories([dbId], on ? { add: [catId] } : { remove: [catId] });
    } catch (err) {
      mark(catId, !on);
      showApiError(err);
    }
  }

  return html`
    <div class="flex flex-wrap gap-2">
      ${allCats.map(cat => html`
        <button
          key=${cat.id}
          type="button"
          class=${memberIds.has(cat.id) ? 'chip chip-active' : 'chip'}
          aria-pressed=${memberIds.has(cat.id)}
          onClick=${() => handleToggle(cat.id)}
        >${cat.name}</button>
      `)}
    </div>
  `;
}
