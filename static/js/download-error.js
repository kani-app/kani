// @ts-check
import { t } from './i18n.js';

/** @typedef {{ kind?: string }} DownloadFailure */

/** @param {DownloadFailure | null | undefined} error */
export function downloadErrorText(error) {
  switch (error?.kind) {
    case 'network': return t('download.error.network');
    case 'rate_limited': return t('download.error.rate_limited');
    case 'not_found': return t('download.error.not_found');
    case 'auth_required': return t('download.error.auth_required');
    case 'source_changed': return t('download.error.source_changed');
    case 'damaged': return t('download.error.damaged');
    case 'storage_error': return t('download.error.storage');
    case 'parse_error':
    case 'extension_error': return t('download.error.extension');
    default: return t('chapter.status.failed');
  }
}

/** @param {DownloadFailure | null | undefined} error */
export function canRetryDownload(error) {
  return error?.kind !== 'not_found';
}
