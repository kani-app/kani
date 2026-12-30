// @ts-check
import { t } from './i18n.js';

/** @param {{ reason_key?: string } | null | undefined} candidate */
export function upgradeReasonText(candidate) {
  switch (candidate?.reason_key) {
    case 'upgrade.reason.preferred_scanlator': return t('upgrade.reason.preferred_scanlator');
    case 'upgrade.reason.more_pages': return t('upgrade.reason.more_pages');
    case 'upgrade.reason.source_downgraded': return t('upgrade.reason.source_downgraded');
    case 'upgrade.reason.resolution': return t('upgrade.reason.resolution');
    case 'upgrade.reason.colour': return t('upgrade.reason.colour');
    case 'upgrade.reason.encoder': return t('upgrade.reason.encoder');
    case 'upgrade.reason.bitrate': return t('upgrade.reason.bitrate');
    default: return t('upgrade.title');
  }
}
