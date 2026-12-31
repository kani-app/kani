// @ts-check
import { h } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { t } from '../../i18n.js';
import { iconChevronDown } from '../../icons.js';
import { readingStatusOptions } from '../../reading-status.js';
import { hasPermission } from '../../session.js';
import { Select } from '../form/select.js';
import { Icon } from '../icon.js';
import { showCategoryAssignModal } from '../library/category-assign-modal.js';
import { showApiError } from '../toast.js';

const html = htm.bind(h);

/** @param {number | null} score */
function scoreOptions(score) {
  const scores = [10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
  if (score != null && !scores.includes(score)) scores.push(score);
  scores.sort((a, b) => b - a);
  return [
    { value: '', label: t('series.score.none') },
    ...scores.map((n) => ({ value: String(n), label: t('series.score.value', { score: n }) })),
  ];
}

/** @param {{ dbId: number }} props */
export function SeriesChips({ dbId }) {
  const [tracking, setTracking] = useState(/** @type {{ status: string, score: number | null } | null} */ (null));
  const [categories, setCategories] = useState(/** @type {Array<{ id: number, name: string }>} */ ([]));

  const loadCategories = () => api.getMangaCategories(dbId).then(setCategories, showApiError);
  useEffect(() => {
    api.getMangaTracking(dbId).then(
      (own) => setTracking({ status: own.status ?? '', score: own.score ?? null }),
      showApiError,
    );
    loadCategories();
  }, [dbId]);

  /** @param {{ status?: string | null, score?: number | null }} change */
  const change = (change) => {
    const before = tracking;
    setTracking((now) => now && { ...now, ...change, status: change.status === null ? '' : change.status ?? now.status });
    api.setMangaTracking(dbId, /** @type {any} */ (change)).catch((e) => { setTracking(before); showApiError(e); });
  };

  const names = categories.map((c) => c.name).join(', ');
  return html`
    <div class="series-chips">
      <${Select}
        class="input-sm"
        options=${readingStatusOptions()}
        value=${tracking?.status ?? ''}
        disabled=${!tracking}
        ariaLabel=${t('series.status.aria')}
        onChange=${(/** @type {string} */ status) => change({ status: status || null })}
      />
      <${Select}
        class="input-sm"
        options=${scoreOptions(tracking?.score ?? null)}
        value=${tracking?.score == null ? '' : String(tracking.score)}
        disabled=${!tracking}
        ariaLabel=${t('manga.tracker.score')}
        onChange=${(/** @type {string} */ score) => change({ score: score === '' ? null : Number(score) })}
      />
      ${hasPermission('library:manage')
        ? html`
          <button
            type="button"
            class="input input-sm series-chips__categories"
            aria-haspopup="dialog"
            aria-label=${t('manga.details.categories.title')}
            onClick=${() => showCategoryAssignModal([dbId], { onApplied: loadCategories })}
          >
            <span class="truncate text-sm">${names || t('series.categories.none')}</span>
            <span class="icon-sm text-text-muted shrink-0" aria-hidden="true"><${Icon} svg=${iconChevronDown} /></span>
          </button>
        `
        : names && html`<span class="text-sm text-text-muted truncate self-center">${names}</span>`}
    </div>
  `;
}
