// @ts-check
import { h, render } from 'preact';
import { ReaderScreen } from './reader-screen.js';
import { t } from '../../i18n.js';

/** @param {HTMLElement} container */
export function createDownloadOverlay(container) {
  /** @param {import('./reader-screen.js').ReaderScreen extends (props: infer P) => any ? P : never} props */
  function show(props) {
    container.classList.remove('hidden');
    render(h(ReaderScreen, props), container);
  }

  /** @param {{ progress: { totalPages: number, completedPages: number } | null, onList: () => void }} opts */
  function showLoading({ progress, onList }) {
    show({
      busy: true,
      title: progress ? t('reader.dl.loading') : t('reader.dl.waiting'),
      detail: progress && progress.totalPages > 0
        ? t('reader.dl.progress', { completed: progress.completedPages, total: progress.totalPages })
        : undefined,
      others: [{ label: t('reader.end.list'), onClick: onList }],
    });
  }

  function hide() {
    render(null, container);
    container.classList.add('hidden');
  }

  return { show, showLoading, hide };
}
