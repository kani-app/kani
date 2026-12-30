// @ts-check

import { h, render } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';
import htm from 'htm';
import * as api from '../../api.js';
import { showApiError } from '../toast.js';
import { t } from '../../i18n.js';

const html = htm.bind(h);
const SAVE_DELAY_MS = 500;

/**
 * @typedef {{ dbId: number, note: string, onSaved: (note: string) => void }} NotesProps
 */

/** @param {NotesProps} props */
function Notes({ dbId, note, onSaved }) {
  const [status, setStatus] = useState(/** @type {'saved'|'failed'|null} */ (null));
  const unsaved = useRef(/** @type {string|null} */ (null));
  const timer = useRef(/** @type {ReturnType<typeof setTimeout>|undefined} */ (undefined));

  async function save() {
    clearTimeout(timer.current);
    const text = unsaved.current;
    if (text === null) return;
    unsaved.current = null;
    onSaved(text);
    try {
      await api.updateMangaNotes(dbId, text);
      setStatus('saved');
    } catch (e) {
      unsaved.current ??= text;
      setStatus('failed');
      showApiError(e);
    }
  }
  useEffect(() => () => { save(); }, []);

  return html`
    <textarea class="input w-full text-sm resize-y min-h-24 p-3" aria-label=${t('manga.details.notes.section')}
      defaultValue=${note} placeholder=${t('manga.details.notes.placeholder')}
      onInput=${(/** @type {any} */ e) => {
        unsaved.current = e.target.value;
        setStatus(null);
        clearTimeout(timer.current);
        timer.current = setTimeout(save, SAVE_DELAY_MS);
      }}
      onBlur=${save}
    ></textarea>
    ${status && html`
      <span role="status" class=${'text-xs ' + (status === 'saved' ? 'text-text-muted' : 'text-danger')}>
        ${status === 'saved' ? t('manga.details.notes.saved') : t('manga.details.notes.failed')}
      </span>
    `}
  `;
}

/** @param {HTMLElement} host @param {NotesProps} props @returns {() => void} */
export function mountNotes(host, props) {
  render(html`<${Notes} ...${props} />`, host);
  return () => render(null, host);
}
