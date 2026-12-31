// @ts-check

/**
 * Grid of manga card skeletons.
 * @param {number} count
 * @returns {string}
 */
export function skeletonGrid(count = 24) {
  return `<div class="manga-grid">${skeletonGridItems(count)}</div>`;
}

/**
 * Card skeletons for a grid element that already exists.
 * @param {number} count
 * @returns {string}
 */
export function skeletonGridItems(count = 24) {
  const card = `
    <div class="flex flex-col gap-2">
      <div class="skeleton w-full rounded-sm" style="aspect-ratio:2/3"></div>
      <div class="skeleton h-3 w-4/5 rounded"></div>
      <div class="skeleton h-3 w-3/5 rounded"></div>
    </div>`;
  return card.repeat(count);
}

/**
 * Grid of source card skeletons.
 * @param {number} count
 * @returns {string}
 */
export function skeletonSourceList(count = 6) {
  const card = `
    <div class="card flex flex-col gap-3">
      <div class="skeleton h-4 w-2/3 rounded"></div>
      <div class="skeleton h-3 w-1/2 rounded"></div>
      <div class="skeleton h-8 w-24 rounded-md"></div>
    </div>`;
  // The auto-fill track depends on viewport width and has no fixed grid token.
  return `<div class="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-4">${card.repeat(count)}</div>`;
}

/** @returns {string} */
export function skeletonSeries() {
  const bar = (/** @type {string} */ size) => `<div class="skeleton ${size} rounded"></div>`;
  const facts = ['h-4 w-3/4', 'h-4 w-1/2', 'h-4 w-2/3'].map(bar).join('');
  const rows = '<div class="flex items-center border-b border-border-subtle h-15"><div class="skeleton h-4 w-48 rounded"></div></div>'.repeat(10);
  return `
    <div class="max-w-page w-full mx-auto px-4 md:px-6 py-4 md:py-6 flex flex-col lg:flex-row gap-4 lg:gap-8">
      <div class="manga-rail w-full flex flex-col gap-4 lg:w-70 lg:shrink-0">
        <div class="series-top lg:hidden">
          <div class="skeleton rounded-xl aspect-[2/3]"></div>
          <div class="flex flex-col gap-2">${bar('h-6 w-full')}${facts}</div>
        </div>
        <div class="skeleton rounded-xl aspect-[2/3] hidden lg:block"></div>
        <div class="skeleton h-10 w-full rounded-md"></div>
      </div>
      <div class="flex-1 min-w-0 flex flex-col gap-3">
        <div class="hidden lg:block">${bar('h-9 w-80')}</div>
        <div class="flex flex-col">${rows}</div>
      </div>
    </div>`;
}

/**
 * Recent updates group skeletons.
 * @param {number} count
 * @returns {string}
 */
export function skeletonUpdateList(count = 8) {
  const row = `
    <div class="flex items-center gap-3 py-2 border-b border-border-subtle">
      <div class="skeleton w-10 h-15 rounded-sm shrink-0"></div>
      <div class="flex-1 flex flex-col gap-2">
        <div class="skeleton h-4 w-48 rounded"></div>
        <div class="skeleton h-3 w-32 rounded"></div>
      </div>
    </div>`;
  return `<div class="flex flex-col">${row.repeat(count)}</div>`;
}

/**
 * Settings source card skeletons.
 * @param {number} count
 * @returns {string}
 */
export function skeletonSettingsCards(count = 3) {
  const card = `
    <div class="card flex items-center justify-between gap-4">
      <div class="flex flex-col gap-2 flex-1 min-w-0">
        <div class="skeleton h-4 w-40 rounded"></div>
        <div class="skeleton h-3 w-24 rounded"></div>
      </div>
      <div class="skeleton h-5 w-10 rounded-full"></div>
    </div>`;
  return `<div class="flex flex-col gap-3">${card.repeat(count)}</div>`;
}

/**
 * Rows of label + value placeholders inside a single divided card,
 * e.g. a source health/status summary.
 * @param {number} count
 * @returns {string}
 */
export function skeletonKeyValueRows(count = 4) {
  const row = `
    <div class="flex items-center justify-between gap-4 py-3">
      <div class="skeleton h-4 w-32 rounded"></div>
      <div class="skeleton h-4 w-16 rounded"></div>
    </div>`;
  return `<div class="flex flex-col divide-y divide-border-subtle">${row.repeat(count)}</div>`;
}
