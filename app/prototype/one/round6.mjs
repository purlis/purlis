// PROTOTYPE (#10909), throwaway. Attack 4's list, looked at and measured: `node prototype/one/round6.mjs`.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const lum = (rgb) => { const c = rgb.map((x) => (x /= 255) <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
for (const theme of ["dark", "light", "dark-high-contrast"]) {
  const { browser, page, errors } = await open({ query: `?theme=${theme}` });
  const wait = (ms) => page.waitForTimeout(ms);
  const snap = (name) => page.screenshot({ path: `${shots}r6-${name}-${theme}.png` });
  // A colour as the canvas draws it.
  const rgb = (css) => page.evaluate((c) => { const x = document.createElement("canvas").getContext("2d", { willReadFrequently: true }); x.fillStyle = c; x.fillRect(0, 0, 1, 1); return [...x.getImageData(0, 0, 1, 1).data].slice(0, 3); }, css);
  const token = (name) => page.evaluate((n) => { const el = document.createElement("i"); el.style.color = `var(${n})`; document.querySelector(".w-window").append(el); const c = getComputedStyle(el).color; el.remove(); return c; }, name);
  await snap("window");
  is(`${theme}: every pane's head says name and doing`, await page.evaluate(() => [...document.querySelectorAll(".w-pane")].every((one) => one.querySelector(".n-asked-head") || (one.querySelector(".w-pane-name")?.textContent && one.querySelector(".w-pane-head").offsetHeight >= 43))));
  is(`${theme}: the front tab's name has 160 px`, (await page.evaluate(() => document.querySelector(".w-tab[data-on] .w-tab-words").clientWidth)) >= 160, String(await page.evaluate(() => document.querySelector(".w-tab[data-on] .w-tab-words").clientWidth)));
  is(`${theme}: what is chosen, 3 to 1`, ratio(await rgb(await token("--pick-line")), await rgb(await token("--front"))) >= 3 && ratio(await rgb(await token("--pick-line")), await rgb(await token("--ground-back"))) >= 3, `${ratio(await rgb(await token("--pick-line")), await rgb(await token("--front"))).toFixed(2)} on the pane, ${ratio(await rgb(await token("--pick-line")), await rgb(await token("--ground-back"))).toFixed(2)} on the desk`);
  const hand = ratio(await rgb(await token("--needs-you-base")), await rgb(await token("--needs-you-text")));
  is(`${theme}: the hand and its number, 4.5 to 1`, hand >= 4.5, hand.toFixed(2));
  if (theme !== "light") {
    const dots = await page.evaluate(() => [...document.querySelectorAll(".w-ws > i:not([data-none])")].map((one) => getComputedStyle(one).backgroundColor));
    const drawn = []; for (const one of dots) drawn.push((await rgb(one)).join());
    is(`${theme}: each workspace keeps its colour`, new Set(drawn).size === drawn.length, drawn.join(" / "));
  }
  // A menu's ring is the window's own accent.
  await page.locator(".w-stop-some button").first().click(); await wait(300);
  is(`${theme}: one accent, in a menu too`, await page.evaluate(() => { const menu = document.querySelector('[role="menu"]'); return !!menu && getComputedStyle(menu).getPropertyValue("--focus-ring") === getComputedStyle(document.querySelector(".w-window")).getPropertyValue("--focus-ring"); }));
  await page.keyboard.press("Escape"); await wait(200);
  await page.keyboard.press("Meta+k"); await wait(400); await snap("palette"); await page.keyboard.press("Escape"); await wait(200);
  // Ten asks, and one that runs out: it is the first of the list.
  await page.evaluate(() => { const { add, make } = window.notices; for (let at = 0; at < 9; at++) add(make(["question", "permission", "login"][at % 3], ["0:1", "0:2", "0:3"][at % 3])); });
  await wait(300); await page.evaluate(() => window.notices.add(window.notices.make("reach", "0:4"))); await wait(1800);
  const first = await page.evaluate(() => { const all = [...document.querySelectorAll(".n-asks [data-ask]")]; const of = window.notices.q().asks.filter((one) => one.until).sort((a, b) => a.until - b.until)[0]; return { first: all[0]?.dataset.ask, soon: of?.id, at: all.findIndex((one) => one.dataset.ask === of?.id) }; });
  is(`${theme}: what runs out stands first`, first.first === first.soon, JSON.stringify(first));
  await snap("ten");
  // Fifteen projects: the lower part's line has one height in the rail and in the column.
  await page.evaluate(() => window.one.openSettings()); await wait(600); await snap("settings");
  is(`${theme}: no error`, errors.length === 0, errors.join(" | ").slice(0, 300));
  await browser.close();
}
for (const [name, query] of [["empty", "?scene=empty"], ["projects", "?scene=heavy"], ["small", "?scene=few"]]) {
  const { browser, page, errors } = await open({ query });
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${shots}r6-${name}.png` });
  const lines = await page.evaluate(() => { const top = (one) => document.querySelector(one)?.getBoundingClientRect().top; return [document.querySelectorAll(".w-project-tile").length, top('.w-joined > .w-end[data-part="low"]'), top('.w-side[data-side="left"] .w-shelf')]; });
  is(`${name}: the lower line has one height`, lines[1] === undefined || lines[2] === undefined || Math.abs(lines[1] - lines[2]) < 1.1, lines.join(", "));
  is(`${name}: no error`, errors.length === 0, errors.join(" | ").slice(0, 300));
  await browser.close();
}
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
