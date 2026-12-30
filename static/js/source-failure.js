// @ts-check
import { t } from './i18n.js';

/**
 * @param {string} operation
 * @param {string} problem
 */
function during(operation, problem) {
  switch (operation) {
    case 'popular': return t('source.failure.popular', { problem });
    case 'search': return t('source.failure.search', { problem });
    case 'details': return t('source.failure.details', { problem });
    case 'chapters': return t('source.failure.chapters', { problem });
    case 'pages': return t('source.failure.pages', { problem });
    case 'filters': return t('source.failure.filters', { problem });
    default: return problem;
  }
}

/**
 * @param {{ last_error_kind?: string|null, last_error_operation?: string|null, last_error_message?: string|null }} health
 */
export function sourceFailure(health) {
  if (!health.last_error_kind) return '';
  const problem = health.last_error_kind === 'empty'
    ? t('source.failure.empty')
    : health.last_error_message ?? t('source.failure.unexpected');
  return during(health.last_error_operation ?? '', problem);
}
