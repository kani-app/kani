// @ts-check

import * as api from './api.js';
import { getState, setState, subscribe } from './cache.js';
import { hasPermission } from './session.js';
import { getLocal } from './utils.js';
import { t } from './i18n.js';

const SETTLE_MS = 400;

/** @param {{ type: string }} event */
const _changesCounts = (event) => event.type === 'state_snapshot'
  || event.type === 'new_chapters'
  || event.type === 'upgrades_found'
  || event.type === 'chapter_completed'
  || event.type === 'chapter_failed'
  || event.type === 'completed'
  || event.type === 'library_invalidated';

let _timer = /** @type {ReturnType<typeof setTimeout> | null} */ (null);

function _refresh() {
  if (_timer || !hasPermission('library:view')) return;
  _timer = setTimeout(async () => {
    _timer = null;
    try {
      setState('attention', await api.getAttention());
    } catch (e) {
      console.warn('[attention] counts not refreshed:', e);
    }
  }, SETTLE_MS);
}

function _paint() {
  const { new_chapters, upgrades } = getState('attention');
  const counts = {
    '/updates': getLocal('kani_disable_notifications') === 'true' ? 0 : new_chapters,
    '/upgrades': upgrades,
  };
  for (const [href, count] of Object.entries(counts)) {
    for (const link of document.querySelectorAll(`#nav a[href="${href}"], #bottom-nav a[href="${href}"]`)) {
      let badge = link.querySelector('.nav-badge');
      if (count === 0) {
        badge?.remove();
        continue;
      }
      if (!badge) {
        badge = document.createElement('span');
        badge.className = 'nav-badge';
        link.appendChild(badge);
      }
      badge.textContent = count > 99 ? '99+' : String(count);
      badge.setAttribute('aria-label', t('nav.badge', { count }));
    }
  }
}

export function startAttention() {
  window.addEventListener('kani:attention', _refresh);
  window.addEventListener('kani:sse', (/** @type {any} */ { detail }) => { if (_changesCounts(detail)) _refresh(); });
  subscribe('attention', _paint);
  _refresh();
}
