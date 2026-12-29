# The calm layer: the rules of #10900, to lie over anything

**Prototype (#10913), throwaway.** Merge this branch into yours, then:

1. **The whole window:** `npm run window`, then Look: calm in the striped bar, or `?look=calm`. Pictures: `npm run window:shoot -- --look calm --rebuild`.
2. **One part of a page:** `import "./calm/calm.css"` and put `data-calm="dark"` (or `light`) on an element. What is outside it stays as today, so the two can stand side by side.
3. **Use the app's own families** (`src/ui/button`, `select`, `field`, `choice`, `menu`, `dialog`, `list`, `tree`). `calm.css` draws them; there is no second button.
4. **Buttons:** `primary` = main, `secondary` = plain, `ghost` or `quiet` = quiet, `grants` = Allow, `danger`. Never `soft-accent`, `warning-soft`, `link` or `quiet-link`.
5. **Parts** in `parts.tsx`: `Mark` (a persona with its state), `Shape` (one of nine states, `alone` in a line), `CalmTree` (rows with the line; `files` for files).
6. **A row:** `data-two` makes it 44 high, `data-quiet` mutes its name, `data-news` makes it 600.
7. **Tokens:** `--step-1`, `--step-2`, `--step-3` for hover and pressed on any ground, `--calm-grey`, `--row`. Type: `calm-title`, `calm-heading`, `calm-body`, `calm-small`, `calm-mono`. Also `calm-card`, `calm-badge`.
8. **Another version of an app part:** add a line to `SWAPS` in `swap.plugin.ts`. Nothing under `app/src` changes.
9. **Your own switches:** `bar([{ key, says, options, live }])` from `bar.ts`; `themes.ts` has dark, light, both high contrasts and a made-up custom theme.
10. **Your surface's own rules go in your own file**, never in `calm.css`. `window.css` is only what the real Chats rows need.
