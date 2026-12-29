// PROTOTYPE (#10905), throwaway: never merged. The second round's tooltips: gone at once when the
// pointer leaves, and still reachable. A see-through bridge fills the gap to the tooltip, exactly
// as wide as what it hangs on, so the pointer can go onto the words and touches no neighbour.
// The closing time itself is one line in `vite.config.ts`: the app's own stays 300 ms.
export function bridgeTips() {
  new MutationObserver((all) => {
    for (const { addedNodes } of all)
      for (const node of addedNodes) {
        const tip = node instanceof HTMLElement ? (node.matches('[data-scope="tooltip"]') ? node : node.querySelector<HTMLElement>('[data-scope="tooltip"][data-part="root"]')) : null;
        if (tip === null) continue;
        // A row's ⋯ says nothing its row does not: no tooltip, so passing down a list opens none.
        if (document.documentElement.dataset.second === "true" && document.querySelector(":is(.calm-more, .w-more-row) :hover")) { tip.style.display = "none"; continue; }
        // Placed a frame later.
        requestAnimationFrame(() => {
          const on = [...document.querySelectorAll<HTMLElement>("[data-tooltip-target]:hover, [data-scope='button'][data-part='root']:hover")].at(-1);
          if (on === undefined) return;
          // The app tells a pointer's tooltip by the last press or key, so after a key it takes no
          // pointer. What is hovered says it better.
          tip.dataset.bridge = "";
          const from = on.getBoundingClientRect(), to = tip.getBoundingClientRect();
          const below = to.top >= from.bottom - 1, above = to.bottom <= from.top + 1;
          const put = (name: string, value: number) => tip.style.setProperty(name, `${value}px`);
          if (below || above) {
            put("--bridge-x", from.left - to.left); put("--bridge-w", from.width);
            put("--bridge-y", below ? from.bottom - to.top : to.height); put("--bridge-h", below ? to.top - from.bottom : from.top - to.bottom);
          } else {
            const after = to.left >= from.right - 1;
            put("--bridge-y", from.top - to.top); put("--bridge-h", from.height);
            put("--bridge-x", after ? from.right - to.left : to.width); put("--bridge-w", after ? to.left - from.right : from.left - to.right);
          }
        });
      }
  }).observe(document.body, { childList: true, subtree: true });
}
