// @ts-check

import { h, render } from 'preact';
import { useState, useEffect, useMemo } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { Modal, mountIntoModalRoot, showConfirm } from '../modal.js';
import { Combobox } from '../combobox.js';
import { showApiError } from '../toast.js';
import { useBusy } from '../../hooks/use-busy.js';
import { iconPencil, iconRefresh } from '../../icons.js';
import { mkCard, mkRow, mkItem } from './_shared.js';
import { hasPermission } from '../../session.js';
import { getLocal, setLocal } from '../../utils.js';
import { subscribeJob } from '../../sse.js';
import { MANGA_STATUSES } from '../../manga-status.js';
import { t } from '../../i18n.js';

const html = htm.bind(h);


/** @param {{ status: string|null }} props */
function SaveStatus({ status }) {
  if (!status) return null;
  if (status === 'error') return html`<span class="text-xs text-danger">${t('manga.meta.save.error')}</span>`;
  if (status === 'saving') return html`<span class="text-xs text-text-muted">${t('manga.meta.save.saving')}</span>`;
  return html`<span class="text-xs text-accent">${t('manga.meta.save.saved')}</span>`;
}

/** @param {any} items @returns {string[]} */
const toNames = (items) => (items ?? []).map((/** @type {any} */ item) => item.name ?? item);

/** @param {any} d */
const sourceValues = (d) => ({
  local_name: d.source_name ?? '',
  local_description: d.source_description ?? '',
  local_status: d.source_status,
  authors: toNames(d.source_authors),
  artists: toNames(d.source_artists),
  tags: toNames(d.source_tags),
});

/** @param {any} d */
const currentValues = (d) => ({
  local_name: d.title ?? '',
  local_description: d.description ?? '',
  local_status: d.local_status ?? d.source_status,
  authors: toNames(d.authors),
  artists: toNames(d.artists),
  tags: toNames(d.tags),
});

const same = (/** @type {any} */ a, /** @type {any} */ b) => JSON.stringify(a) === JSON.stringify(b);

/**
 * @param {{
 *   onClose: () => void,
 *   dbId: number,
 *   details: any,
 *   onSaved: () => Promise<void>,
 * }} props
 */
