// PROTOTYPE (#10909), throwaway: never merged. A hover text never covers a button (the maintainer): where its usual place would,
// it goes to the nearest place that is free. Asked once as it comes, in the frame it comes in.
const GAP = 4, FAR = 56;
function clear(tip: HTMLElement) {
  const own = tip.getBoundingClientRect();
  if (own.width === 0) return;
  const near = [...document.querySelectorAll('button, [role="tab"], input, textarea')].filter((one) => !tip.contains(one)).map((one) => one.getBoundingClientRect())
    .filter((one) => one.width > 0 && one.right > own.left - FAR && one.left < own.right + FAR && one.bottom > own.top - FAR && one.top < own.bottom + FAR);
  const free = (x: number, y: number) => own.left + x >= 4 && own.right + x <= innerWidth - 4 && own.top + y >= 4 && own.bottom + y <= innerHeight - 4
    && near.every((one) => own.right + x <= one.left || own.left + x >= one.right || own.bottom + y <= one.top || own.top + y >= one.bottom);
  if (free(0, 0)) return;
  let best: [number, number] | null = null, least = Infinity;
  for (let x = -FAR; x <= FAR; x += GAP) for (let y = -FAR; y <= FAR; y += GAP) { const far = Math.hypot(x, y); if (far < least && free(x, y)) { best = [x, y]; least = far; } }
  if (best) tip.style.translate = `${best[0]}px ${best[1]}px`;
}
export const keepTipsClear = () => new MutationObserver((all) => {
  for (const one of all) for (const node of one.addedNodes) {
    const tip = node instanceof HTMLElement ? node.matches('[data-scope="tooltip"][data-part="root"]') ? node : node.querySelector<HTMLElement>('[data-scope="tooltip"][data-part="root"]') : null;
    if (tip) requestAnimationFrame(() => clear(tip));
  }
}).observe(document.body, { childList: true });
