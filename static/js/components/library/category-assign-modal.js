// @ts-check

import { h } from 'preact';
import { useState, useEffect } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { Modal, mountIntoModalRoot } from '../modal.js';
import { Checkbox } from '../form/checkbox.js';
import { EmptyState } from '../empty-state.js';
import { ErrorState } from '../error-state.js';
import { showToast, showApiError } from '../toast.js';
import { t } from '../../i18n.js';

const html = htm.bind(h);

/**
 * @param {{
 *   mangaIds: Array<number|string>,
 *   onApplied: () => void,
 *   onClose: () => void,
 * }} props
 */
function CategoryAssignModal({ mangaIds, onApplied, onClose }) {
  const [cats, setCats] = useState(/** @type {Array<{id:number,name:string}>|null} */ (null));
  const [counts, setCounts] = useState(/** @type {Map<number, number>} */ (new Map()));
  const [changes, setChanges] = useState(/** @type {Map<number, boolean>} */ (new Map()));
  const [busy, setBusy] = useState(false);
  const [loadError, setLoadError] = useState(false);

  async function load() {
    setLoadError(false);
    try {
      const [list, members] = await Promise.all([api.getCategories(), api.countCategoryMembers(mangaIds)]);
      setCounts(new Map(members.counts.map(c => [c.category_id, c.count])));
      setCats(list);
    } catch {
      setLoadError(true);
    }
  }
  useEffect(() => { load(); }, []);

  const inAll = (/** @type {number} */ id) => counts.get(id) === mangaIds.length;
  const inSome = (/** @type {number} */ id) => (counts.get(id) ?? 0) > 0 && !inAll(id);

  function toggle(/** @type {number} */ id, /** @type {boolean} */ on) {
    setChanges(prev => {
      const next = new Map(prev);
      if (on === inAll(id) && !inSome(id)) next.delete(id); else next.set(id, on);
      return next;
    });
  }

  async function apply() {
    setBusy(true);
    const ids = (/** @type {boolean} */ on) => [...changes].filter(([, v]) => v === on).map(([id]) => id);
    try {
      await api.changeMangaCategories(mangaIds, { add: ids(true), remove: ids(false) });
      showToast(t('library.categories.toast', { count: mangaIds.length }));
      onApplied();
      onClose();
    } catch (e) {
      showApiError(e);
    } finally {
      setBusy(false);
    }
  }

  return html`
    <${Modal}
      open=${true}
      title=${t('library.categories.title')}
      onClose=${onClose}
      footer=${cats && cats.length > 0 && html`
        <button type="button" class="btn-ghost btn-sm" disabled=${busy} onClick=${onClose}>${t('common.cancel')}</button>
        <button type="button" class="btn-primary btn-sm" disabled=${busy || changes.size === 0} onClick=${apply}>
          ${busy ? t('library.categories.applying') : t('library.categories.apply')}
        </button>
      `}
    >
      ${loadError && html`<${ErrorState} message=${t('library.categories.load_failed')} onRetry=${load} />`}
      ${!loadError && cats === null && html`<p class="text-sm text-text-muted">${t('common.loading')}</p>`}
      ${cats?.length === 0 && html`<${EmptyState} compact=${true} title=${t('library.categories.empty')} />`}
      ${cats && cats.length > 0 && html`
        <div class="flex flex-col gap-1">
          ${cats.map(c => html`
            <${Checkbox}
              key=${c.id}
              label=${c.name}
              checked=${changes.get(c.id) ?? inAll(c.id)}
              mixed=${!changes.has(c.id) && inSome(c.id)}
              disabled=${busy}
              onChange=${(/** @type {boolean} */ on) => toggle(c.id, on)}
              class="py-1"
            />
          `)}
        </div>
      `}
    </${Modal}>
  `;
}

/**
 * @param {Array<number|string>} mangaIds
 * @param {{ onApplied: () => void }} opts
 */
export function showCategoryAssignModal(mangaIds, { onApplied }) {
  let cleanup = () => {};
  cleanup = mountIntoModalRoot(html`
    <${CategoryAssignModal}
      mangaIds=${mangaIds}
      onApplied=${onApplied}
      onClose=${() => cleanup()}
    />
  `);
}
