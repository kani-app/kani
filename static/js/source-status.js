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

/**
 * Runs an install, and repeats it once the user confirms a change of author.
 * @template T
 * @param {(confirmAuthor?: string) => Promise<T>} install
 * @returns {Promise<T | null>} null when the user declined
 */
export async function confirmingAuthor(install) {
  try {
    return await install();
  } catch (e) {
    const body = /** @type {any} */ (e)?.body;
    if (body?.code !== 'author_changed') throw e;
    const offered = body.offered_author === 'unsigned'
      ? t('source.author_changed.unsigned')
      : t('source.author_changed.signed', { key: body.offered_author });
    const confirmed = await showConfirm(
      t(body.current_author ? 'source.author_changed.message' : 'source.author_changed.message_unrecorded', { name: body.source, offered }),
      {
        title: t('source.author_changed.title'),
        confirmLabel: t('source.author_changed.action'),
        danger: true,
      },
    );
    return confirmed ? install(body.offered_author) : null;
  }
}
