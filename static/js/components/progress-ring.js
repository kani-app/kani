// @ts-check
import { h } from 'preact';
import htm from 'htm';

const html = htm.bind(h);
const AROUND = 75.4;

/** @param {{ share: number, label: string }} props */
export function ProgressRing({ share, label }) {
  const known = share > 0;
  return html`
    <svg class=${`w-4 h-4 ${known ? '-rotate-90' : 'dl-ring-spin'}`} viewBox="0 0 32 32" role="img" aria-label=${label}>
      <circle cx="16" cy="16" r="12" fill="none" stroke="currentColor" stroke-width="4" opacity="0.25" />
      <circle
        cx="16" cy="16" r="12" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"
        class="progress-ring__done"
        stroke-dasharray=${known ? String(AROUND) : '56.5 18.9'}
        stroke-dashoffset=${known ? String(AROUND * (1 - share)) : undefined}
      />
    </svg>
  `;
}
