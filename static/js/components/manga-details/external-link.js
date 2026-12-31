// @ts-check
import { t } from '../../i18n.js';
import { escapeHtml, setLocal } from '../../utils.js';

/** @param {string} url */
export function showExternalLinkDialog(url) {
  const overlay = document.createElement('div');
  overlay.className = 'fixed inset-0 bg-scrim z-modal flex items-center justify-center p-4';

  const dialog = document.createElement('div');
  dialog.className = 'bg-surface rounded-xl p-6 max-w-sm w-full shadow-xl flex flex-col gap-4';
  dialog.innerHTML = `
    <div class="flex flex-col gap-1">
      <h3 class="text-base font-semibold text-text">${t('manga.header.external_link.title')}</h3>
      <p class="text-sm text-text-muted">${t('manga.header.external_link.body')}</p>
      <p class="text-sm text-accent break-all">${escapeHtml(url)}</p>
    </div>
    <label class="flex items-center gap-2 text-sm text-text-muted cursor-pointer select-none">
      <input type="checkbox" class="js-dont-ask accent-accent" />
      ${t('manga.header.external_link.dont_ask')}
    </label>
    <div class="flex gap-2 justify-end">
      <button type="button" class="btn-ghost btn-sm js-cancel">${t('common.cancel')}</button>
      <button type="button" class="btn-primary btn-sm js-continue">${t('manga.header.external_link.open')}</button>
    </div>
  `;
  overlay.appendChild(dialog);

  const close = () => overlay.remove();
  overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });
  dialog.querySelector('.js-cancel')?.addEventListener('click', close);
  dialog.querySelector('.js-continue')?.addEventListener('click', () => {
    if (/** @type {HTMLInputElement} */ (dialog.querySelector('.js-dont-ask')).checked) {
      setLocal('kani_skip_external_warning', 'true');
    }
    window.open(url, '_blank', 'noopener,noreferrer');
    close();
  });

  document.body.appendChild(overlay);
  /** @type {HTMLButtonElement|null} */ (dialog.querySelector('.js-continue'))?.focus();
}
