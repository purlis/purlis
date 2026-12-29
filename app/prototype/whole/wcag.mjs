// PROTOTYPE (#10905), throwaway: never merged. axe-core at WCAG 2.2 AA over version D, in every
// look: at rest, with a card, with the project's asks, and with ⌘K open.
//   node prototype/whole/wcag.mjs [extra query, as frame=shared]
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { launch, openWindow, show } from "../shoot.mjs";

const more = Object.fromEntries(new URLSearchParams(process.argv[2] ?? ""));
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
/** The version it runs on: the mix, or `V=d` for round two. */
const V = process.env.V ?? "m";
const browser = await launch("chromium");
let page;
let all = 0;
try {
  for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast", "custom"]) {
    const query = { v: V, theme, ...more };
    if (page === undefined) page = await openWindow(browser, query);
    else await show(page, query);
    await page.evaluate(axe);
    const states = {
      "at rest": async () => undefined,
      "a card": async () => { await page.locator("[data-row] >> nth=3").hover(); await page.waitForTimeout(800); },
      "the bell and the asks": async () => { await page.locator('[aria-label$="to know"]').click(); await page.locator(".w-pick >> nth=2").click(); await page.waitForTimeout(300); },
      "command K": async () => { await page.keyboard.press("Meta+k"); await page.waitForTimeout(250); },
    };
    for (const [says, go] of Object.entries(states)) {
      await go();
      const found = await page.evaluate(async () => (await globalThis.axe.run(document.body, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations
        .flatMap((one) => one.nodes.map((node) => `${one.id}: ${node.target.join(" ")} ${(node.any[0]?.message ?? "").slice(0, 160)}`)));
      all += found.length;
      console.log(`${theme}, ${says}: ${found.length}`);
      for (const one of found.slice(0, 6)) console.log(`    ${one}`);
    }
  }
} finally {
  await browser.close().catch(() => undefined);
}
console.log(all ? `${all} found` : "nothing found");