function MetadataEditModal({ onClose, dbId, details, onSaved }) {
  const [authorOptions, setAuthorOptions] = useState(/** @type {Array<{id:number,name:string}>} */([]));
  const [artistOptions, setArtistOptions] = useState(/** @type {Array<{id:number,name:string}>} */([]));
  const [tagOptions, setTagOptions] = useState(/** @type {Array<{id:number,name:string}>} */([]));
  useEffect(() => {
    api.getFilterAuthors().then(setAuthorOptions).catch(() => {});
    api.getFilterArtists().then(setArtistOptions).catch(() => {});
    api.getFilterTags().then(setTagOptions).catch(() => {});
  }, []);

  const [source] = useState(() => sourceValues(details));
  const [saved, setSaved] = useState(() => currentValues(details));
  const [values, setValues] = useState(saved);
  const [cover, setCover] = useState(/** @type {File|'source'|null} */ (null));
  const [error, setError] = useState('');
  const { busy, run } = useBusy();

  const preview = useMemo(() => (cover instanceof File ? URL.createObjectURL(cover) : null), [cover]);
  useEffect(() => () => { if (preview) URL.revokeObjectURL(preview); }, [preview]);

  const changed = /** @type {Array<keyof typeof saved>} */ (Object.keys(saved))
    .filter(field => !same(values[field], saved[field]));
  const dirty = changed.length > 0 || cover !== null;

  /** @param {Partial<typeof saved>} patch */
  const set = (patch) => setValues(prev => ({ ...prev, ...patch }));

  async function save() {
    setError('');
    const next = { ...values, local_name: values.local_name.trim() || source.local_name };
    try {
      if (changed.length > 0) {
        await api.updateLocalMetadata(dbId, Object.fromEntries(
          changed.map(field => [field, same(next[field], source[field]) ? null : next[field]]),
        ));
        setSaved(next);
        setValues(next);
      }
      if (cover === 'source') await api.clearMangaCoverOverride(dbId);
      else if (cover) await api.uploadMangaCover(dbId, cover);
    } catch (e) {
      setError(/** @type {any} */ (e)?.message || t('manga.meta.save.error'));
      return;
    }
    await onSaved();
    onClose();
  }

  async function close() {
    if (busy) return;
    if (dirty && !await showConfirm(t('manga.meta.discard.body'), {
      title: t('manga.meta.discard.title'),
      confirmLabel: t('manga.meta.discard'),
      danger: true,
    })) return;
    onClose();
  }

  /** @param {Array<keyof typeof saved>} fields */
  const useSource = (...fields) => fields.some(field => !same(values[field], source[field])) && html`
    <button type="button" class="btn-ghost btn-sm shrink-0 text-xs text-text-muted" disabled=${busy}
      onClick=${() => set(Object.fromEntries(fields.map(field => [field, source[field]])))}>
      ${t('manga.meta.use_source')}
    </button>
  `;

  /** @param {string} key @param {any} labelFor @param {any} control */
  const heading = (key, labelFor, control) => html`
    <div class="flex items-center justify-between gap-2 min-h-8">
      <label class="text-sm font-semibold text-text" for=${labelFor}>${t(key)}</label>
      ${control}
    </div>
  `;

  const showsOwnCover = cover instanceof File || (cover === null && details.cover_overridden);

  return html`
    <${Modal} open=${true} onClose=${close} title=${t('manga.meta.title')} wide=${true}
      footer=${html`
        ${error && html`<p role="alert" class="text-sm text-danger mr-auto min-w-0">${error}</p>`}
        <button type="button" class="btn-ghost btn-sm" disabled=${busy} onClick=${onClose}>${t('common.cancel')}</button>
        <button type="button" class="btn-primary btn-sm" disabled=${busy || !dirty} onClick=${() => run(save)}>
          ${busy ? t('manga.meta.save.saving') : t('common.save')}
        </button>
      `}
    >
      <div class="flex flex-col lg:flex-row gap-6 lg:gap-8">

        <div class="flex flex-col gap-6 lg:w-52 lg:shrink-0">
          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.cover', null, showsOwnCover && html`
              <button type="button" class="btn-ghost btn-sm shrink-0 text-xs text-text-muted" disabled=${busy}
                onClick=${() => setCover(details.cover_overridden ? 'source' : null)}>
                ${t('manga.meta.use_source')}
              </button>
            `)}
            <div class="flex items-start gap-4 lg:flex-col">
              ${cover === 'source'
                ? html`<div class="w-20 h-30 lg:w-full lg:h-auto lg:aspect-[2/3] rounded-lg border border-border shrink-0 bg-surface-2"></div>`
                : html`<img
                    src=${preview ?? details.cover_url ?? api.getMangaCoverUrl(dbId, 'lg')}
                    alt=${t('manga.meta.cover')}
                    class="w-20 h-30 lg:w-full lg:h-auto lg:aspect-[2/3] object-cover rounded-lg border border-border shrink-0 bg-surface-2"
                    onError=${(/** @type {Event} */ e) => { /** @type {HTMLImageElement} */ (e.target).style.display = 'none'; }}
                  />`}
              <label class="btn-ghost btn-sm cursor-pointer lg:w-full">
                ${t('manga.meta.choose_image')}
                <input type="file" accept="image/*" class="sr-only" disabled=${busy}
                  onChange=${(/** @type {any} */ e) => { if (e.target.files?.[0]) setCover(e.target.files[0]); }} />
              </label>
            </div>
          </div>

          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.status', 'meta-status', useSource('local_status'))}
            <select id="meta-status" class="input w-full" value=${values.local_status} disabled=${busy}
              onChange=${(/** @type {any} */ e) => set({ local_status: Number(e.target.value) })}>
              ${MANGA_STATUSES.map((status, code) => html`
                <option key=${status} value=${code}>${t(`manga.status.${status}`)}</option>
              `)}
            </select>
          </div>
        </div>

        <div class="flex flex-col gap-6 flex-1 min-w-0">
          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.title', 'meta-title', useSource('local_name'))}
            <input id="meta-title" type="text" class="input w-full text-sm" value=${values.local_name} disabled=${busy}
              onInput=${(/** @type {any} */ e) => set({ local_name: e.target.value })} />
          </div>

          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.description', 'meta-description', useSource('local_description'))}
            <textarea id="meta-description" class="input w-full text-sm resize-y" rows="6"
              value=${values.local_description} disabled=${busy}
              onInput=${(/** @type {any} */ e) => set({ local_description: e.target.value })}
            ></textarea>
          </div>

          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.authors', null, useSource('authors'))}
            <${Combobox} options=${authorOptions} value=${values.authors} disabled=${busy}
              onChange=${(/** @type {string[]} */ authors) => set({ authors })}
              placeholder=${t('manga.meta.add_author')} creatable=${true} />
          </div>

          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.artists', null, useSource('artists'))}
            <${Combobox} options=${artistOptions} value=${values.artists} disabled=${busy}
              onChange=${(/** @type {string[]} */ artists) => set({ artists })}
              placeholder=${t('manga.meta.add_artist')} creatable=${true} />
          </div>

          <div class="flex flex-col gap-1.5">
            ${heading('manga.meta.field.tags', null, useSource('tags'))}
            <${Combobox} options=${tagOptions} value=${values.tags} disabled=${busy}
              onChange=${(/** @type {string[]} */ tags) => set({ tags })}
              placeholder=${t('manga.meta.add_tag')} creatable=${true} />
          </div>
        </div>

      </div>
    </${Modal}>
  `;
}

