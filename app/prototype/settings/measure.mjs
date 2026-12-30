// PROTOTYPE (#10906), throwaway: never merged. How far a name is from its control, and how tall a page is.
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "../shoot.mjs";

const at = pathToFileURL(process.env.DIST ? `${process.env.DIST}/one.html` : fileURLToPath(new URL("../dist/one.html", import.meta.url))).href;
const browser = await launch("chromium");
const page = await browser.newPage();
for (const width of [1440, 700]) {
  await page.setViewportSize({ width, height: 900 });
  for (const one of ["general", "dispatch", "sandbox"]) for (const v of ["a", "b", "c"]) {
    await page.goto(`${at}?bar=off&v=${v}&page=project.${one}`);
    await page.waitForSelector(".sf-page h1");
    await page.waitForTimeout(150);
    const got = await page.evaluate(() => {
      const gaps = [];
      const lefts = new Set();
      for (const row of document.querySelectorAll(".sf-page .sf-row")) {
        const name = row.querySelector(".sf-words > :is(label, h3)");
        const control = [...row.querySelectorAll('.sf-control :is(button, input, [data-part="root"], .sf-said)')].find((e) => e.checkVisibility() && e.getBoundingClientRect().width > 8);
        if (!name?.textContent || !control) continue;
        const range = document.createRange();
        range.selectNodeContents(name);
        const from = range.getBoundingClientRect();
        const to = control.getBoundingClientRect();
        if (to.top > from.bottom) continue;
        gaps.push(Math.round(to.left - from.right));
        lefts.add(Math.round(to.left));
      }
      gaps.sort((x, y) => x - y);
      const last = [...document.querySelectorAll(".sf-page .sf-group")].at(-1).getBoundingClientRect().bottom;
      return { rows: gaps.length, median: gaps[gaps.length >> 1], most: gaps.at(-1), edges: lefts.size, tall: Math.round(last - document.querySelector(".sf-scroll").getBoundingClientRect().top + document.querySelector(".sf-scroll").scrollTop) };
    });
    console.log(width, one.padEnd(9), v, JSON.stringify(got));
  }
}
await browser.close().catch(() => undefined);
process.exit(0);
