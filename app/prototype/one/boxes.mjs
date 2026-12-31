// PROTOTYPE (#10909), throwaway: never merged. The finish, read box by box in ten screens (attack 27): a control has the same room left and
// right, above and below; what stands in one row has one centre; words begin 12 px after a square; two buttons are 8 px apart; no line
// ends within 4 px of a word; a heading has 24 above it and 8 below. A planted fault of each kind must be found first.
// node one/boxes.mjs [theme] [width] [only this screen]
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440), only = process.argv[4];
const SCREENS = [
  ["window", async () => {}],
  ["panes", async (p) => { await p.evaluate(() => { const s = window.whole.get(), ids = s.order.filter((id) => s.chats[id].project === s.project && s.chats[id].ws === "checkout-flow").slice(1, 4); const tab = s.tabs.find((one) => one.id === s.front[Object.keys(s.front).find((key) => s.front[key] && s.tabs.some((two) => two.id === s.front[key]))]) ?? s.tabs[0]; void tab; window.whole.open(ids[0]); }); await p.keyboard.press("Meta+k"); await p.waitForTimeout(300); await p.keyboard.type("Split to the right"); await p.keyboard.press("Enter"); }],
  ["finished", async (p) => { const row = p.locator('[data-view="chats"] [data-row="0:9102"]').first(); for (let n = 0; n < 12 && !(await row.count()); n += 1) { await p.mouse.move(180, 300); await p.mouse.wheel(0, 200); await p.waitForTimeout(120); } await p.locator('[data-view="chats"] [data-row="0:9102"]').first().click(); }],
  ["start a chat", async (p) => { await p.keyboard.press("Meta+n"); }],
  ["merge", async (p) => { await p.evaluate(() => window.whole.set({ dialog: { is: "modal", row: 17 } })); }],
  ["skill", async (p) => { await p.evaluate(() => window.whole.page?.("skills", "all")); }],
  ["persona", async (p) => { await p.evaluate(() => window.whole.page?.("persona", "steward")); }],
  ["changes", async (p) => { await p.evaluate(() => window.whole.page?.("diff", "basket-survives-a-reload")); }],
  ["settings", async (p) => { await p.keyboard.press("Meta+,"); }],
  ["empty", async (p) => { await p.keyboard.press("Meta+t"); }],
];
/** Every fault of this screen, as "kind: what, how much". */
function read() {
  const out = [], near = (a, b, by = 1) => Math.abs(a - b) <= by, r = (n) => Math.round(n * 10) / 10;
  const drawn = (el) => { const box = el.getBoundingClientRect(); if (box.width < 2 || box.height < 2 || box.bottom < 0 || box.top > innerHeight || box.right > innerWidth + 1) return false; const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2); return getComputedStyle(el).visibility !== "hidden" && !!top && (el.contains(top) || top.contains(el)); };
  const inks = (el) => { const all = []; const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT); for (let one = walk.nextNode(); one; one = walk.nextNode()) { if (!one.data.trim() || getComputedStyle(one.parentElement).opacity === "0" || (one.parentElement.closest(".sr-only, .w-only-said") || one.parentElement.getBoundingClientRect().width < 2 || getComputedStyle(one.parentElement).clipPath !== "none" || getComputedStyle(one.parentElement).clip !== "auto")) continue; const range = document.createRange(); range.selectNodeContents(one); for (const box of range.getClientRects()) if (box.width > 0.5) all.push(box); } for (const one of el.querySelectorAll("svg, .calm-who, .w-own")) { const box = one.getBoundingClientRect(); if (box.width > 1 && getComputedStyle(one).visibility !== "hidden") all.push(box); } const own = el.getBoundingClientRect(); return all.filter((one) => one.right > own.left && one.left < own.right && one.bottom > own.top && one.top < own.bottom && one.width < own.width + 1); };
  const span = (all) => ({ left: Math.min(...all.map((one) => one.left)), right: Math.max(...all.map((one) => one.right)), top: Math.min(...all.map((one) => one.top)), bottom: Math.max(...all.map((one) => one.bottom)) });
  const say = (el) => (el.getAttribute("aria-label") ?? el.textContent).trim().slice(0, 34);
  const say2 = (kind, el, more) => out.push(`${kind}: ${say(el)} | ${more}`);
  // 1. Buttons with words: the same room on both sides, and the one it has at that height.
  const buttons = [...document.querySelectorAll('.w-answers button, .fw-acts button, .w-start button, .w-result button, [role="dialog"] [data-part="actions"] button, [role="alertdialog"] [data-part="actions"] button, .pg button[data-scope="button"], .sf-settings button[data-scope="button"], .pg-kept button')].filter((el) => drawn(el) && el.textContent.trim() && !el.matches("[data-inline], [data-variant=link], [data-variant=quiet-link], [aria-haspopup]"));
  for (const el of buttons) {
    const all = inks(el); if (!all.length) continue;
    const box = el.getBoundingClientRect(), ink = span(all), left = ink.left - box.left, right = box.right - ink.right, want = box.height >= 27 ? 12 : 8;
    if (!near(left, right, 1.2)) say2("button, two sides", el, `${r(left)} and ${r(right)}`); else if (!near(left, want, 1.3)) say2("button, room", el, `${r(left)} at ${r(box.height)} high, not ${want}`);
    if (!near(ink.top - box.top, box.bottom - ink.bottom, 1.6)) say2("button, above and below", el, `${r(ink.top - box.top)} and ${r(box.bottom - ink.bottom)}`);
  }
  for (const el of buttons) { const next = el.nextElementSibling; if (!next || !buttons.includes(next)) continue; const a = el.getBoundingClientRect(), b = next.getBoundingClientRect(); if (near(a.top, b.top) && !near(b.left - a.right, 8) && b.left - a.right < 40 && !/danger/.test(`${el.dataset.variant} ${next.dataset.variant}`)) say2("between two", el, `${r(b.left - a.right)}`); }
  // 2. A square and its words: one centre, and 12 between.
  const pairs = [...document.querySelectorAll('.w-tab > button, .w-pane-head, [data-view="chats"] [data-row], .n-one .n-foot, .n-who')].filter(drawn);
  for (const el of pairs) {
    const square = [...el.querySelectorAll(".calm-who")].find((one) => one.getBoundingClientRect().width > 2), words = el.querySelector(".w-tab-words, .w-pane-words, [data-part=label], .n-who-says") ?? null; if (!square || !words) continue;
    const lines = inks(words); if (!lines.length) continue;
    const a = square.getBoundingClientRect(), b = span(lines);
    if (!near((a.top + a.bottom) / 2, (b.top + b.bottom) / 2, 1)) say2("one centre", el, `square ${r((a.top + a.bottom) / 2)}, words ${r((b.top + b.bottom) / 2)}`);
    if (!near(b.left - a.right, 12, 1)) say2("12 after the square", el, r(b.left - a.right));
    for (const one of el.matches(".w-pane-head") ? el.querySelectorAll("button") : []) { const c = one.getBoundingClientRect(); if (c.width > 2 && getComputedStyle(one).visibility !== "hidden" && !one.closest(".w-pane-words") && !near((c.top + c.bottom) / 2, (a.top + a.bottom) / 2, 1)) say2("one centre", one, `${r((c.top + c.bottom) / 2)}, square ${r((a.top + a.bottom) / 2)}`); }
  }
  // Two letters in a small square touch its edge.
  for (const el of document.querySelectorAll(".calm-who")) { const box = el.getBoundingClientRect(); if (box.width > 0 && box.width <= 20.5 && drawn(el) && /[A-Z]{2}/.test(getComputedStyle(el, "::before").content + getComputedStyle(el, "::after").content)) out.push(`letters: two in ${r(box.width)} px, ${el.dataset.initials}`); }
  // 3. A tree's line ends 4 px before a word.
  for (const row of document.querySelectorAll('[data-scope="tree"][data-part="root"], .w-empty-lines, .one-tree li')) { if (!drawn(row)) continue; const words = row.querySelector("[data-part=label]") ?? row, all = inks(row).sort((a, b) => a.left - b.left); if (!all.length || (words !== row && all[0].left < words.getBoundingClientRect().left - 6)) continue; const cell = row.querySelector('[role="gridcell"]') ?? row; for (const [el, which] of [[row, "::before"], [row, "::after"], [cell, "::before"], [cell, "::after"]]) { const how = getComputedStyle(el, which); if (how.content === "none" || how.display === "none" || parseFloat(how.borderBlockEndWidth) + parseFloat(how.borderInlineStartWidth) === 0) continue; const box = el.getBoundingClientRect(), end = box.left + parseFloat(how.left) + parseFloat(how.width) + parseFloat(how.borderLeftWidth); if (Number.isFinite(end) && end - box.left < 200 && all[0].left - end < 3.4 && all[0].left - end > -40) { say2("a line at a word", row, `${r(all[0].left - end)} (${words === row ? "row" : "label"})`); break; } } }
  // 4. Headings of a page: 24 above, 8 below.
  for (const el of document.querySelectorAll(".pg h2, .pg h3, .sf-settings h3")) { if (!drawn(el) || el.closest(".fw, .pg-file, header, .sf-rows, .lp-sides") || (el.closest(".sf-settings") && el === el.parentElement.firstElementChild)) continue; const all = inks(el); if (!all.length) continue; const box = el.getBoundingClientRect(), page = el.closest(".pg, .sf-settings"); let above = -1e9, below = 1e9; for (const one of page.querySelectorAll("p, li, dd, dt, button, textarea, input, ul, ol, dl, table, pre, section > div")) { if (one.contains(el) || el.contains(one)) continue; const b = one.getBoundingClientRect(); if (b.width < 2 || b.height < 2 || b.right < box.left || b.left > box.right + 200) continue; if (b.bottom <= box.top + 1) above = Math.max(above, b.bottom); if (b.top >= box.bottom - 1) below = Math.min(below, b.top); } if (above > -1e8 && box.top - above < 22) say2("24 above a heading", el, r(box.top - above)); if (below < 1e8 && !near(below - box.bottom, 8, 2.5)) say2("8 below a heading", el, r(below - box.bottom)); }
  // 5. While the guard runs: no outline.
  for (const el of document.querySelectorAll("button[data-early]:not([data-disabled]), [data-held] .w-answers button")) { const how = getComputedStyle(el); if (drawn(el) && how.borderTopStyle !== "none" && parseFloat(how.borderTopWidth) > 0 && !/rgba?\(0, 0, 0, 0\)|transparent/.test(how.borderTopColor) && how.borderTopColor !== how.backgroundColor) say2("an outline while it waits", el, how.borderTopColor); }
  return [...new Set(out)];
}
let bad = 0;
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height: width < 1100 ? 700 : 900, scale: 1 });
page.setDefaultTimeout(6000);
await page.waitForTimeout(700);
// Planted: each kind must be found, or the script says nothing.
const planted = await page.evaluate((source) => {
  const read = new Function(`return (${source})()`), was = new Set(read()), some = [...document.querySelectorAll(".n-ask .w-answers > button")].filter((one) => one.getBoundingClientRect().top < innerHeight - 200).slice(0, 2); for (const one of some) for (const [key, how] of [["padding-left", "5px"], ["padding-right", "19px"], ["margin-right", "-5px"]]) one.style.setProperty(key, how, "important"); const style = document.head.appendChild(document.createElement("style"));
  style.textContent = '.w-tab .calm-who { translate: 0 -3px; } .w-tab .w-tab-words { margin-inline-start: 5px !important; }';
  const found = read().filter((one) => !was.has(one)).map((one) => one.split(":")[0]); style.remove(); for (const one of some) one.removeAttribute("style"); return [...new Set(found)];
}, read.toString());
for (const kind of ["button, two sides", "between two", "one centre", "12 after the square"]) { const ok = planted.includes(kind); if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", `planted: ${kind}`); }
for (const [name, go] of SCREENS) {
  if (only && only !== name) continue;
  try { await page.keyboard.press("Escape"); await page.waitForTimeout(150); await page.keyboard.press("Escape"); await page.waitForTimeout(150); await go(page); } catch (error) { bad += 1; console.log("BAD", name, "did not open", String(error).slice(0, 160)); continue; }
  await page.waitForTimeout(700);
  if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/${name.replaceAll(" ", "-")}.png` });
  const all = await page.evaluate((source) => new Function(`return (${source})()`)(), read.toString());
  bad += all.length; console.log(all.length ? "BAD" : "ok ", `${name}${all.length ? `, ${all.length}` : ""}`); for (const one of all.slice(0, 14)) console.log("     ", one);
}
if (errors.length) { bad += 1; console.log("BAD console", errors.slice(0, 2)); }
console.log(bad ? `FAIL ${bad}` : "PASS");
await browser.close();
