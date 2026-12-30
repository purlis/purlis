// PROTOTYPE (#10909), throwaway: never merged. The one sign that says "working", wherever it stands:
// a persona's mark in a row, a tab or a pane's head, a busy button, a line of words. `working.css`
// draws it.

/** One clock for all: every sign counts from the page's start, however late it was drawn, moved from a list
 *  to a head, or begun again. So it is asked of the animation when it starts, not of the element when made. */
if (typeof document !== "undefined") document.addEventListener("animationstart", (event) => {
  const on = event.target as Element;
  if (!event.animationName.startsWith("working-") && !on.matches(".spinning")) return;
  for (const one of on.getAnimations({ subtree: true })) if (one.startTime !== 0) one.startTime = 0;
});

/** Only what is in sight turns. */
const near = typeof IntersectionObserver === "undefined" ? undefined : new IntersectionObserver((all) => { for (const one of all) one.target.toggleAttribute("data-out", !one.isIntersecting); });
const watch = (el: HTMLSpanElement | null) => { if (!el || !near) return undefined; near.observe(el); return () => near.unobserve(el); };

/** `alone`: in a line of words or a button. Else in a mark, which places it. */
export function Working({ alone = false }: { alone?: boolean }) {
  return (
    <span ref={watch} className="working" data-alone={alone || undefined} aria-hidden="true">
      <i><svg viewBox="0 0 12 12"><circle cx="6" cy="6" r="4.75" /></svg></i>
    </span>
  );
}

/** A busy sign, once shown, stays 1 s: a flash says nothing. What it did is told at once: only the
 *  button waits. Give the act's promise; hand the answer to the button. */
export async function shownAWhile<T>(act: Promise<T>, shownAfter = 300): Promise<T> {
  const from = performance.now();
  const done = await act;
  const took = performance.now() - from;
  if (took > shownAfter) await new Promise((go) => setTimeout(go, Math.max(0, shownAfter + 1000 - took)));
  return done;
}
