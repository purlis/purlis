// PROTOTYPE (#10905), throwaway: never merged. Every state's shape beside many initials, large, as
// round one drew it and in each way a working chat is drawn now; and whether a letter loses a part.
//   node prototype/whole/marks.mjs <out folder>
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { PNG } from "pngjs";
import { launch, openWindow, show } from "../shoot.mjs";

const out = process.argv[2];
mkdirSync(out, { recursive: true });
const ROWS = [["round one", "in", "lit"], ["quiet grey", "out", "quiet"], ["no block", "out", "none"], ["white", "out", "lit"]];
/** The version it runs on: the mix, or `V=d` for round two. */
const V = process.env.V ?? "m";
const browser = await launch("chromium");
let wrong = 0;
let page;
try {
  for (const theme of ["dark", "light"]) {
    if (page === undefined) page = await openWindow(browser, { v: V, theme });
    else await show(page, { v: V, theme });
    await page.evaluate((rows) => {
      const from = {};
      for (const one of document.querySelectorAll(".w-window .calm-shape")) from[one.dataset.state] ??= one.outerHTML.replace(/ data-alone="[^"]*"/, "");
      const states = ["needs", "stuck", "failed", "working", "idle", "ended", "waiting", "hibernated"].filter((one) => from[one]);
      const box = document.createElement("div");
      box.id = "sheet";
      box.style.cssText = "position:fixed;inset:0 auto auto 0;z-index:99;padding:12px;background:var(--desk);display:grid;gap:10px;zoom:2";
      document.querySelector(".w-window").append(box);
      for (const [, marks, work] of rows) {
        const row = document.createElement("div");
        row.className = "w-window";
        row.dataset.work = work;
        row.dataset.marks = marks;
        row.style.cssText = "display:flex;flex-direction:row;block-size:auto;gap:6px;background:none";
        for (const who of ["WR", "AN", "RE", "BU", "WW", "MW", "WM", "QG", "GQ", "QQ", "OO"])
          for (const state of states) {
            if (who !== "WR" && !["needs", "failed", "working"].includes(state)) continue;
            const colour = theme_(who[0]);
            row.insertAdjacentHTML("beforeend", `<span class="calm-mark" data-state="${state}"><span class="calm-who" data-initials="${who}" style="--accent-base:${colour}"></span>${from[state]}</span>`);
          }
        box.append(row);
      }
      function theme_(letter) {
        const own = [...document.querySelectorAll(".w-window .calm-who")].find((one) => one.dataset.initials?.[0] === letter);
        return own ? getComputedStyle(own).getPropertyValue("--accent-base") : "var(--accent-base)";
      }
    }, ROWS);
    await page.locator("#sheet").screenshot({ path: join(out, `marks-${theme}.png`) });
    // A letter's ink with the shape and its bite, and without them: what differs is lost.
    await page.addStyleTag({ content: "#sheet .calm-who{border-color:transparent!important;background:none!important;color:#fff!important} #sheet .calm-shape{color:#000!important;--surface-base:#000} #sheet{background:#000!important}" });
    const bitten = PNG.sync.read(await page.locator("#sheet").screenshot());
    await page.addStyleTag({ content: "#sheet .calm-who{mask-image:none!important} #sheet .calm-shape{display:none!important}" });
    const whole = PNG.sync.read(await page.locator("#sheet").screenshot());
    const height = whole.height / ROWS.length;
    // Which pairs lose any, in the row D shows.
    const places = await page.evaluate(() => [...document.querySelectorAll("#sheet > div:nth-child(3) .calm-mark")].map((one) => { const box = document.querySelector("#sheet").getBoundingClientRect(); const r = one.getBoundingClientRect(); return { x: r.x - box.x, y: r.y - box.y, w: r.width, h: r.height, says: `${one.querySelector(".calm-who").dataset.initials} ${one.dataset.state}` }; }));
    for (const one of places) {
      let lost = 0, ink = 0;
      for (let y = Math.floor(one.y); y < one.y + one.h; y++) for (let x = Math.floor(one.x); x < one.x + one.w; x++) {
        const i = (y * whole.width + x) * 4;
        if (whole.data[i] > 60) { ink += 1; if (whole.data[i] - bitten.data[i] > 40) lost += 1; }
      }
      if (lost) console.log(`    ${one.says}: ${lost} of ${ink}`);
    }
    ROWS.forEach(([says], at) => {
      let ink = 0;
      let lost = 0;
      for (let y = Math.floor(at * height); y < (at + 1) * height; y++)
        for (let x = 0; x < whole.width; x++) {
          const i = (y * whole.width + x) * 4;
          if (whole.data[i] <= 60) continue;
          ink += 1;
          if (whole.data[i] - bitten.data[i] > 40) lost += 1;
        }
      console.log(theme, says, `${lost} of ${ink} pixels of ink lost`);
      if (at > 0 && lost > 0) wrong += 1;
    });
  }
} finally {
  await browser.close().catch(() => undefined);
}
console.log(wrong ? `${wrong} rows lose ink` : "every letter whole");
