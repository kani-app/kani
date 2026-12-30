// @ts-check

import { h, render } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { hasPermission } from '../session.js';
import { subscribe } from '../cache.js';
import { t } from '../i18n.js';
import { formatRelativeTime } from '../utils.js';

const html = htm.bind(h);

/**
 * @param {{ reason: string | null, detail?: string | null }} check
 * @param {string} source
 */
export function checkProblem({ reason, detail }, source) {
  switch (reason) {
    case 'source_off': return t('checks.source_off', { source });
    case 'source_removed': return t('checks.source_removed', { source });
    case 'source_not_loaded': return t('checks.source_not_loaded', { source });
    case 'no_chapters': return t('checks.no_chapters', { source });
    default: return detail ? t('checks.source_error', { source, detail }) : t('checks.source_failed', { source });
  }
}

function LibraryChecks() {
  const [checks, setChecks] = useState(/** @type {any} */ (null));

  useEffect(() => {
    let active = true;
    const load = () => api.getLibraryChecks().then((c) => { if (active) setChecks(c); }).catch(() => {});
    load();
    const stop = subscribe('scanState', (/** @type {any} */ state) => { if (state.type === 'done') load(); });
    return () => { active = false; stop(); };
  }, []);

  if (!checks) return null;
  return html`
    <div class="flex flex-col gap-2 text-sm">
      <div class="flex flex-wrap items-center gap-x-3 text-text-muted" role="status">
        <span>${checks.last_checked_at
          ? t('checks.last', { when: formatRelativeTime(new Date(checks.last_checked_at)) })
          : t('checks.never')}</span>
        ${!checks.automatic && html`
          <span>${t('checks.automatic_off')}</span>
          ${hasPermission('settings:edit_scan') && html`
            <a href="/settings?section=scan" class="touch-min-h inline-flex items-center underline">${t('checks.settings')}</a>
          `}
        `}
      </div>
      ${checks.problems.length > 0 && html`
        <ul class="flex flex-col gap-2 rounded-md border border-warn/30 bg-warn/10 px-4 py-2">
          ${checks.problems.map((/** @type {any} */ p) => html`
            <li key=${`${p.source_id}-${p.reason}`} class="flex flex-wrap items-center gap-x-3 text-text">
              <span class="flex-1 min-w-0 break-words">${checkProblem(p, p.source_name)}</span>
              <a
                href=${p.series === 1 ? `/manga/${p.manga_id}` : `/?source_id=${p.source_id}`}
                class="touch-min-h inline-flex items-center underline shrink-0"
              >${p.series === 1 ? p.manga_name : t('checks.series', { count: p.series })}</a>
            </li>
          `)}
        </ul>
      `}
    </div>
  `;
}

/** @param {HTMLElement} mount */
export function mountLibraryChecks(mount) {
  render(html`<${LibraryChecks} />`, mount);
  return () => render(null, mount);
}
