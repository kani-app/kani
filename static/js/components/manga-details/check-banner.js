// @ts-check

import { h, render } from 'preact';
import htm from 'htm';
import { t } from '../../i18n.js';
import { checkProblem } from '../library-checks.js';

const html = htm.bind(h);

/**
 * @param {HTMLElement} parent
 * @param {{ reason: string | null, detail: string | null }} check
 * @param {string} source
 * @param {{ onMigrate: (() => void) | null }} actions
 */
export function mountCheckBanner(parent, check, source, { onMigrate }) {
  const mount = document.createElement('div');
  parent.appendChild(mount);
  render(html`
    <div
      class="flex flex-wrap items-center gap-3 rounded-md border border-warn/30 bg-warn/10 px-4 py-2 text-sm"
      role="status"
    >
      <span class="flex-1 min-w-0 break-words text-text">${checkProblem(check, source)}</span>
      ${onMigrate && html`
        <button type="button" class="btn-secondary btn-sm shrink-0" onClick=${onMigrate}>
          ${t('manga.details.migrate')}
        </button>
      `}
    </div>
  `, mount);
}
