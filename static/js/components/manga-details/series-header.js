// @ts-check
import { h } from 'preact';
import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { useWide } from '../../hooks/use-wide.js';
import { t } from '../../i18n.js';
import { navigate } from '../../router.js';
import { escapeHtml, formatRelativeTime, getLocal } from '../../utils.js';
import { createCoverImage } from '../cover-image.js';
import { openCover } from './cover-lightbox.js';
import { showExternalLinkDialog } from './external-link.js';
import { AddActions, LibraryActions } from './series-actions.js';
import { SeriesChips } from './series-chips.js';
import { buildSourceMetaUrl } from './source-search.js';

const html = htm.bind(h);

/** @typedef {{ id?: number, name: string }} Named */
/** @typedef {import('./series-actions.js').SeriesActions} SeriesActions */
/** @typedef {import('./series-actions.js').Next} Next */

/** @param {{ item: Named, sid: number, local: string | null, kind: 'Author' | 'Artist' | 'Tag', class?: string }} props */
function MetaLink({ item, sid, local, kind, class: className = 'series-link' }) {
  if (local) return html`<a class=${className} href=${`/?${local}=${item.id}`}>${item.name}</a>`;
  const search = (/** @type {Event} */ e) => {
    e.preventDefault();
    buildSourceMetaUrl(sid, item.name, kind).then(navigate);
  };
  return html`<a class=${className} href=${`/source/${sid}?q=${encodeURIComponent(item.name)}`} onClick=${search}>${item.name}</a>`;
}

/** @param {Named[]} authors @param {Named[]} artists */
function credits(authors, artists) {
  const drew = new Set(artists.map((a) => a.name));
  const wrote = new Set(authors.map((a) => a.name));
  return [
    { people: authors.filter((a) => drew.has(a.name)), role: null, kind: /** @type {const} */ ('Author'), param: 'author_id' },
    { people: authors.filter((a) => !drew.has(a.name)), role: 'manga.header.role.story', kind: /** @type {const} */ ('Author'), param: 'author_id' },
    { people: artists.filter((a) => !wrote.has(a.name)), role: 'manga.header.role.art', kind: /** @type {const} */ ('Artist'), param: 'artist_id' },
  ].filter((line) => line.people.length > 0);
}

/** @param {any[]} nodes */
const dotted = (nodes) => nodes.filter(Boolean).map((node, i) => html`${i > 0 && ' · '}${node}`);

/** @param {{ info: any, source: any, sid: number, isLocal: boolean }} props */
function Facts({ info, source, sid, isLocal }) {
  const lines = credits(info?.authors ?? [], info?.artists ?? []);
  const status = info?.status?.toLowerCase();
  const { chapters = 0, read = 0, downloaded = 0 } = info?.progress ?? {};
  const added = info?.added_at && !Number.isNaN(new Date(info.added_at).getTime());
  return html`
    <div class="series-facts">
      ${lines.map(({ people, role, kind, param }) => html`
        <p>
          ${people.map((item, i) => html`${i > 0 && ', '}<${MetaLink} item=${item} sid=${sid} local=${isLocal ? param : null} kind=${kind} />`)}
          ${role && html` <span class="series-facts__role">${t(role)}</span>`}
        </p>
      `)}
      <p>
        ${dotted([
          isLocal && source?.id && html`<a class="series-link" href=${`/source/${source.id}`}>${source.name}</a>`,
          status && status !== 'unknown' && html`<a class="series-link" href=${`/?status=${status}`}>${status[0].toUpperCase() + status.slice(1)}</a>`,
        ])}
      </p>
      ${isLocal && chapters > 0 && html`
        <p>${dotted([
          t('series.counts.read', { read, chapters }),
          downloaded > 0 && t('series.counts.downloaded', { count: downloaded }),
        ])}</p>
      `}
      ${isLocal && added && html`<p>${t('series.added', { when: formatRelativeTime(info.added_at) })}</p>`}
    </div>
  `;
}

