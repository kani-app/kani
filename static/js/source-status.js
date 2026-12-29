// @ts-check

import * as api from './api.js';
import { showConfirm } from './components/modal.js';
import { hasPermission } from './session.js';
import { t } from './i18n.js';

/** @type {Record<string, { label: string, tone: string }>} */
const STATUS = {
  on: { label: 'source.status.on', tone: 'bg-success/20 text-success' },
  off: { label: 'source.status.off', tone: 'bg-surface-2 text-text-muted' },
  needs_approval: { label: 'source.status.needs_approval', tone: 'bg-warn/20 text-warn' },
  failed: { label: 'source.status.failed', tone: 'bg-danger/20 text-danger' },
};

/** @param {string} status */
export function sourceStatusBadge(status) {
  const { label, tone } = STATUS[status] ?? STATUS.off;
  return { label: t(label), tone };
}

/**
 * @param {{ id?: number, status?: string } | null | undefined} result
 * @param {string} name
 */
export async function offerApproval(result, name) {
  if (result?.id == null || result.status !== 'needs_approval') return;
  if (!hasPermission('source:install')) return;
  const approved = await showConfirm(t('source.approve.message', { name }), {
    title: t('source.approve.title'),
    confirmLabel: t('source.approve.action'),
  });
  if (approved) await api.approveUnrestricted(result.id);
}
