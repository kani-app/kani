// @ts-check

import { h, render } from 'preact';
import htm from 'htm';
import { hasPermission } from '../../session.js';
import { useBusy } from '../../hooks/use-busy.js';
import { t } from '../../i18n.js';
import { restoreSeries } from '../trash-series.js';

const html = htm.bind(h);

/** @param {{ series: { id: number, title: string }, onRestored: () => unknown }} props */
function TrashedBanner({ series, onRestored }) {
  const { busy, run } = useBusy();
  return html`
    <div
      class="flex flex-wrap items-center gap-3 rounded-md border border-warn/30 bg-warn/10 px-4 py-2 text-sm"
      role="status"
    >
      <span class="flex-1 text-text">${t('trash.banner')}</span>
      ${hasPermission('library:delete') && html`
        <button
          type="button"
          class="btn-secondary btn-sm shrink-0"
          disabled=${busy}
          onClick=${() => run(() => restoreSeries([series], { onRestored }))}
        >
          ${t('trash.action.restore')}
        </button>
      `}
    </div>
  `;
}

/**
 * @param {HTMLElement} parent
 * @param {{ series: { id: number, title: string }, onRestored: () => unknown }} props
 */
export function mountTrashedBanner(parent, props) {
  const mount = document.createElement('div');
  parent.appendChild(mount);
  render(html`<${TrashedBanner} ...${props} />`, mount);
}
