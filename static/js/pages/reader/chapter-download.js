// @ts-check

/** Silence from a download this long means asking the server outright. */
const STALL_MS = 20000;

/** @typedef {'completed'|'failed'|'cancelled'|'aborted'} DownloadOutcome */
/** @typedef {{ status: string, totalPages: number, completedPages: number }} Progress */

/**
 * Asks for a chapter and settles once its download does.
 *
 * @param {{
 *   requestDownload: () => Promise<unknown>,
 *   isDownloaded: () => Promise<boolean>,
 *   getProgress: () => Progress | undefined,
 *   onProgressChange: (fn: () => void) => () => void,
 *   show: (progress: Progress | null) => void,
 *   signal: AbortSignal,
 *   stallMs?: number,
 * }} deps
 * @returns {Promise<DownloadOutcome>}
 */
export function awaitChapterDownload({
  requestDownload, isDownloaded, getProgress, onProgressChange, show, signal, stallMs = STALL_MS,
}) {
  return new Promise((resolve) => {
    let done = false;
    let restarted = false;
    let timer = /** @type {any} */ (null);
    let unsubscribe = () => {};

    /** @param {DownloadOutcome} outcome */
    const finish = (outcome) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      unsubscribe();
      resolve(outcome);
    };

    /** @returns {Promise<'started'|'queued'|'refused'>} */
    const request = async () => {
      try {
        await requestDownload();
        return 'started';
      } catch (err) {
        return /** @type {any} */ (err)?.status === 409 ? 'queued' : 'refused';
      }
    };

    // A chapter waiting in the queue, or whose download ended unannounced, sends no events.
    const checkIn = async () => {
      if (await isDownloaded()) { finish('completed'); return; }
      if (done) return;
      const answer = await request();
      if (answer === 'refused' || (answer === 'started' && restarted)) { finish('failed'); return; }
      if (answer === 'started') restarted = true;
      waitForNews();
    };

    const waitForNews = () => {
      clearTimeout(timer);
      if (!done) timer = setTimeout(checkIn, stallMs);
    };

    const update = () => {
      if (done) return;
      const progress = getProgress();
      if (!progress) return;
      const { status } = progress;
      if (status === 'completed' || status === 'failed' || status === 'cancelled') {
        finish(status);
        return;
      }
      waitForNews();
      show(progress);
    };

    signal.addEventListener('abort', () => finish('aborted'), { once: true });
    show(null);
    waitForNews();
    unsubscribe = onProgressChange(update);
    request().then((answer) => {
      if (answer === 'refused') finish('failed');
      else update();
    });
  });
}
