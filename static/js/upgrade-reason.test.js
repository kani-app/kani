import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

import { t } from './i18n.js';
import { upgradeReasonText } from './upgrade-reason.js';

test('every reason the server can give for an upgrade is shown as a sentence', () => {
  const sources = ['../../kani-core/src/quality.rs', '../../kani-app/src/service/quality.rs']
    .map((path) => readFileSync(new URL(path, import.meta.url), 'utf8'));
  const keys = new Set(sources.join('').match(/upgrade\.reason\.[a-z_]+/g));
  keys.delete('upgrade.reason.unmeasured');
  assert.equal(keys.size, 7);
  for (const reason_key of keys) {
    const text = upgradeReasonText({ reason_key });
    assert.notEqual(text, t('upgrade.title'), reason_key);
    assert.doesNotMatch(text, /upgrade\.reason/, reason_key);
  }
});
