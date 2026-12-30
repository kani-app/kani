// @ts-check

import * as api from '../api.js';
import { t } from '../i18n.js';
import { showConfirm } from './modal.js';
import { showApiError, showToast } from './toast.js';

const UNDO_MS = 10000;

/** @typedef {Array<{ id: number, title: string }>} SeriesList */

/**
 * @param {SeriesList} series
 * @param {(series: { id: number, title: string }) => Promise<unknown>} action
 */
async function forEachSeries(series, action) {
  /** @type {SeriesList} */
  const done = [];
  let error = null;
  for (const one of series) {
    try {
      await action(one);
      done.push(one);
    } catch (e) {
      error = e;
    }
  }
  if (error) showApiError(error);
  return done;
}

const askToMove = (/** @type {SeriesList} */ series) => series.length === 1
  ? t('trash.confirm.move.one', { title: series[0].title })
  : t('trash.confirm.move.other', { count: series.length });

const saidMoved = (/** @type {SeriesList} */ series) => series.length === 1
  ? t('trash.toast.moved.one', { title: series[0].title })
  : t('trash.toast.moved.other', { count: series.length });

const saidRestored = (/** @type {SeriesList} */ series) => series.length === 1
  ? t('trash.toast.restored.one', { title: series[0].title })
  : t('trash.toast.restored.other', { count: series.length });

/**
 * @param {SeriesList} series
 * @param {{ onRestored?: () => unknown }} [opts]
 */
export async function restoreSeries(series, { onRestored } = {}) {
  const restored = await forEachSeries(series, (one) => api.untrashManga(one.id));
  if (restored.length === 0) return false;
  showToast(saidRestored(restored), { type: 'success' });
  await onRestored?.();
  return true;
}

/**
 * @param {SeriesList} series
 * @param {{ onTrashed: () => unknown, onRestored: () => unknown }} opts
 */
export async function trashSeries(series, { onTrashed, onRestored }) {
  const confirmed = await showConfirm(askToMove(series), {
    title: t('trash.action.move'),
    confirmLabel: t('trash.action.move'),
    danger: true,
  });
  if (!confirmed) return;
  const trashed = await forEachSeries(series, (one) => api.deleteManga(one.id));
  if (trashed.length === 0) return;
  showToast(saidMoved(trashed), {
    duration: UNDO_MS,
    action: { label: t('common.undo'), onClick: () => restoreSeries(trashed, { onRestored }) },
  });
  await onTrashed();
}
