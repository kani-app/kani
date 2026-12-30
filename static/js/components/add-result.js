// @ts-check

import { h, render } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { useBusy } from '../hooks/use-busy.js';
import { t } from '../i18n.js';
import { hasPermission } from '../session.js';
import { jobFinished } from '../sse.js';
import { checkProblem } from './library-checks.js';
import { CategoryPicker } from './manga-details/category-picker.js';
import { showApiError } from './toast.js';

const html = htm.bind(h);

/** @typedef {{ reason: string | null, detail: string | null }} Problem */

/** @param {{ dbId: number, source: string, problem: Problem | null }} props */
function AddResult({ dbId, source, problem }) {
  const [left, setLeft] = useState(problem);
  const [cats, setCats] = useState(/** @type {any[]} */ ([]));
  const { busy, run } = useBusy();

  useEffect(() => {
    if (hasPermission('library:manage')) api.getCategories().then(setCats, showApiError);
  }, []);

  const tryAgain = () => run(async () => {
    try {
      const { job_id } = await api.scanManga(dbId);
      await jobFinished(job_id);
      setLeft(null);
    } catch (e) {
      showApiError(e);
    }
  });

  return html`
    <div class="flex flex-col gap-3 text-sm">
      <p role="status" class=${left ? 'text-warn break-words' : 'text-success'}>
        ${left ? t('add.no_chapters', { problem: checkProblem(left, source) }) : t('add.done')}
      </p>
      ${left && hasPermission('library:refresh') && html`
        <button type="button" class="btn-secondary btn-sm self-start" disabled=${busy} onClick=${tryAgain}>
          ${t('common.retry')}
        </button>
      `}
      ${cats.length > 0 && html`
        <div role="group" aria-label=${t('manga.details.categories.title')}>
          <${CategoryPicker} allCats=${cats} mangaCats=${[]} dbId=${dbId} />
        </div>
      `}
    </div>
  `;
}

/**
 * @param {HTMLElement} parent
 * @param {{ dbId: number, source: string, problem: Problem | null }} result
 */
export function mountAddResult(parent, result) {
  const mount = document.createElement('div');
  parent.appendChild(mount);
  render(html`<${AddResult} ...${result} />`, mount);
}

/**
 * @param {{ result: { imported_manga: number, existing_manga?: number, trashed_manga: number,
 *   pending_imports_added: number, unmatched_progress?: number } }} props
 */
export function ImportResult({ result }) {
  const existing = result.existing_manga ?? 0;
  const lines = [
    { count: existing, text: t('import.result.existing', { count: existing }) },
    {
      count: result.pending_imports_added,
      text: t('import.result.pending', { count: result.pending_imports_added }),
      href: '/settings?section=manga-management',
      label: t('import.result.match'),
    },
    {
      count: result.trashed_manga,
      text: t('import.result.trashed', { count: result.trashed_manga }),
      href: '/settings?section=trash',
      label: t('import.result.trash'),
    },
    {
      count: result.unmatched_progress ?? 0,
      text: t('library.restore.unmatched_progress', { count: result.unmatched_progress ?? 0 }),
    },
  ].filter(({ count }) => count > 0);

  return html`
    <div role="status" class="flex flex-col gap-3 text-sm text-text">
      <p class="font-medium">${t('import.result.added', { count: result.imported_manga - existing })}</p>
      ${lines.length > 0 && html`
        <ul class="flex flex-col gap-2">
          ${lines.map(({ text, href, label }) => html`
            <li key=${text} class="flex flex-wrap items-center gap-x-3">
              <span class="flex-1 min-w-0">${text}</span>
              ${href && html`<a href=${href} class="touch-min-h inline-flex items-center underline shrink-0">${label}</a>`}
            </li>
          `)}
        </ul>
      `}
    </div>
  `;
}