/**
 * @param {{ dbId: number, onRefreshed: () => Promise<void> }} props
 */
function RefreshRow({ dbId, onRefreshed }) {
  const [redownloadCover, setRedownloadCover] = useState(() => getLocal('kani.refreshOpts.cover') !== 'false');
  const [status, setStatus] = useState(/** @type {string|null} */(null));
  const isRefreshing = status === 'refreshing';

  /** @param {string|null} v */
  function flash(v) {
    setStatus(v);
    setTimeout(() => setStatus(null), 2500);
  }

  async function handleRefresh() {
    flash('refreshing');
    const fields = redownloadCover ? undefined : ['title', 'description', 'status', 'people', 'tags'];
    try {
      const { job_id } = await api.refreshManga(dbId, { fields, fetch_chapters: false });
      if (!job_id) {
        flash('error');
        return;
      }
      subscribeJob(job_id, {
        onComplete: async () => {
          await onRefreshed();
          flash('saved');
        },
        onFailed: (/** @type {any} */ data) => {
          flash('error');
          showApiError({ message: data?.message ?? t('manga.meta.refresh_failed') });
        },
      });
    } catch (e) {
      flash('error');
      showApiError(e);
    }
  }

  return html`
    <div class="flex items-center gap-3">
      <${SaveStatus} status=${isRefreshing ? null : status} />
      <label class="flex items-center gap-1.5 cursor-pointer select-none text-xs text-text-muted">
        <input type="checkbox" class="accent-accent" checked=${redownloadCover}
          onChange=${(/** @type {Event} */e) => {
            const v = /** @type {HTMLInputElement} */(e.target).checked;
            setRedownloadCover(v);
            setLocal('kani.refreshOpts.cover', String(v));
          }} />
        ${t('manga.meta.redownload_cover')}
      </label>
      <button type="button"
        class="btn-secondary btn-sm flex items-center gap-1"
        disabled=${isRefreshing}
        onClick=${handleRefresh}>
        <span class=${'icon-xs' + (isRefreshing ? ' icon-spin' : '')}
          dangerouslySetInnerHTML=${{ __html: iconRefresh }}></span>
        ${isRefreshing ? t('manga.meta.refreshing') : t('manga.meta.refresh')}
      </button>
    </div>
  `;
}

/**
 * Creates a compact "Edit metadata" row in the Manage tab that opens the modal on click.
 * @param {HTMLElement} containerEl
 * @param {{ dbId: number, details: () => any, onChanged: () => Promise<void> }} ctx
 */
export function mountMetadataPanel(containerEl, { dbId, details, onChanged }) {
  const card = mkCard();

  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'btn-ghost btn-sm flex items-center gap-2';
  btn.innerHTML = `<span class="icon-sm" style="display:inline-flex">${iconPencil}</span> ${t('manga.meta.edit')}`;

  btn.addEventListener('click', () => {
    let cleanup = /** @type {() => void} */(() => {});
    cleanup = mountIntoModalRoot(html`
      <${MetadataEditModal}
        dbId=${dbId}
        details=${details()}
        onSaved=${onChanged}
        onClose=${() => cleanup()}
      />
    `);
  });

  card.appendChild(mkItem(mkRow(
    t('manga.meta.row_label'),
    t('manga.meta.row_desc'),
    btn,
  )));

  if (hasPermission('library:refresh')) {
    const refreshHost = document.createElement('div');
    render(
      html`<${RefreshRow}
        dbId=${dbId}
        onRefreshed=${onChanged}
      />`,
      refreshHost,
    );
    card.appendChild(mkItem(mkRow(
      t('manga.meta.refresh_source'),
      t('manga.meta.refresh_tip'),
      refreshHost,
    )));
  }

  containerEl.appendChild(card);
}
