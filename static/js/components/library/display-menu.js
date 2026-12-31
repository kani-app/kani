// @ts-check

import { h } from 'preact';
import { useState, useEffect, useRef } from 'preact/hooks';
import htm from 'htm';
import { Icon } from '../icon.js';
import { iconEye } from '../../icons.js';
import { t } from '../../i18n.js';
import { renderPopover, useOutsideClose } from '../popover.js';
import { TileSizeSelect } from '../tile-size-select.js';

const html = htm.bind(h);

/**
 * @typedef {{
 *   tileSize: import('../../tile-size.js').TileSize,
 *   hideRead: boolean,
 *   hideCompleted: boolean,
 *   onTileSize: (size: import('../../tile-size.js').TileSize) => void,
 *   onChange: (change: { hideRead?: boolean, hideCompleted?: boolean }) => void,
 * }} DisplayProps
 */

/** @param {{ label: string, checked: boolean, onChange: (on: boolean) => void }} props */
function Toggle({ label, checked, onChange }) {
  return html`
    <label class="flex items-center justify-between gap-3 min-h-9 text-sm text-text cursor-pointer select-none">
      <span>${label}</span>
      <span class="kani-toggle">
        <input type="checkbox" class="kani-toggle__input" checked=${checked}
          onChange=${(/** @type {any} */ e) => onChange(e.target.checked)} />
        <span class="kani-toggle__track"></span>
      </span>
    </label>
  `;
}

/** @param {DisplayProps} props */
export function DisplayOptions({ tileSize, hideRead, hideCompleted, onTileSize, onChange }) {
  return html`
    <div class="flex flex-col gap-1">
      <div class="flex items-center justify-between gap-3 min-h-9 text-sm text-text">
        <span aria-hidden="true">${t('common.tile_size')}</span>
        <${TileSizeSelect} value=${tileSize} onChange=${onTileSize} class="w-28" />
      </div>
      <${Toggle} label=${t('library.hide_read')} checked=${hideRead}
        onChange=${(/** @type {boolean} */ on) => onChange({ hideRead: on })} />
      <${Toggle} label=${t('library.hide_completed')} checked=${hideCompleted}
        onChange=${(/** @type {boolean} */ on) => onChange({ hideCompleted: on })} />
    </div>
  `;
}

/** @param {DisplayProps} props */
export function DisplayMenu(props) {
  const [open, setOpen] = useState(false);
  const btnRef = useRef(/** @type {HTMLButtonElement|null} */ (null));
  const panelRef = useRef(/** @type {HTMLDivElement|null} */ (null));
  const hiding = Number(props.hideRead) + Number(props.hideCompleted);

  useEffect(() => {
    if (!open || !btnRef.current) { renderPopover(null); return; }
    const rect = btnRef.current.getBoundingClientRect();
    const width = 250;
    const left = Math.max(4, Math.min(rect.right - width, window.innerWidth - width - 4));

    renderPopover(html`
      <div
        ref=${panelRef}
        role="dialog"
        aria-label=${t('library.display')}
        class="px-3 py-2"
        style=${{
          position: 'fixed', top: rect.bottom + 4 + 'px', left: left + 'px', width: width + 'px',
          background: 'var(--color-surface)',
          border: '1px solid var(--color-border)',
          borderRadius: 'var(--radius-lg)',
          boxShadow: 'var(--shadow-popover)',
          zIndex: 'var(--z-popover)',
        }}
      >
        <${DisplayOptions} ...${props} />
      </div>
    `);
  }, [open, props.tileSize, props.hideRead, props.hideCompleted]);

  useOutsideClose(open, [btnRef, panelRef], () => setOpen(false));

  useEffect(() => () => renderPopover(null), []);

  return html`
    <button
      type="button"
      ref=${btnRef}
      class="input w-auto text-sm flex items-center gap-1.5 shrink-0"
      aria-haspopup="dialog"
      aria-expanded=${open}
      onClick=${() => setOpen(o => !o)}
    >
      <span class="icon-sm" aria-hidden="true"><${Icon} svg=${iconEye} /></span>
      <span>${t('library.display')}</span>
      ${hiding > 0 && html`<span class="nav-badge">${hiding}</span>`}
    </button>
  `;
}
