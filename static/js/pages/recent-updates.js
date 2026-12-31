// @ts-check

import { h, render } from 'preact';
import { useCallback, useEffect, useRef, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../api.js';
import { subscribe } from '../cache.js';
import { dayLabel } from '../day-label.js';
import { t } from '../i18n.js';
import { iconBookOpen } from '../icons.js';
import { scrollPageTop } from '../router.js';
import { getParam, replaceState as urlReplaceState } from '../url-params.js';
import { clearPageHeader, setPageHeader } from '../components/app-header.js';
import { EmptyState } from '../components/empty-state.js';
import { ErrorState } from '../components/error-state.js';
import { LibraryChecks } from '../components/library-checks.js';
import { finishLoading, startLoading } from '../components/page-loading-bar.js';
import { Pagination } from '../components/pagination.js';
import { skeletonUpdateList } from '../components/skeletons.js';
import { showApiError } from '../components/toast.js';
import { UpdatedSeriesRow } from '../components/updated-series.js';

const html = htm.bind(h);
const SKELETON_DELAY_MS = 150;

/** @typedef {import('../components/updated-series.js').UpdatedSeries} UpdatedSeries */

/** @param {UpdatedSeries[]} series */
function groupByDay(series) {
  /** @type {{ label: string, series: UpdatedSeries[] }[]} */
  const groups = [];
  for (const s of series) {
    const label = s.state === 'new' ? dayLabel(s.found_at) : t('updates.earlier');
    const last = groups[groups.length - 1];
    if (last?.label === label) last.series.push(s);
    else groups.push({ label, series: [s] });
  }
  return groups;
}

function UpdatesPage() {
  const [view, setView] = useState(() => ({
    page: Math.max(1, parseInt(getParam('page') ?? '1', 10) || 1),
    all: getParam('all') === '1',
  }));
  const [result, setResult] = useState(/** @type {{ series: UpdatedSeries[], has_next_page: boolean, total_pages: number } | null} */ (null));
  const [failed, setFailed] = useState(false);
  const [slow, setSlow] = useState(false);
  const [busy, setBusy] = useState(true);
  const request = useRef(/** @type {AbortController | null} */ (null));

  const load = useCallback(async () => {
    request.current?.abort();
    const mine = new AbortController();
    request.current = mine;
    setBusy(true);
    startLoading();
    try {
      const found = await api.getUpdates(view.page, !view.all, mine.signal);
      setResult(found);
      setFailed(false);
    } catch (e) {
      if (/** @type {any} */ (e)?.name === 'AbortError') return;
      setFailed(true);
    }
    finishLoading();
    setBusy(false);
  }, [view]);

  useEffect(() => {
    load();
    const stop = subscribe('libraryInvalidation', load);
    return () => { stop(); request.current?.abort(); };
  }, [load]);

  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), SKELETON_DELAY_MS);
    return () => clearTimeout(timer);
  }, []);

  const show = (/** @type {{ page?: number, all?: boolean }} */ change) => {
    const next = { ...view, page: 1, ...change };
    urlReplaceState({ ...(next.page > 1 && { page: next.page }), ...(next.all && { all: '1' }) });
    setView(next);
    scrollPageTop();
  };

  const nothingNew = view.page === 1 && !result?.series.some((s) => s.state === 'new');
  useEffect(() => {
    setPageHeader({
      crumbs: [{ label: t('updates.crumb') }],
      menu: [
        { label: t(view.all ? 'updates.menu.followed' : 'updates.menu.all'), action: () => show({ all: !view.all }) },
        {
          label: t('updates.dismiss_all'),
          disabled: nothingNew,
          action: async () => {
            try {
              await api.dismissUpdates(!view.all);
              await load();
            } catch (e) {
              showApiError(e);
            }
          },
        },
      ],
    });
  }, [load, nothingNew]);

  const groups = groupByDay(result?.series ?? []);
  let content = null;
  if (failed) {
    content = html`<${ErrorState} message=${t('updates.error.load_failed')} onRetry=${load} />`;
  } else if (!result) {
    content = slow && html`<div dangerouslySetInnerHTML=${{ __html: skeletonUpdateList(8) }} />`;
  } else if (groups.length === 0) {
    content = html`<${EmptyState}
      icon=${iconBookOpen}
      title=${t('updates.empty.title')}
      action=${view.all ? undefined : { label: t('updates.menu.all'), onClick: () => show({ all: true }) }}
    />`;
  } else {
    content = groups.map((group) => html`
      <section key=${group.label}>
        <h2 class="text-sm font-semibold text-text-muted mb-1">${group.label}</h2>
        <ul class="flex flex-col">
          ${group.series.map((s) => html`<${UpdatedSeriesRow} key=${s.manga_id} series=${s} onChange=${load} />`)}
        </ul>
      </section>
    `);
  }

  return html`
    <div class="page-body min-w-0">
      <div class="max-w-narrow mx-auto w-full flex flex-col gap-4">
        <${LibraryChecks} />
        <div class="flex flex-col gap-6" aria-live="polite" aria-busy=${busy}>${content}</div>
        ${result && !failed && (view.page > 1 || result.has_next_page) && html`
          <${Pagination}
            page=${view.page}
            hasNext=${result.has_next_page}
            total=${result.total_pages}
            onPageChange=${(/** @type {number} */ page) => show({ page })}
          />
        `}
      </div>
    </div>
  `;
}

/** @param {HTMLElement} container */
export async function init(container) {
  document.title = t('updates.page_title');
  container.classList.add('page-fixed');
  const host = document.createElement('div');
  host.className = 'max-w-page mx-auto w-full px-4 md:px-6 py-4 md:py-6 page-body-host page-col';
  container.replaceChildren(host);
  render(html`<${UpdatesPage} />`, host);
}

/** @param {HTMLElement} container */
export function destroy(container) {
  const host = container.firstElementChild;
  if (host) render(null, host);
  clearPageHeader();
  container.replaceChildren();
}
