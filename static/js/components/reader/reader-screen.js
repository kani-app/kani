// @ts-check
import { h } from 'preact';
import htm from 'htm';
import { Icon } from '../icon.js';
import { iconSpinner, iconWarning } from '../../icons.js';
import { formatChapterTitle } from '../../chapter.js';
import { t } from '../../i18n.js';

const html = htm.bind(h);

/** @typedef {{ id: number, number: number, title?: string | null, volume?: number | null, page_count?: number | null }} NearbyChapter */
/**
 * @typedef {{
 *   manga_id: number, manga_title: string, number: number, title: string | null,
 *   download_error: { kind: string } | null, previous: NearbyChapter | null, next: NearbyChapter | null,
 * }} Place
 */
/** @typedef {{ label: string, onClick: () => void }} Action */

/**
 * @param {{
 *   cover?: string | null, busy?: boolean, broken?: boolean, over?: string,
 *   title: string, detail?: string, primary?: Action | null, others?: (Action | null | false | undefined)[],
 * }} props
 */
export function ReaderScreen({ cover, busy = false, broken = false, over, title, detail, primary, others = [] }) {
  const more = /** @type {Action[]} */ (others.filter(Boolean));
  return html`
    <section class="reader-screen">
      ${cover ? html`<img class="reader-screen__cover" src=${cover} alt="" />` : null}
      ${busy ? html`<span class="icon-2xl text-accent"><${Icon} svg=${iconSpinner} /></span>` : null}
      ${broken ? html`<span class="icon-2xl text-warn"><${Icon} svg=${iconWarning} /></span>` : null}
      <div class="flex flex-col gap-1">
        ${over ? html`<p class="text-sm text-text-muted">${over}</p>` : null}
        <h2 class="text-xl font-semibold text-text">${title}</h2>
        ${detail ? html`<p class="text-sm text-text-muted">${detail}</p>` : null}
      </div>
      <div class="reader-screen__actions">
        ${primary ? html`<button class="btn-primary" onClick=${primary.onClick}>${primary.label}</button>` : null}
        ${more.length ? html`
          <div class="flex gap-2">
            ${more.map((a) => html`<button class="btn-secondary flex-1 min-w-0" onClick=${a.onClick}>${a.label}</button>`)}
          </div>` : null}
      </div>
    </section>`;
}

/** @param {NearbyChapter} chapter */
export const chapterNumber = (chapter) => formatChapterTitle({ number: chapter.number });

/** @param {NearbyChapter} chapter */
function extent({ volume, page_count: pages }) {
  return [
    volume != null && t('reader.end.volume', { volume }),
    pages && t(pages === 1 ? 'reader.end.page' : 'reader.end.pages', { n: pages }),
  ].filter(Boolean).join(' · ');
}

/**
 * @param {{
 *   cover: string | null, here: NearbyChapter, previous: NearbyChapter | null, next: NearbyChapter | null,
 *   onOpen: (id: number) => void, onList: () => void, onLibrary: () => void,
 * }} props
 */
export function EndScreen({ cover, here, previous, next, onOpen, onList, onLibrary }) {
  const back = previous && { label: chapterNumber(previous), onClick: () => onOpen(previous.id) };
  const list = { label: t('reader.end.list'), onClick: onList };
  if (!next) {
    return h(ReaderScreen, {
      cover,
      title: t('reader.end.done'),
      detail: t('reader.end.newest', { chapter: chapterNumber(here) }),
      primary: list,
      others: [back, { label: t('nav.library'), onClick: onLibrary }],
    });
  }
  return h(ReaderScreen, {
    cover,
    over: t('reader.end.next'),
    title: formatChapterTitle(next),
    detail: extent(next),
    primary: { label: t('reader.end.read', { chapter: chapterNumber(next) }), onClick: () => onOpen(next.id) },
    others: [back, list],
  });
}

/** @param {{ label: string, onRetry: () => void }} props */
export function PageFailed({ label, onRetry }) {
  return html`
    <div class="reader-screen">
      <p class="text-sm text-text">${label}</p>
      <button class="btn-secondary" onClick=${onRetry}>${t('common.retry')}</button>
    </div>`;
}
