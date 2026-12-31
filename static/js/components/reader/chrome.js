// @ts-check
import { h, render, Fragment } from 'preact';
import { useState } from 'preact/hooks';
import htm from 'htm';
import { t } from '../../i18n.js';
import { iconChevronLeft, iconChevronRight, iconSettings, iconX } from '../../icons.js';
import { chapterNumber } from './reader-screen.js';

const html = htm.bind(h);

/** @typedef {import('./reader-screen.js').NearbyChapter} NearbyChapter */

function IconButton({ icon, label, onClick }) {
  return html`
    <button class="btn-icon shrink-0" aria-label=${label} onClick=${onClick}
            dangerouslySetInnerHTML=${{ __html: icon }}></button>`;
}

/** @param {{ title?: string, detail?: string }} props */
function TwoLines({ title, detail }) {
  return html`
    <div class="flex-1 min-w-0">
      <p class="text-sm font-medium text-text truncate">${title}</p>
      ${detail ? html`<p class="text-xs text-text-muted truncate">${detail}</p>` : null}
    </div>`;
}

function mergingIsland(container, renderFn) {
  let _props = {};
  return {
    update(/** @type {object} */ next = {}) {
      _props = { ..._props, ...next };
      render(renderFn(_props), container);
    },
  };
}

/**
 * @param {HTMLElement} container
 * @param {{ onBack: () => void, onMenu: () => void }} deps
 */
export function createTopBar(container, { onBack, onMenu }) {
  return mergingIsland(container, ({ title, detail, ready = false }) => html`
    <${Fragment}>
      <${IconButton} icon=${iconChevronLeft} label=${t('reader.end.list')} onClick=${onBack} />
      <${TwoLines} title=${title} detail=${detail} />
      ${ready ? html`<${IconButton} icon=${iconSettings} label=${t('reader.settings.title')} onClick=${onMenu} />` : null}
    <//>`);
}

/** @param {{ chapter: NearbyChapter | null, side: 'left' | 'right', forward: boolean, onOpen: (id: number) => void }} props */
function ChapterStep({ chapter, side, forward, onOpen }) {
  const chevron = html`<span class="icon-md" dangerouslySetInnerHTML=${{ __html: side === 'left' ? iconChevronLeft : iconChevronRight }}></span>`;
  const kind = t(forward ? 'reader.next_chapter' : 'reader.previous_chapter');
  const label = chapter ? `${kind}, ${chapterNumber(chapter)}` : kind;
  return html`
    <button class="btn-ghost touch-min shrink-0 px-1 gap-1 tabular-nums" aria-label=${label} disabled=${!chapter}
            onClick=${() => chapter && onOpen(chapter.id)}>
      ${side === 'left' ? chevron : null}
      <span aria-hidden="true">${chapter ? chapter.number : ''}</span>
      ${side === 'right' ? chevron : null}
    </button>`;
}

/** @param {{ page: number, total: number, onPage: (page: number) => void }} props */
function PageCount({ page, total, onPage }) {
  const [editing, setEditing] = useState(false);
  if (!editing) {
    return html`
      <button class="btn-ghost touch-min shrink-0 px-1 text-xs text-text-muted tabular-nums"
              aria-label=${t('reader.jump_to_page')} onClick=${() => setEditing(true)}>
        ${page + 1} / ${total}
      </button>`;
  }
  const commit = (/** @type {any} */ e) => {
    setEditing(false);
    onPage(Math.max(0, Math.min(total - 1, (Number(e.currentTarget.value) || page + 1) - 1)));
  };
  return html`
    <input type="number" min="1" max=${total} defaultValue=${page + 1} aria-label=${t('reader.jump_to_page')}
           class="no-spinners w-12 text-xs text-center text-text tabular-nums bg-transparent border-b border-accent outline-none"
           ref=${(/** @type {HTMLInputElement | null} */ el) => el?.select()}
           onBlur=${() => setEditing(false)}
           onKeyDown=${(/** @type {any} */ e) => { if (e.key === 'Enter') commit(e); else if (e.key === 'Escape') setEditing(false); }} />`;
}

/** @param {{ page: number, total: number, rtl: boolean, onPage: (page: number) => void }} props */
function PageSlider({ page, total, rtl, onPage }) {
  const [dragged, setDragged] = useState(/** @type {number | null} */ (null));
  const shown = dragged ?? page;
  return html`
    <${Fragment}>
      <input type="range" min="0" max=${total - 1} value=${shown} dir=${rtl ? 'rtl' : 'ltr'}
             class="flex-1 min-w-0 accent-accent h-1.5 cursor-pointer"
             aria-label=${t('reader.page')} aria-valuetext=${t('reader.page_of', { page: shown + 1, total })}
             onInput=${(/** @type {any} */ e) => setDragged(Number(e.currentTarget.value))}
             onChange=${(/** @type {any} */ e) => { setDragged(null); onPage(Number(e.currentTarget.value)); }}
             onPointerUp=${(/** @type {any} */ e) => e.currentTarget.blur()} />
      <${PageCount} page=${shown} total=${total} onPage=${onPage} />
    <//>`;
}

/**
 * @param {HTMLElement} container
 * @param {{ onOpen: (id: number) => void, onPage: (page: number) => void }} deps
 */
export function createBottomBar(container, { onOpen, onPage }) {
  return mergingIsland(container, ({ previous = null, next = null, rtl = false, page = 0, total = 0 }) => html`
    <${Fragment}>
      <${ChapterStep} side="left" forward=${rtl} chapter=${rtl ? next : previous} onOpen=${onOpen} />
      ${total > 0 ? html`<${PageSlider} page=${page} total=${total} rtl=${rtl} onPage=${onPage} />` : html`<span class="flex-1"></span>`}
      <${ChapterStep} side="right" forward=${!rtl} chapter=${rtl ? previous : next} onOpen=${onOpen} />
    <//>`);
}

/**
 * @param {HTMLElement} container
 * @param {{ onClose: () => void }} deps
 */
export function createSidePanelHeader(container, { onClose }) {
  return mergingIsland(container, ({ title, detail }) => html`
    <${Fragment}>
      <${TwoLines} title=${title} detail=${detail} />
      <${IconButton} icon=${iconX} label=${t('reader.aria.close_menu')} onClick=${onClose} />
    <//>`);
}

/**
 * @param {HTMLElement} container
 * @param {{ onSelect: (id: number) => void }} deps
 */
export function createChapterNav(container, { onSelect }) {
  return mergingIsland(container, ({ chapters = [], currentId }) => (chapters.length ? html`
    <div class="p-3 border-b border-border">
      <select class="input text-sm w-full" aria-label=${t('reader.chapter')}
              onChange=${(/** @type {any} */ e) => onSelect(Number(e.currentTarget.value))}>
        ${chapters.map((ch) => html`<option value=${ch.id} selected=${ch.id === currentId}>${ch.title}</option>`)}
      </select>
    </div>` : null));
}
