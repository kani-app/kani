// @ts-check

import { h, render } from 'preact';
import { useState, useEffect, useRef } from 'preact/hooks';
import htm from 'htm';
import { getState, subscribe } from '../cache.js';
import { hasPermission } from '../session.js';
import { iconBell, iconDownload, iconRefresh } from '../icons.js';
import { Icon } from './icon.js';
import { t } from '../i18n.js';
import { useOutsideClose } from './popover.js';
const html = htm.bind(h);

/** @param {any} attention */
function problems({ failed_downloads, unchecked_series }) {
  return [
    {
      count: hasPermission('chapter:download') ? failed_downloads : 0,
      href: '/downloads?tab=history',
      icon: iconDownload,
      text: t('notifications.failed', { count: failed_downloads, s: failed_downloads === 1 ? '' : 's' }),
    },
    {
      count: hasPermission('library:refresh') ? unchecked_series : 0,
      href: '/updates',
      icon: iconRefresh,
      text: t('notifications.unchecked', { count: unchecked_series }),
    },
  ].filter(({ count }) => count > 0);
}

function NotificationsPanel() {
  const [open, setOpen] = useState(false);
  const [attention, setAttention] = useState(getState('attention'));
  const wrapRef = useRef(/** @type {HTMLDivElement | null} */ (null));

  useEffect(() => subscribe('attention', setAttention), []);
  useOutsideClose(open, [wrapRef], () => setOpen(false));

  const items = problems(attention);

  return html`
    <div class="relative" ref=${wrapRef}>
      <button
        type="button"
        class=${'touch-min relative inline-flex items-center justify-center w-9 h-9 rounded-full transition-colors focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-offset-2 focus-visible:ring-offset-bg focus-visible:outline-none ' + (items.length === 0 ? 'text-text-muted hover:bg-surface-2' : 'text-accent hover:bg-accent/10')}
        aria-label=${items.length > 0 ? t('notifications.btn.unread', { count: items.length }) : t('notifications.btn.label')}
        aria-expanded=${open}
        onClick=${() => setOpen(v => !v)}
      >
        <${Icon} svg=${iconBell} />
        ${items.length > 0 && html`
          <span class="absolute -top-1 -right-1 min-w-5 h-5 px-1 flex items-center justify-center text-2xs font-bold bg-accent text-on-accent rounded-full">
            ${items.length}
          </span>
        `}
      </button>

      ${open && html`
        <div class="absolute top-full right-0 mt-2 w-80 bg-surface border border-border rounded-xl shadow-lg z-50 overflow-hidden">
          ${items.length === 0
            ? html`<p class="p-4 text-sm text-text-muted">${t('notifications.empty')}</p>`
            : html`
              <ul class="divide-y divide-border-subtle">
                ${items.map(({ href, icon, text }) => html`
                  <li key=${href}>
                    <a
                      href=${href}
                      class="touch-min-h flex items-center gap-3 px-4 py-3 text-sm text-text hover:bg-surface-2 transition-colors"
                      onClick=${() => setOpen(false)}
                    >
                      <span class="shrink-0 icon-sm text-danger"><${Icon} svg=${icon} /></span>
                      <span class="flex-1 min-w-0">${text}</span>
                    </a>
                  </li>
                `)}
              </ul>
            `}
        </div>
      `}
    </div>
  `;
}

/**
 * Mount the notifications panel into a container.
 * @param {HTMLElement} container
 */
export function mountNotificationsPanel(container) {
  render(html`<${NotificationsPanel} />`, container);
}
