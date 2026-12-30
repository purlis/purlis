// PROTOTYPE (#10909), throwaway: never merged. The maintainer's morning (112, 113, 115): the lower icons on the rail's
// foot, the ring that turns, and the project as one icon that opens every project. `DIST=… node one/round13.mjs`.
import { mkdirSync } from "node:fs";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open } from "./look.mjs";
const SLOW = 15_000; // a loaded Mac

const OUT = process.env.OUT ?? `${process.env.TMPDIR ?? "/tmp"}/round13`;
mkdirSync(OUT, { recursive: true });
let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${ok && !saw ? "" : ` (${saw})`}`); };
const part = process.argv[2] ?? "all";
const does = (one) => part === "all" || part === one;
/** A browser for each page: one at a time. */
const pageAt = async ({ theme, width, height }) => {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height });
  page.setDefaultTimeout(SLOW);
  page.done = async () => { check("no error on the page", errors.length === 0, errors.join().slice(0, 300)); await browser.close(); };
  return page;
};
const wait = (page, ms) => page.waitForTimeout(ms);
const icons = (page) => page.evaluate(() => [".w-joined", '[aria-label="Right views"]'].map((css) => {
  const rail = document.querySelector(css), at = rail.getBoundingClientRect();
  const all = [...rail.querySelectorAll(".w-project-now, .w-view-icon")].map((one) => { const box = one.getBoundingClientRect(); return { y: Math.round(box.top * 10) / 10, end: box.bottom, low: Boolean(one.closest('[data-part="low"]')) }; });
  return { start: all[0].y - at.top, foot: at.bottom - all.at(-1).end, low: all.filter((one) => one.low).map((one) => one.y), up: all.filter((one) => !one.low).at(-1).end, all: all.length };
}));

if (does("rail")) for (const [w, h] of [[1440, 900], [1024, 768], [1440, 700], [1024, 700]]) {
  const page = await pageAt({ theme: "dark", width: w, height: h });
  await wait(page, 600);
  const [left, right] = await icons(page);
  check(`${w}x${h}: the last icon is as far from the foot as the first from the start`, [left, right].every((one) => Math.abs(one.start - one.foot) < 1.1), JSON.stringify([left.start, left.foot, right.start, right.foot]));
  check(`${w}x${h}: the groups do not meet`, [left, right].every((one) => one.low.length === 0 || one.up <= one.low[0]), JSON.stringify([left.up, left.low[0], right.up, right.low[0]]));
  for (const side of ["left", "right"]) {
    const at = side === "left" ? 0 : 1;
    const seen = [];
    for (const share of [0.2, 0.34, 0.6]) { await page.evaluate(([one, to]) => window.whole.set((s) => ({ low: { ...s.low, [one]: to } })), [side, share]); await wait(page, 120); seen.push((await icons(page))[at].low.join()); }
    await page.evaluate((one) => window.whole.set((s) => ({ byHand: { ...s.byHand, [one]: false } })), side); await wait(page, 200);
    seen.push((await icons(page))[at].low.join());
    check(`${w}x${h} ${side}: dragged and folded, no lower icon moves`, new Set(seen).size === 1, [...new Set(seen)].join(" / "));
    await page.evaluate((one) => window.whole.set((s) => ({ byHand: { ...s.byHand, [one]: null }, low: { ...s.low, [one]: 0.34 } })), side);
  }
  await page.done();
}

if (does("project")) {
const page = await pageAt({ theme: "dark", width: 1440, height: 900 });
await wait(page, 600);
{
  const before = (await icons(page))[0];
  const up = await page.evaluate(() => { const was = window.whole.get().lows; const one = [...document.querySelectorAll('.w-joined .w-end[data-part="up"] button')].at(-1); return { was, name: one.getAttribute("aria-label") }; });
  await page.evaluate(() => { const s = window.whole.get(); const id = "search"; window.whole.set({ lows: { ...s.lows, left: [id, ...s.lows.left.filter((one) => one !== id)] } }); });
  await wait(page, 200);
  const after = (await icons(page))[0];
  check("an icon that is added to the lower group stands on top, the others stay", after.low.length === before.low.length + 1 && after.low.slice(1).join() === before.low.join(), `${before.low} to ${after.low}, ${up.name}`);
  await page.evaluate((was) => window.whole.set({ lows: was }), up.was);
}
// ---- The project ----
const panel = () => page.evaluate(() => document.querySelector(".w-project-panel") !== null);
const project = () => page.evaluate(() => window.whole.get().project);
const icon = await page.locator(".w-project-now").boundingBox();
const middle = [icon.x + icon.width / 2, icon.y + icon.height / 2];
await page.mouse.move(700, 450); await wait(page, 200);
const lay = () => page.evaluate(() => [...document.querySelectorAll(".w-title, .w-bar, .w-body > *, .w-pane, .w-view-icon")].map((one) => { const box = one.getBoundingClientRect(); return [box.x, box.y, box.width, box.height].join(); }).join(";"));
const lain = await lay();
await page.mouse.move(...middle); await wait(page, 60);
check("a pointer that passes opens nothing", !(await panel()));
await wait(page, 350);
check("rested on, it opens every project", await panel());
check("it moves nothing", (await lay()) === lain);
await page.screenshot({ path: `${OUT}/panel.png` });
const rows = await page.locator('.w-project-panel [role="option"]').evaluateAll((all) => all.map((one) => { const box = one.getBoundingClientRect(), name = one.querySelector(".w-own + span"); return { h: box.height, cut: name.scrollWidth > name.clientWidth, name: name.textContent, says: one.getAttribute("aria-label") }; }));
check("its rows are 36 high", rows.every((one) => one.h === 36), rows.map((one) => one.h).join());
check("each name is whole", rows.every((one) => !one.cut), rows.filter((one) => one.cut).map((one) => one.name).join());
const second = await page.locator('.w-project-panel [role="option"]').nth(3).boundingBox();
// The straight way to a row crosses the gap and the corner under the icon.
const to = [second.x + 60, second.y + 18];
for (let at = 1; at <= 12; at++) { await page.mouse.move(middle[0] + ((to[0] - middle[0]) * at) / 12, middle[1] + ((to[1] - middle[1]) * at) / 12); await wait(page, 25); }
await wait(page, 400);
check("the straight way from the icon to a row keeps it open", await panel());
await page.mouse.move(700, 600); await wait(page, 200);
check("just left, it is still there", await panel());
await wait(page, 300);
check("left, it goes", !(await panel()));
await page.mouse.click(...middle); await wait(page, 150); await page.mouse.move(700, 600); await wait(page, 600);
check("pressed, it stays with the pointer gone", await panel());
await page.keyboard.press("Escape"); await wait(page, 80);
check("Escape closes it, and the keyboard is on the icon", !(await panel()) && (await page.evaluate(() => document.activeElement?.className)) === "w-project-now");
await page.keyboard.press("Enter"); await wait(page, 120);
check("Enter opens it on the project you are in", (await page.evaluate(() => document.activeElement?.getAttribute("aria-selected"))) === "true");
await page.keyboard.press("q"); await wait(page, 50);
check("a first letter goes to its project", (await page.evaluate(() => document.activeElement?.dataset.name ?? "")) === "quarry-tools", await page.evaluate(() => document.activeElement?.dataset.name));
await page.keyboard.press("ArrowUp"); await page.keyboard.press("Enter"); await wait(page, 200);
check("an arrow and Enter change the project", (await project()) === 2 && !(await panel()), String(await project()));
await page.mouse.click(...middle); await wait(page, 120); await page.mouse.click(700, 500); await wait(page, 120);
check("a press outside closes it", !(await panel()));
// A hand from elsewhere.
const said = await page.locator(".w-project-now").getAttribute("aria-label");
check("its name says who waits elsewhere", /, \d+ asks? waits? in /.test(said), said);
check("the hand is on the icon with the panel closed", await page.locator(".w-project-now > b").isVisible());
await page.screenshot({ path: `${OUT}/hand.png`, clip: { x: 0, y: 0, width: 420, height: 300 } });
// How long a change of project takes a hand, from the middle of the work: the way there at 1 px a ms, the rest, the way to the row.
{
  const from = [720, 450], way = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  const press = Math.round(way(from, middle));
  console.log(`way to the icon ${press} px, then to the second row ${Math.round(way(middle, to))} px; the old tile was one way of about ${press} px`);
}
await page.done();
}
if (does("way")) for (const theme of ["dark", "light"]) {
  const page = await pageAt({ theme, width: 1440, height: 900 });
  const from = await page.locator(".w-project-now").boundingBox(), a = [from.x + 18, from.y + 18];
  await page.mouse.move(...a); await page.waitForSelector(".w-project-panel");
  const row = await page.locator('.w-project-panel [role="option"]').nth(4).boundingBox(), b = [row.x + 120, row.y + 18];
  for (let at = 1; at <= 6; at++) { await page.mouse.move(a[0] + ((b[0] - a[0]) * at) / 10, a[1] + ((b[1] - a[1]) * at) / 10); await wait(page, 30); }
  // A pointer of our own: a picture has none.
  await page.evaluate(([x, y]) => { const one = document.createElement("div"); one.innerHTML = '<svg width="18" height="24" viewBox="0 0 12 16"><path d="M1 1v12l3-3 2 5 2-1-2-5h4z" fill="black" stroke="white"/></svg>'; one.style.cssText = `position:fixed;z-index:999;pointer-events:none;left:${x - 1}px;top:${y - 1}px`; document.body.append(one); }, [a[0] + (b[0] - a[0]) * 0.6, a[1] + (b[1] - a[1]) * 0.6]);
  check(`${theme}: on the way to a row it is open`, await page.locator(".w-project-panel").count() === 1);
  await page.screenshot({ path: `${new URL("../shots/", import.meta.url).pathname}r13-panel-way-${theme}.png` });
  await page.done();
}
// Contrast of the letters and that every fill is told from the next.
if (does("colours")) for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
  const one = await pageAt({ theme, width: 1440, height: 900 });
  await wait(one, 400);
  await one.locator(".w-project-now").click(); await wait(one, 200);
  const least = await one.evaluate(() => {
    const pen = document.createElement("canvas").getContext("2d");
    const light = (colour) => { pen.fillStyle = colour; pen.fillRect(0, 0, 1, 1); const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].map((n) => n / 255).map((n) => (n <= 0.04045 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
    return Math.min(...[...document.querySelectorAll(".w-own")].map((el) => { const css = getComputedStyle(el), a = light(css.backgroundColor), b = light(css.color); return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05); }));
  });
  check(`${theme}: letters on a fill have 4.5 to 1`, least >= 4.5, least.toFixed(2));
  await one.screenshot({ path: `${OUT}/${theme}.png` });
  await one.done();
}
if (does("ring")) {
const page = await pageAt({ theme: "dark", width: 1440, height: 900 });
// ---- The ring ----
const ring = await page.evaluate(() => { const one = document.querySelector(".working > i"); const css = getComputedStyle(one); return [css.animationName, css.animationDuration, css.animationTimingFunction].join(" "); });
check("every ring turns, 1.2 s, even", ring === "working-turn 1.2s linear", ring);
const step = await page.evaluate(() => { const all = [...document.querySelectorAll(".working:not([data-out]) > i")].flatMap((one) => one.getAnimations()); return [all.length, new Set(all.map((one) => Math.round(one.startTime))).size]; });
check("all in step", step[0] > 1 && step[1] === 1, step.join(" rings, starts "));
await page.done();
}
// ---- axe on the open panel, with 7 projects and with 15 ----
if (does("axe")) {
  const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
  for (const theme of ["dark", "light", "dark-high-contrast", "light-high-contrast"]) {
    const { browser, page } = await open({ query: `?theme=${theme}` });
    page.setDefaultTimeout(SLOW);
    await page.evaluate(axe);
    for (const many of [7, 15]) {
      if (many === 15) { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: "Fifteen projects", exact: true }).click(); await wait(page, 900); }
      await page.locator(".w-project-now").click(); await wait(page, 250);
      const rows = await page.locator('.w-project-panel [role="option"]').count(), field = await page.locator(".w-project-panel input").count();
      check(`${theme}: ${many} projects${many > 12 ? " with a field" : ", no field"}`, rows === many && field === (many > 12 ? 1 : 0), `${rows} rows, ${field} fields`);
      const found = await page.evaluate(async () => (await window.axe.run({ include: [document], exclude: [".xterm"] }, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations.map((one) => `${one.id}: ${one.nodes.slice(0, 2).map((node) => node.html.slice(0, 140)).join(" ")}`));
      check(`${theme}: axe, the panel with ${many}`, found.length === 0, found.join(" | ").slice(0, 600));
      if (many === 15 && theme === "dark") {
        await page.screenshot({ path: `${OUT}/fifteen.png` });
        await page.locator(".w-project-panel input").fill("orch"); await wait(page, 100); await page.keyboard.press("Enter"); await wait(page, 200);
        check("typed and Enter: the project that was found", await page.evaluate(() => window.whole.get().project) === 12);
      }
      await page.keyboard.press("Escape"); await wait(page, 150);
    }
    await browser.close();
  }
}
console.log(bad === 0 ? "PASS" : `${bad} BAD`);
process.exit(bad === 0 ? 0 : 1);
