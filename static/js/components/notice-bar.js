// @ts-check

/** @param {HTMLElement} notice */
export function mountNotice(notice) {
  document.querySelector('#app .app-header')?.after(notice);
}
