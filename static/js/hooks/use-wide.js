// @ts-check
import { useEffect, useState } from 'preact/hooks';

const WIDE = '(min-width: 1024px)';
const PHONE = '(max-width: 767px)';

/**
 * @param {string} query
 * @returns {boolean}
 */
function useMedia(query) {
  const [matches, setMatches] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const media = window.matchMedia(query);
    const read = () => setMatches(media.matches);
    read();
    media.addEventListener('change', read);
    return () => media.removeEventListener('change', read);
  }, [query]);
  return matches;
}

/** @returns {boolean} */
export function useWide() {
  return useMedia(WIDE);
}

/** @returns {boolean} */
export function usePhone() {
  return useMedia(PHONE);
}
