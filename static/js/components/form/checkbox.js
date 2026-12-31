// @ts-check

import { h } from 'preact';
import htm from 'htm';

const html = htm.bind(h);

/**
 * @param {{
 *   label: any,
 *   checked: boolean,
 *   mixed?: boolean,
 *   onChange: (checked: boolean) => void,
 *   disabled?: boolean,
 *   class?: string,
 * }} props
 */
export function Checkbox({ label, checked, mixed = false, onChange, disabled = false, class: klass = '' }) {
  return html`
    <label class=${'kani-checkbox ' + klass}>
      <input
        type="checkbox"
        checked=${checked}
        indeterminate=${mixed}
        disabled=${disabled}
        onChange=${(/** @type {any} */ e) => onChange(e.target.checked)}
      />
      <span class="kani-checkbox__box" aria-hidden="true">
        <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2"
          stroke-linecap="round" stroke-linejoin="round"><path d=${mixed ? 'M3 6h6' : 'm2.5 6.5 2.5 2.5 4.5-5.5'}/></svg>
      </span>
      <span class="min-w-0">${label}</span>
    </label>
  `;
}
