// @ts-check
import { t } from './i18n.js';

const STATUSES = ['reading', 'on_hold', 'dropped', 'plan_to_read', 'completed', 'rereading'];

/** @returns {Array<{ value: string, label: string }>} */
export const readingStatusOptions = () => [
  { value: '', label: t('manga.tracker.status.untracked') },
  ...STATUSES.map((value) => ({ value, label: t(`manga.tracker.status.${value}`) })),
];
