// @ts-check
import { h } from 'preact';
import { useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { useBusy } from '../../hooks/use-busy.js';
import { t } from '../../i18n.js';
import { iconDownload, iconRefresh, iconX } from '../../icons.js';
import { navigate } from '../../router.js';
import { hasPermission } from '../../session.js';
import { AddResult } from '../add-result.js';
import { Icon } from '../icon.js';
import { showConfirm } from '../modal.js';
import { showApiError, showToast } from '../toast.js';
import { restoreSeries } from '../trash-series.js';

const html = htm.bind(h);

/** @typedef {{ chapter_id: number, chapter_number: number, last_page: number, started: boolean }} Next */

/**
 * @typedef {{
 *   dbId: number,
 *   sid: number,
 *   mangaId: string,
 *   existingDbId: number | null,
 *   hasUnread: () => boolean,
 *   onDownloadAll: () => Promise<void>,
 *   onCancelAll: () => Promise<void>,
 *   onScan: () => Promise<{ new_chapters: number }>,
 * }} SeriesActions
 */

/** @param {{ wide: boolean, icon: string, label: string, disabled: boolean, onClick: () => void }} props */
const SideAction = ({ wide, icon, label, disabled, onClick }) => html`
  <button
    type="button"
    class=${wide ? 'btn-secondary btn-sm flex-1' : 'btn-secondary series-actions__icon'}
    aria-label=${wide ? undefined : label}
    disabled=${disabled}
    onClick=${onClick}
  >
    <span class="icon-sm" aria-hidden="true"><${Icon} svg=${icon} /></span>
    ${wide && label}
  </button>
`;

/** @param {{ next: Next | null | undefined, read: number, wide: boolean, actions: SeriesActions }} props */
export function LibraryActions({ next, read, wide, actions }) {
  const reading = useBusy();
  const downloading = useBusy();
  const cancelling = useBusy();
  const scanning = useBusy();

  const open = () => reading.run(async () => {
    try {
      const target = await api.getContinueReading(actions.dbId);
      if (target) navigate(`/reader/${target.chapter_id}${target.last_page > 0 ? `?page=${target.last_page}` : ''}`);
      else if (actions.hasUnread()) showToast(t('manga.header.no_pref_chapters'), { type: 'warning' });
      else showToast(t('manga.header.all_read'));
    } catch (e) {
      showApiError(e);
    }
  });
  const scan = () => scanning.run(async () => {
    try {
      const { new_chapters: count } = await actions.onScan();
      showToast(
        count > 0 ? t('manga.header.scan.found', { count, s: count !== 1 ? 's' : '' }) : t('manga.header.scan.none'),
        { type: count > 0 ? 'success' : 'info' },
      );
    } catch (e) {
      showApiError(e);
    }
  });

  let label = t('manga.header.read');
  if (next) {
    const chapter = `Ch. ${next.chapter_number}`;
    label = t(next.started || next.last_page > 0 ? 'manga.header.continue_chapter' : 'manga.header.start_chapter', { chapter });
  } else if (next === null) {
    label = t(read > 0 ? 'manga.header.up_to_date' : 'manga.header.start_reading');
  }

  return html`
    <div class=${`series-actions${wide ? ' series-actions--wide' : ''}`}>
      <button type="button" class=${`btn-primary ${wide ? 'w-full' : 'flex-1'}`} disabled=${reading.busy} onClick=${open}>${label}</button>
      <div class="flex gap-2">
        ${hasPermission('chapter:download') && (downloading.busy
          ? html`<${SideAction} wide=${wide} icon=${iconX} label=${t('manga.header.cancel_all')} disabled=${cancelling.busy}
              onClick=${() => cancelling.run(() => actions.onCancelAll().catch(showApiError))} />`
          : html`<${SideAction} wide=${wide} icon=${iconDownload} label=${t('manga.header.download_all')} disabled=${false}
              onClick=${() => downloading.run(() => actions.onDownloadAll().catch(showApiError))} />`)}
        ${hasPermission('library:refresh') && html`
          <${SideAction} wide=${wide} icon=${iconRefresh} label=${t('manga.header.scan')} disabled=${scanning.busy} onClick=${scan} />
        `}
      </div>
    </div>
  `;
}

/** @param {{ source: string, actions: SeriesActions }} props */
export function AddActions({ source, actions }) {
  const { sid, mangaId } = actions;
  const [entry, setEntry] = useState(actions.existingDbId);
  const [added, setAdded] = useState(/** @type {{ dbId: number, problem: any } | null} */ (null));
  const [alike, setAlike] = useState(/** @type {any[] | null} */ (null));
  const { busy, run } = useBusy();

  const keep = (/** @type {number} */ id) => { setAlike(null); setEntry(id); };
  const save = async (/** @type {boolean} */ anyway) => {
    const { db_id, last_check } = await api.saveToLibrary(sid, mangaId, anyway);
    setAdded({ dbId: db_id, problem: last_check ?? null });
    keep(db_id);
  };
  const restore = async (/** @type {{ manga_id: number, title: string }} */ { manga_id, title }) => {
    const wanted = await showConfirm(t('trash.confirm.restore', { title }), {
      title: t('trash.action.restore'),
      confirmLabel: t('trash.action.restore'),
    });
    if (wanted) await restoreSeries([{ id: manga_id, title }], { onRestored: () => keep(manga_id) });
  };
  const add = (/** @type {boolean} */ anyway) => run(async () => {
    try {
      await save(anyway);
    } catch (/** @type {any} */ e) {
      if (e?.status === 409 && e?.suggestions) setAlike(e.suggestions);
      else if (e?.code === 'in_trash') await restore(e.body);
      else showApiError(e);
    }
  });

  if (entry) {
    return html`
      <div class="flex flex-col gap-3">
        <a class="btn-primary w-full text-center" href=${`/manga/${entry}`}>${t('manga.header.go_to_entry')}</a>
        ${added && html`<${AddResult} dbId=${added.dbId} source=${source} problem=${added.problem} />`}
      </div>
    `;
  }
  if (!hasPermission('library:add')) return null;
  return html`
    <div class="flex flex-col gap-3">
      <button type="button" class="btn-primary w-full" disabled=${busy || !!alike} onClick=${() => add(false)}>
        ${t('manga.header.add_to_library')}
      </button>
      ${alike && html`
        <div class="p-3 rounded-lg bg-surface-2 border border-border-subtle text-sm flex flex-col gap-2" role="group"
          aria-label=${t('manga.header.duplicate.title')}>
          <p class="font-medium text-warn">${t('manga.header.duplicate.title')}</p>
          ${alike.slice(0, 3).map((s) => html`
            <div key=${s.id} class="flex items-center justify-between gap-2">
              <a href=${`/manga/${s.id}`} class="text-text-muted underline underline-offset-2 decoration-border hover:text-accent truncate">${s.name}</a>
              <span class="text-text-muted text-xs shrink-0">
                ${[
                  s.source_name,
                  t('manga.header.duplicate.match', { percent: Math.round(s.similarity * 100) }),
                  s.author_match && t('manga.header.duplicate.author'),
                ].filter(Boolean).join(' · ')}
              </span>
            </div>
          `)}
          <div class="flex gap-2 pt-1">
            <button type="button" class="btn-primary btn-sm" disabled=${busy} onClick=${() => add(true)}>${t('manga.header.duplicate.add_anyway')}</button>
            <button type="button" class="btn-secondary btn-sm" onClick=${() => setAlike(null)}>${t('common.cancel')}</button>
          </div>
        </div>
      `}
    </div>
  `;
}
