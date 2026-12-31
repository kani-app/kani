// @ts-check
import { t } from './i18n.js';

/** @param {string} foundAt @param {Date} [now] */
export function dayLabel(foundAt, now = new Date()) {
  const found = new Date(foundAt);
  const day = (/** @type {number} */ back) => new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).toDateString();
  if (found.toDateString() === day(0)) return t('updates.date.today');
  if (found.toDateString() === day(1)) return t('updates.date.yesterday');
  return found.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}
