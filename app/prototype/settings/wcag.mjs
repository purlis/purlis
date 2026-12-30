// PROTOTYPE (#10906), throwaway: never merged. axe at WCAG 2.2 AA over round two's pages, in every theme,
// at a full window and at 700 px, with a picture of each.
//   node prototype/settings/wcag.mjs <out folder>
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "../shoot.mjs";

const at = pathToFileURL(process.env.DIST ? `${process.env.DIST}/one.html` : fileURLToPath(new URL("../dist/one.html", import.meta.url))).href;
const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
const out = process.argv[2];
mkdirSync(out, { recursive: true });
const PAGES = {
  general: "page=project.general", dispatch: "page=project.dispatch", sandbox: "page=project.sandbox",
  "pool-overview": "page=you.machine.pools&pool=build-box", "pool-settings": "page=you.machine.pools&pool=build-box&tab=settings", "pool-limits": "page=you.machine.pools&pool=build-box&tab=limits",
};
const browser = await launch("chromium");
const page = await browser.newPage();
let looked = 0;
let bad = 0;
for (const [width, height, themes] of [[1440, 900, ["dark", "light", "dark-high-contrast", "light-high-contrast", "custom"]], [700, 900, ["dark", "light"]]])
  for (const theme of themes) for (const [name, query] of Object.entries(PAGES)) {
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ colorScheme: theme.startsWith("light") ? "light" : "dark" });
    await page.goto(`${at}?bar=off&v=c&theme=${theme}&${query}`);
    await page.waitForSelector(".sf-page h1");
    await page.waitForTimeout(250);
    await page.screenshot({ path: join(out, `${name}-${theme}-${width}.png`) });
    await page.addScriptTag({ path: axe });
    const found = await page.evaluate(async () => {
      const { violations } = await globalThis.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] });
      return violations.map((one) => `${one.id} ×${one.nodes.length}: ${one.nodes[0].target.join(" ")} ${(one.nodes[0].any[0]?.message ?? "").slice(0, 160)}`);
    });
    looked++;
    bad += found.length;
    for (const one of found) console.log(name, theme, width, one);
  }
console.log(`${looked} looked at, ${bad} faults`);
await browser.close().catch(() => undefined);
process.exit(bad ? 1 : 0);
