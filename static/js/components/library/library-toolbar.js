// @ts-check

import { h } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import htm from 'htm';
import { iconChevronDown, iconSliders, iconX } from '../../icons.js';
import { t } from '../../i18n.js';
import { activeFilters, cleared } from '../../library-filters.js';
import { MANGA_STATUSES } from '../../manga-status.js';
import { useWide } from '../../hooks/use-wide.js';
import { Combobox } from '../combobox.js';
import { SearchInput } from '../form/search-input.js';
import { Select } from '../form/select.js';
import { Icon } from '../icon.js';
import { Modal } from '../modal.js';
import { DisplayMenu, DisplayOptions } from './display-menu.js';
import { SavedSearches } from './saved-searches.js';

const html = htm.bind(h);

const SEARCH_DELAY_MS = 300;

/**
 * @typedef {import('../../library-filters.js').LibraryFilters} LibraryFilters
 * @typedef {import('../../library-filters.js').FilterName} FilterName
 * @typedef {{ id: number, name: string }} Option
 * @typedef {{ tags: Option[], authors: Option[], artists: Option[], sources: Option[] }} FilterOptions
 * @typedef {{
 *   filters: LibraryFilters,
 *   options: FilterOptions,
 *   sort: string,
 *   tileSize: import('../../tile-size.js').TileSize,
 *   matching: number | null,
 *   onFilters: (change: Partial<LibraryFilters>) => void,
 *   onSort: (sort: string) => void,
 *   onTileSize: (size: import('../../tile-size.js').TileSize) => void,
 *   onApplySaved: (queryJson: string) => void,
 *   getSavedQuery: () => Record<string, any>,
 * }} ToolbarProps
 */

const sortOptions = () => [
  { value: 'updated_desc', label: t('library.sort.updated_desc') },
  { value: 'updated_asc', label: t('library.sort.updated_asc') },
  { value: 'name_asc', label: t('library.sort.name_asc') },
  { value: 'name_desc', label: t('library.sort.name_desc') },
  { value: 'added_desc', label: t('library.sort.added_desc') },
  { value: 'added_asc', label: t('library.sort.added_asc') },
  { value: 'score_desc', label: t('library.sort.score_desc') },
  { value: 'score_asc', label: t('library.sort.score_asc') },
  { value: 'last_read_desc', label: t('library.sort.last_read_desc') },
];

const readingStatuses = () => [
  t('library.reading_status.reading'),
  t('library.reading_status.on_hold'),
  t('library.reading_status.dropped'),
  t('library.reading_status.plan_to_read'),
  t('library.reading_status.completed'),
  t('library.reading_status.rereading'),
];

/**
 * @param {FilterName} name
 * @param {LibraryFilters} filters
 * @param {FilterOptions} options
 * @returns {string}
 */
function filterLabel(name, filters, options) {
  const called = (/** @type {Option[]} */ list, /** @type {string} */ kind) =>
    list.find((option) => option.id === filters[name])?.name ?? kind;
  switch (name) {
    case 'status': return t(`manga.status.${filters.status}`);
    case 'readingStatus':
      return t('library.filter.reading_status', { status: readingStatuses()[filters.readingStatus ?? 0] ?? '' });
    case 'tag': return called(options.tags, t('library.filter.tag'));
    case 'author': return called(options.authors, t('library.filter.author'));
    case 'artist': return called(options.artists, t('library.filter.artist'));
    case 'source': return called(options.sources, t('library.filter.source'));
    case 'hideRead': return t('library.hide_read');
    case 'hideCompleted': return t('library.hide_completed');
  }
}

/** @param {{ value: string, onSearch: (text: string) => void }} props */
function LibrarySearch({ value, onSearch }) {
  const [text, setText] = useState(value);
  const timer = useRef(/** @type {ReturnType<typeof setTimeout> | undefined} */ (undefined));

  useEffect(() => {
    setText((typed) => (typed.trim() === value ? typed : value));
  }, [value]);
  useEffect(() => () => clearTimeout(timer.current), []);

  return html`<${SearchInput}
    value=${text}
    placeholder=${t('library.search.placeholder')}
    ariaLabel=${t('library.search.aria')}
    onInput=${(/** @type {string} */ typed) => {
      setText(typed);
      clearTimeout(timer.current);
      timer.current = setTimeout(() => onSearch(typed.trim()), SEARCH_DELAY_MS);
    }}
  />`;
}

