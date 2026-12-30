// PROTOTYPE (#10909), throwaway. axe at WCAG 2.2 AA over the states of panes.html: `node prototype/panes/wcag.mjs [theme]`.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open, start } from "./look.mjs";
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const themes = process.argv[2] ? [process.argv[2]] : ["dark", "light", "dark-high-contrast", "light-high-contrast"];
let bad = 0;
for (const theme of themes) {
  // A new one for each look: with one process it ends with its first page.
  const browser = await start();
  const { page, errors } = await open(browser, { query: `?theme=${theme}&see=mixed` });
  await page.evaluate(axe);
  const seen = new Set();
  for (const see of ["mixed", "file", "persona", "vault", "vault-open", "browser", "driving", "by-hand", "empty", "four", "four2", "back-still", "not-back", "second", "split"]) {
    await page.evaluate((to) => window.panes.see[to](), see); await page.waitForTimeout(600);
    // The work area and Chats: the rest is the one page's, checked by its own script. A terminal's text is its program's.
    const found = await page.evaluate(async () => (await window.axe.run({ include: [[".w-work"], ['.w-view[data-view="chats"]']], exclude: [".xterm"] }, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations.flatMap((one) => one.nodes.map((node) => `${one.id}: ${node.target.join(" ")} ${(node.any[0]?.message ?? node.all[0]?.message ?? "").slice(0, 140)}`)));
    for (const one of found) if (!seen.has(one)) { seen.add(one); console.log(`  ${theme}, ${see}: ${one}`); }
  }
  bad += seen.size + errors.length;
  console.log(`${theme}: ${seen.size === 0 ? "nothing" : seen.size}${errors.length ? ` errors ${errors.join("|")}` : ""}`);
  await browser.close();
}
console.log(bad === 0 ? "PASS" : `FAIL ${bad}`);
