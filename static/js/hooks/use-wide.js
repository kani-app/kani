// @ts-check
import { useEffect, useState } from 'preact/hooks';

const query = () => window.matchMedia('(min-width: 1024px)');

/** @returns {boolean} */
export function useWide() {
  const [wide, setWide] = useState(() => query().matches);
  useEffect(() => {
    const media = query();
    const read = () => setWide(media.matches);
    read();
    media.addEventListener('change', read);
    return () => media.removeEventListener('change', read);
  }, []);
  return wide;
}