/** @param {{ info: any, reading: boolean, onReading: (on: boolean) => void }} props */
function Description({ info, reading, onReading }) {
  const text = useRef(/** @type {HTMLDivElement | null} */ (null));
  const [long, setLong] = useState(false);
  const source = info.description_html ?? `<p>${escapeHtml(info.description)}</p>`;

  useLayoutEffect(() => {
    const el = text.current;
    if (!el) return;
    el.innerHTML = source;
    for (const link of el.querySelectorAll('a[href]')) {
      link.classList.add('text-accent', 'underline', 'decoration-accent/50', 'hover:decoration-accent');
      link.setAttribute('target', '_blank');
      link.setAttribute('rel', 'noopener noreferrer');
    }
    setLong(el.scrollHeight > el.clientHeight + 2);
  }, [source]);

  const click = (/** @type {MouseEvent} */ e) => {
    const link = e.target instanceof Element ? e.target.closest('a[href]') : null;
    if (!link) {
      if (long && !reading) onReading(true);
    } else if (getLocal('kani_skip_external_warning') !== 'true') {
      e.preventDefault();
      showExternalLinkDialog(/** @type {HTMLAnchorElement} */ (link).href);
    }
  };
  return html`
    <div class="flex flex-col gap-1.5 min-h-0 page-fill">
      <div
        id="manga-description"
        ref=${text}
        class=${`text-sm text-text-muted leading-relaxed rail-desc${long ? '' : ' rail-desc--short'}`}
        onClick=${click}
      ></div>
      ${long && html`
        <button
          type="button"
          class="touch-min-h inline-flex items-center text-xs text-text-muted underline underline-offset-2 decoration-border hover:text-accent self-start shrink-0 py-1"
          aria-expanded=${reading}
          aria-controls="manga-description"
          onClick=${() => onReading(!reading)}
        >${t(reading ? 'manga.header.show_less' : 'manga.header.show_more')}</button>
      `}
    </div>
  `;
}

/** @param {{ url: string | null, title: string }} props */
function Cover({ url, title }) {
  const slot = useRef(/** @type {HTMLButtonElement | null} */ (null));
  useLayoutEffect(() => {
    slot.current?.replaceChildren(createCoverImage({ url, alt: title }));
  }, [url, title]);
  return html`
    <div class="rail-cover-box">
      <button
        type="button"
        ref=${slot}
        class="rail-cover-slot rounded-xl overflow-hidden bg-surface-2 cursor-pointer shadow-card"
        disabled=${!url}
        onClick=${() => slot.current && url && openCover(slot.current, url, title)}
      ></button>
    </div>
  `;
}

/** @param {{ info: any }} props */
const Title = ({ info }) => html`<h1 class="series-title">${info?.title ?? ''}</h1>`;

/** @param {{ info: any, isLocal: boolean, dbId: number }} props */
export function SeriesHead({ info, isLocal, dbId }) {
  if (!useWide()) return null;
  return html`<${Title} info=${info} />${isLocal && html`<${SeriesChips} dbId=${dbId} />`}`;
}

/**
 * @param {{
 *   info: any,
 *   source: any,
 *   isLocal: boolean,
 *   next: Next | null | undefined,
 *   actions: SeriesActions,
 * }} props
 */
export function SeriesRail({ info, source, isLocal, next, actions }) {
  const wide = useWide();
  const root = useRef(/** @type {HTMLDivElement | null} */ (null));
  const [reading, setReading] = useState(false);
  const { dbId, sid } = actions;

  const title = info?.title ?? '';
  const cover = info?.cover_url ?? info?.cover_image_url ?? (isLocal ? api.getMangaCoverUrl(dbId, 'lg') : null);
  const fits = () => !!getComputedStyle(document.documentElement).getPropertyValue('--grid-fit').trim();
  const changeReading = (/** @type {boolean} */ on) => {
    setReading(on);
    if (on && !fits()) {
      requestAnimationFrame(() => root.current?.querySelector('.rail-desc')?.scrollIntoView({ block: 'start', behavior: 'smooth' }));
    }
  };

  const facts = html`<${Facts} info=${info} source=${source} sid=${sid} isLocal=${isLocal} />`;
  const buttons = isLocal
    ? html`<${LibraryActions} next=${next} read=${info?.progress?.read ?? 0} wide=${wide} actions=${actions} />`
    : html`<${AddActions} source=${source?.name ?? ''} actions=${actions} />`;
  const about = html`
    ${(info?.description_html || info?.description) && html`
      <${Description} key="about" info=${info} reading=${reading} onReading=${changeReading} />
    `}
    ${info?.tags?.length > 0 && !(reading && wide && fits()) && html`
      <div class="flex flex-wrap gap-2 shrink-0">
        ${info.tags.map((/** @type {Named} */ tag) => html`
          <${MetaLink} key=${tag.name} item=${tag} sid=${sid} local=${isLocal ? 'tag_id' : null} kind="Tag" class="chip text-xs" />
        `)}
      </div>
    `}
  `;

  return html`
    <div ref=${root} class=${`series-rail page-fill${reading ? ' rail--reading' : ''}`}>
      ${wide
        ? html`
          <${Cover} url=${cover} title=${title} />
          ${buttons}
          <div class="rail-meta-panel">${!(reading && fits()) && facts}${about}</div>
        `
        : html`
          <div class="series-top">
            <${Cover} url=${cover} title=${title} />
            <div class="min-w-0 flex flex-col gap-1.5"><${Title} info=${info} />${facts}</div>
          </div>
          ${isLocal && html`<${SeriesChips} dbId=${dbId} />`}
          ${buttons}
          ${about}
        `}
    </div>
  `;
}
