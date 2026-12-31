// @ts-check

/**
 * @param {HTMLElement} el
 * @param {string} url
 * @param {string} alt
 */
export function openCover(el, url, alt) {
  const rect = el.getBoundingClientRect();
  const overlay = document.createElement('div');
  overlay.className = 'fixed inset-0 z-top flex items-center justify-center';
  overlay.style.cssText = 'background:rgba(0,0,0,0);transition:background var(--motion-slow) ease'; // audit-ignore: cover lightbox backdrop (animated, theme-independent)

  const img = document.createElement('img');
  img.src = url;
  img.alt = alt;
  img.className = 'shadow-2xl object-contain';
  img.style.cssText = `position:fixed;top:${rect.top}px;left:${rect.left}px;width:${rect.width}px;height:${rect.height}px;border-radius:0.75rem;object-fit:contain;`;
  overlay.appendChild(img);
  document.body.appendChild(overlay);

  img.getBoundingClientRect();
  img.style.transition = `top 280ms var(--motion-ease), left 280ms var(--motion-ease), width 280ms var(--motion-ease), height 280ms var(--motion-ease), border-radius 280ms ease`;
  overlay.style.background = 'rgba(0,0,0,0.6)'; // audit-ignore: cover lightbox scrim

  const vw = window.innerWidth, vh = window.innerHeight;
  const maxW = vw * 0.9, maxH = vh * 0.9;
  const scale = Math.min(maxW / rect.width, maxH / rect.height, 3);
  const newW = rect.width * scale, newH = rect.height * scale;
  img.style.top = ((vh - newH) / 2) + 'px';
  img.style.left = ((vw - newW) / 2) + 'px';
  img.style.width = newW + 'px';
  img.style.height = newH + 'px';
  img.style.borderRadius = '1rem';

  const close = () => {
    overlay.style.background = 'rgba(0,0,0,0)'; /* audit-ignore: animated cover backdrop */
    img.style.top = rect.top + 'px'; img.style.left = rect.left + 'px';
    img.style.width = rect.width + 'px'; img.style.height = rect.height + 'px';
    setTimeout(() => overlay.remove(), 280);
  };
  overlay.addEventListener('click', close);
}
