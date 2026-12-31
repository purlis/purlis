// PROTOTYPE (#10909), throwaway: never merged. 182: a refusal moves nothing and keeps no room; a deleting row; one ring; the head
// names whose a chat is. Pictures in shots/five. `node one/five.mjs [dark|light] [width]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440);
mkdirSync("shots/five", { recursive: true });
const { browser, page, errors } = await open({ query: `?bar=off&waiting=0&theme=${theme}`, width, height: width < 1200 ? 700 : 900 });
page.setDefaultTimeout(6000);
let bad = 0; const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 500)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/five/${theme}-${width}-${name}.png` });
const boxes = () => run(() => [...document.querySelectorAll('.n-ask, .n-ask *, .n-below, .n-over')].filter((one) => !one.closest(".n-told")).map((one) => { const r = one.getBoundingClientRect(); return [r.left, r.top, r.width, r.height].map(Math.round).join(); }));
// 1. In the list, and in the pane.
const front = await run(() => document.querySelector(".w-pane[data-front]").dataset.pane);
await run((id) => { window.notices.put({ asks: [], ended: [] }); window.notices.add(window.notices.make("permission", id)); }, front); await wait(900);
for (const [name, css] of [["list", '[data-view="asks"] article[data-ask]'], ["pane", ".n-over article[data-ask]"]]) {
  if (name === "pane") { await run(() => window.notices.put({ asks: [], ended: [] })); await page.locator('.w-window button[aria-label^="Asks"]').first().click(); await wait(400); await run((id) => window.notices.add(window.notices.make("permission", id)), front); await wait(500); await page.locator(".w-pane[data-front] [data-opens]").first().click(); }
  const card = page.locator(css).first(); await card.locator("[data-yes]").first().waitFor(); await wait(name === "pane" ? 350 : 100);
  if (name === "list") { await run(() => window.notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, command: "npm run build", short: "Run npm run build" })) }))); await wait(200); }
  const air = await card.evaluate((one) => { const r = one.getBoundingClientRect(), foot = one.querySelector(".w-answers").getBoundingClientRect(); return [Math.round(one.firstElementChild.getBoundingClientRect().top - r.top), Math.round(r.bottom - foot.bottom)]; });
  check(`${name}: as much air under the answers as above the words (${air})`, Math.abs(air[0] - air[1]) <= 4, air);
  const was = await boxes(), at = await card.locator("[data-yes]").first().boundingBox();
  await page.mouse.move(at.x + 20, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(80);
  const told = await run(() => { const one = document.querySelector(".n-told"), text = one?.querySelector("span"); return one && { says: one.textContent, whole: text && text.scrollWidth <= text.clientWidth + 1, in: Boolean(document.querySelector("[data-told]")), over: [...document.querySelectorAll(".n-ask p, .n-ask h3, .n-ask button, .w-pane-name")].filter((two) => { const a = one.getBoundingClientRect(), b = two.getBoundingClientRect(); return getComputedStyle(two).visibility !== "hidden" && !("told" in two.dataset) && b.width && a.bottom > b.top + 2 && a.top < b.bottom - 2 && a.right > b.left && a.left < b.right; }).map((two) => two.className || two.tagName) }; });
  check(`${name}: the refusal is said, whole, over no words`, told?.says && told.whole && told.in && !told.over.length, told); await shot(`refused-${name}`);
  check(`${name}: and nothing moved`, JSON.stringify(was) === JSON.stringify(await boxes()));
  await wait(2700); check(`${name}: then the name is back`, await run(() => !document.querySelector("[data-told]") && !document.querySelector(".n-told").textContent));
}
if (!(await page.locator('[data-view="asks"]').count())) await page.locator('.w-window button[aria-label^="Asks"]').first().click();
// 2. A row that deletes.
await run((id) => { window.notices.put({ asks: [], ended: [] }); for (const kind of ["reach", "reach", "reach", "reach", "reach"]) window.notices.add(window.notices.make(kind, id)); window.notices.add({ ...window.notices.make("permission", window.notices.HIDDEN), command: "npm test\nrm -rf ~/work", short: "Run npm test", q: "Run this command?" }); }, front); await wait(700);
const row = await run(() => { const one = [...document.querySelectorAll('[data-view="asks"] .n-row')].find((two) => /deletes/.test(two.textContent))?.querySelector(".w-second:has(.n-row-harm)"); return one && { says: one.innerText, dots: getComputedStyle(one).textOverflow, cut: one.scrollWidth > one.clientWidth }; });
check("a deleting row: no gap before the comma, dots where it is cut", row && row.says.startsWith("It deletes ~/work, ") && row.dots === "ellipsis", row); await shot("row");
await run(() => window.notices.put({ asks: [], ended: [] }));
// 3. Whose a chat is: in its head.
const deep = page.locator('[data-view="chats"] [data-row="0:4"]'); if (await deep.count()) { await deep.first().click(); await wait(500); const says = await run(() => [...document.querySelectorAll(":is(.w-pane[data-front], .w-strip) :is(.w-asked-by, .w-for-whom)")].filter((one) => one.checkVisibility()).map((one) => one.textContent)); const at = await run(() => (document.querySelector(".w-pane[data-front] .w-pane-name") ?? document.querySelector(".w-tab[data-on] .w-tab-name")).getBoundingClientRect().width); check(`the head says whose it is (${says}), the name keeps ${Math.round(at)} px`, says.length === 1 && at >= 96, { says, at }); await shot("head"); }
// 4. One ring.
await page.keyboard.press("Meta+n"); await wait(500);
const field = page.locator('[role="dialog"] textarea').first(); await field.focus(); await wait(200);
const ring = await field.evaluate((one) => { const root = one.closest('[data-part="root"][data-scope="textarea"]') ?? one, css = getComputedStyle(root); return [css.outlineStyle, css.outlineOffset, css.outlineWidth]; });
check(`one ring, on the border (${ring})`, ring[0] !== "none" && ring[1] === "-1px", ring); await shot("start");
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
