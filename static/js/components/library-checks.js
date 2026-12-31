// @ts-check

import { h } from 'preact';
import { useEffect, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { hasPermission } from '../session.js';
import { subscribe } from '../cache.js';
import { t } from '../i18n.js';
import { formatRelativeTime } from '../utils.js';
import { useBusy } from '../hooks/use-busy.js';
import { useCache } from '../hooks/use-cache.js';
import { iconChevronDown, iconRefresh, iconWarning } from '../icons.js';
import { Icon } from './icon.js';
import { showApiError } from './toast.js';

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

function ScanButton() {
  const scan = useCache('scanState');
  const { busy, run } = useBusy();
  const running = scan.type === 'running';
  const share = running && scan.total > 0 ? Math.round((scan.completed / scan.total) * 100) : 0;
  const start = () => run(async () => {
    try {
      await api.scanMangaMultiple('all');
    } catch (e) {
      showApiError(e);
    }
  });
  return html`
    <button type="button" class="btn-secondary btn-sm flex items-center gap-2 shrink-0" disabled=${busy || running} onClick=${start}>
      <span class=${`icon-sm shrink-0 ${running ? 'animate-spin' : ''}`}><${Icon} svg=${iconRefresh} /></span>
      <span>${running ? (share > 0 ? `${share}%` : t('library.scanning')) : t('checks.scan')}</span>
    </button>
  `;
}

/** @param {{ problems: any[] }} props */
function Problems({ problems }) {
  const [open, setOpen] = useState(false);
  const box = 'rounded-md border border-border bg-surface px-4 text-text';
  const list = html`
    <ul class="flex flex-col">
      ${problems.map((p) => html`
        <li key=${`${p.source_id}-${p.reason}`} class="flex flex-wrap items-center gap-x-3 py-2">
          <span class="flex-1 min-w-0 break-words">${checkProblem(p, p.source_name)}</span>
          <a
            href=${p.series === 1 ? `/manga/${p.manga_id}` : `/?source_id=${p.source_id}`}
            class="touch-min-h inline-flex items-center underline shrink-0"
          >${p.series === 1 ? p.manga_name : t('checks.series', { count: p.series })}</a>
        </li>
      `)}
    </ul>
  `;
  const warning = html`<span class="icon-sm shrink-0 text-warn"><${Icon} svg=${iconWarning} /></span>`;
  if (problems.length === 1) {
    return html`<div class=${`${box} flex items-center gap-3`}>${warning}<div class="flex-1 min-w-0">${list}</div></div>`;
  }
  return html`
    <div class=${box}>
      <button
        type="button"
        class="w-full min-h-11 flex items-center gap-3 text-left"
        aria-expanded=${open}
        onClick=${() => setOpen((o) => !o)}
      >
        ${warning}
        <span class="flex-1 min-w-0">${t('checks.problems', { count: problems.length })}</span>
        <span class=${`icon-sm shrink-0 text-text-muted transition-transform ${open ? 'rotate-180' : ''}`}><${Icon} svg=${iconChevronDown} /></span>
      </button>
      ${open && html`<div class="border-t border-border-subtle">${list}</div>`}
    </div>
  `;
}

export function LibraryChecks() {
  const [checks, setChecks] = useState(/** @type {any} */ (null));

  useEffect(() => {
    let active = true;
    const load = () => api.getLibraryChecks().then((c) => { if (active) setChecks(c); }).catch(() => {});
    load();
    const stop = subscribe('scanState', (/** @type {any} */ state) => { if (state.type === 'done') load(); });
    return () => { active = false; stop(); };
  }, []);

  if (!checks) return html`<div class="min-h-9" />`;
  return html`
    <div class="flex flex-col gap-2 text-sm">
      <div class="flex items-center gap-3 min-h-9">
        <div class="flex-1 min-w-0 flex flex-wrap items-center gap-x-3 text-text-muted" role="status">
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
        ${hasPermission('library:refresh') && html`<${ScanButton} />`}
      </div>
      ${checks.problems.length > 0 && html`<${Problems} problems=${checks.problems} />`}
    </div>
  `;
}
