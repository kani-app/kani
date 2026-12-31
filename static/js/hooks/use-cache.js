// @ts-check
import { useEffect, useState } from 'preact/hooks';
import { getState, subscribe } from '../cache.js';

/**
 * @param {string} key
 * @returns {any}
 */
export function useCache(key) {
  const [value, setValue] = useState(() => getState(key));
  useEffect(() => {
    setValue(getState(key));
    return subscribe(key, setValue);
  }, [key]);
  return value;
}