/** @param {{ filters: LibraryFilters, options: FilterOptions, onFilters: ToolbarProps['onFilters'] }} props */
function FilterFields({ filters, options, onFilters }) {
  return html`
    <${Select}
      class="w-full"
      options=${[
        { value: '', label: t('library.status.all') },
        ...MANGA_STATUSES.map((status) => ({ value: status, label: t(`manga.status.${status}`) })),
      ]}
      value=${filters.status ?? ''}
      ariaLabel=${t('library.status.aria')}
      onChange=${(/** @type {string} */ v) => onFilters({ status: v || null })}
    />
    <${Select}
      class="w-full"
      options=${[
        { value: '', label: t('library.reading_status.all') },
        ...readingStatuses().map((label, i) => ({ value: String(i), label })),
      ]}
      value=${filters.readingStatus != null ? String(filters.readingStatus) : ''}
      ariaLabel=${t('library.reading_status.aria')}
      onChange=${(/** @type {string} */ v) => onFilters({ readingStatus: v ? Number(v) : null })}
    />
    <${Combobox} options=${options.tags} value=${filters.tag} placeholder=${t('library.filter.all_tags')}
      onChange=${(/** @type {number | null} */ tag) => onFilters({ tag })} />
    <${Combobox} options=${options.authors} value=${filters.author} placeholder=${t('library.filter.author')}
      onChange=${(/** @type {number | null} */ author) => onFilters({ author })} />
    <${Combobox} options=${options.artists} value=${filters.artist} placeholder=${t('library.filter.artist')}
      onChange=${(/** @type {number | null} */ artist) => onFilters({ artist })} />
    <${Combobox} options=${options.sources} value=${filters.source} placeholder=${t('library.filter.source')}
      onChange=${(/** @type {number | null} */ source) => onFilters({ source })} />
  `;
}

/** @param {ToolbarProps} props */
export function LibraryToolbar(props) {
  const { filters, options, sort, tileSize, matching, onFilters, onSort, onTileSize } = props;
  const wide = useWide();
  const [open, setOpen] = useState(false);
  const active = activeFilters(filters);
  const inPanel = wide ? active.filter((name) => !name.startsWith('hide')) : active;

  const sortSelect = (/** @type {string} */ width) => html`<${Select}
    class=${width}
    options=${sortOptions()}
    value=${sort}
    ariaLabel=${t('library.sort.aria')}
    onChange=${onSort}
  />`;
  const display = {
    tileSize, hideRead: filters.hideRead, hideCompleted: filters.hideCompleted, onTileSize, onChange: onFilters,
  };
  const heading = (/** @type {string} */ text) => html`<h3 class="eyebrow mt-3 first:mt-0">${text}</h3>`;

  return html`
    <div class="flex items-center gap-2">
      <div class="flex-1 min-w-0"><${LibrarySearch} value=${filters.search} onSearch=${(/** @type {string} */ search) => onFilters({ search })} /></div>
      ${wide ? html`
        <button type="button" class="input w-auto flex items-center gap-2 text-sm shrink-0"
          aria-haspopup="dialog" aria-expanded=${open} onClick=${() => setOpen(true)}>
          <span>${t('library.filters')}</span>
          ${inPanel.length > 0 && html`<span class="nav-badge">${inPanel.length}</span>`}
          <span class="icon-sm text-text-muted" aria-hidden="true"><${Icon} svg=${iconChevronDown} /></span>
        </button>
        ${sortSelect('shrink-0')}
        <${DisplayMenu} ...${display} />
      ` : html`
        <button type="button" class="input library-options" aria-label=${t('library.options')}
          aria-haspopup="dialog" aria-expanded=${open} onClick=${() => setOpen(true)}>
          <span class="icon-sm" aria-hidden="true"><${Icon} svg=${iconSliders} /></span>
          ${inPanel.length > 0 && html`<span class="library-options__count">${inPanel.length}</span>`}
        </button>
      `}
    </div>

    ${(active.length > 0 || filters.search) && html`
      <div class="flex flex-wrap items-center gap-2 min-h-8" role="group" aria-label=${t('library.filters')}>
        <span class="text-sm font-medium text-text mr-1" role="status">
          ${matching != null && t('library.matching', { count: matching })}
        </span>
        ${active.map((name) => {
          const label = filterLabel(name, filters, options);
          return html`
            <button key=${name} type="button" class="chip" aria-label=${t('library.filter.remove', { filter: label })}
              onClick=${() => onFilters(cleared([name]))}>
              <span class="truncate max-w-48">${label}</span>
              <span class="icon-xs shrink-0" aria-hidden="true"><${Icon} svg=${iconX} /></span>
            </button>
          `;
        })}
        ${active.length > 0 && html`
          <button type="button" class="btn-ghost btn-sm" onClick=${() => onFilters(cleared())}>${t('common.clear')}</button>
        `}
      </div>
    `}

    <${Modal} open=${open} title=${wide ? t('library.filters') : t('library.options')} onClose=${() => setOpen(false)}>
      <div class="flex flex-col gap-2">
        ${!wide && html`
          ${heading(t('library.sort.aria'))}
          ${sortSelect('w-full')}
          ${heading(t('library.filters'))}
        `}
        <${FilterFields} filters=${filters} options=${options} onFilters=${onFilters} />
        <div class="flex items-center gap-2">
          <${SavedSearches} getCurrentFilters=${props.getSavedQuery} onApply=${props.onApplySaved} />
        </div>
        ${!wide && html`
          ${heading(t('library.display'))}
          <${DisplayOptions} ...${display} />
        `}
      </div>
    <//>
  `;
}
