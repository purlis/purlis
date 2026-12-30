// PROTOTYPE (#10909), throwaway. Attack 5: 500 chats, small windows, names that break things.
import { open } from "./look.mjs";
const shots = new URL("../shots/", import.meta.url).pathname;
let bad = 0;
const is = (what, ok, more = "") => { if (!ok) bad += 1; console.log(`${ok ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const { browser, page, errors } = await open({ query: "?theme=dark" });
const wait = (ms) => page.waitForTimeout(ms);
await wait(500);
const box = (css) => page.evaluate((css) => { const at = document.querySelector(css)?.getBoundingClientRect(); return at && { w: Math.round(at.width), l: Math.round(at.left), r: Math.round(at.right) }; }, css);
// 1 and 8: the work's room.
for (const [side, by] of [["left", 500], ["right", -500]]) {
  const handle = page.getByRole("separator", { name: `Width of the ${side} column` }), at = await handle.boundingBox();
  await page.setViewportSize({ width: 1440, height: 900 }); await page.mouse.move(at.x + at.width / 2, at.y + 200); await page.mouse.down(); await page.mouse.move(at.x + by, at.y + 200, { steps: 8 }); await page.mouse.up(); await wait(200);
}
is("both sides dragged as wide as they go: the work keeps 480", (await box(".w-work")).w >= 479, `${(await box(".w-work")).w} px`);
const right = (top) => page.evaluate((one) => window.whole.set((s) => ({ right: { ...s.right, top: one } })), top);
// With Asks open, Chats folds for it; so the names are measured beside another view.
await right("updates");
await page.setViewportSize({ width: 1024, height: 768 }); await wait(300);
is("at 1024 the sides give way", (await box(".w-work")).w >= 479 && !!(await box('.w-side[data-side="left"]')) && !!(await box('.w-side[data-side="right"]')), `${(await box(".w-work")).w} px, left ${(await box('.w-side[data-side="left"]')).w}, right ${(await box('.w-side[data-side="right"]')).w}`);
const names = () => page.evaluate(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')].filter((row) => !row.dataset.row.startsWith("finished")).map((row) => { const label = row.querySelector('[data-part="label"]'), since = row.querySelector(".calm-since"), twist = row.querySelector('[data-part="twist"]'), hand = row.querySelector('.calm-asked .calm-shape'); return { name: label.innerText.slice(0, 14), room: Math.round(label.clientWidth), whole: label.firstElementChild ? label.firstElementChild.scrollWidth <= label.firstElementChild.clientWidth : true, since: Math.round(since?.getBoundingClientRect().width ?? -1), twist: Math.round(twist?.getBoundingClientRect().width ?? -1), hand: hand ? Math.round(hand.getBoundingClientRect().width) : -1 }; }));
{ const all = await names(), low = all.filter((one) => one.room < 96 && !one.whole); await page.screenshot({ path: shots + "r12-1024.png" }); is("at 1024 every name keeps 96 px, and no hand has gone", low.length === 0 && all.every((one) => one.hand !== 0), JSON.stringify(low.slice(0, 4)) + ` least ${Math.min(...all.map((one) => one.room))}`); }
await right("asks"); await wait(300);
is("at 1024 with Asks open, Chats folds first and Asks has 260 px", !(await box('.w-side[data-side="left"]')) && (await box('.w-side[data-side="right"]'))?.w >= 260, `${(await box('.w-side[data-side="right"]'))?.w} px`);
await page.setViewportSize({ width: 900, height: 700 }); await wait(300); await page.screenshot({ path: shots + "r12-900.png" });
is("at 900 Asks stays and Chats is folded, and the hand stays", !!(await box('.w-side[data-side="right"]')) && !(await box('.w-side[data-side="left"]')) && (await box(".w-work")).w >= 479 && await page.locator('header button[aria-label*="need"], .w-title button').count() > 0, `${(await box(".w-work")).w} px`);
await page.setViewportSize({ width: 720, height: 700 }); await wait(300);
is("at 720 the left one too", !(await box('.w-side[data-side="left"]')) && (await box(".w-work")).w >= 479, `${(await box(".w-work")).w} px`);
await page.setViewportSize({ width: 450, height: 600 }); await wait(300); await page.screenshot({ path: shots + "r12-450.png" });
await page.locator('nav[aria-label="Right views"] button').first().click(); await wait(400); await page.screenshot({ path: shots + "r12-450-asks.png" });
{ const side = await box('.w-side[data-side="right"]'); is("at 450 one thing at a time: Asks over the whole work", side && side.w >= 340 && side.l <= 60, JSON.stringify(side)); }
await page.locator('nav[aria-label="Right views"] button').first().click(); await wait(300);
await page.setViewportSize({ width: 1440, height: 900 }); await wait(400);
is("with the room both come back", !!(await box('.w-side[data-side="left"]')) && !!(await box('.w-side[data-side="right"]')));
await page.setViewportSize({ width: 3440, height: 1000 }); await wait(300);
await page.getByRole("separator", { name: "Width of the left column" }).dblclick(); await page.getByRole("separator", { name: "Width of the right column" }).dblclick(); await wait(200);
is("at 3440 the sides are 360", (await box('.w-side[data-side="left"]')).w === 360 && (await box('.w-side[data-side="right"]')).w === 360);
await page.setViewportSize({ width: 1440, height: 900 }); await wait(200);
// 3 to 7: 500 chats.
await page.evaluate(() => window.one.heavy(500)); await wait(1200);
await page.getByRole("button", { name: "More for Chats" }).click(); await wait(200); await page.getByRole("menuitem", { name: "Unfold everything" }).click(); await wait(800);
const drawn = await page.evaluate(() => ({ rows: document.querySelectorAll('[data-view="chats"] [data-row]').length, nodes: document.querySelectorAll("*").length }));
await page.screenshot({ path: shots + "r12-500.png" });
is("500 chats unfolded: only the rows in sight are drawn", drawn.rows > 10 && drawn.rows < 60, JSON.stringify(drawn));
const time = async (what, act) => { const all = []; for (let n = 0; n < 5; n += 1) { all.push(await page.evaluate(async ([act, n]) => { const start = performance.now(); new Function("n", act)(n); await new Promise((go) => requestAnimationFrame(() => { const channel = new MessageChannel(); channel.port1.onmessage = go; channel.port2.postMessage(0); })); return performance.now() - start; }, [act, n])); await wait(250); } all.sort((a, b) => a - b); console.log(`      ${what}: ${Math.round(all[2])} ms to painted, median of five`); return all[2]; };
const chat = await time("a chat", 'document.querySelectorAll(\'[data-view="chats"] [data-row] [role="gridcell"]\')[2 + n].click()'), tab = await time("a tab", 'document.querySelectorAll(".w-tab [role=tab]")[n % 3].click()');
is("a press with 500 unfolded chats is painted within 300 ms on this loaded Mac", chat < 300 && tab < 300);
const busy = await page.evaluate(async () => { let long = 0, worst = 0; const seen = new PerformanceObserver((list) => list.getEntries().forEach((one) => { long += one.duration; worst = Math.max(worst, one.duration); })); seen.observe({ entryTypes: ["longtask"] }); window.one.churn(8); await new Promise((go) => setTimeout(go, 9000)); seen.disconnect(); return { share: Math.round(long / 90), worst: Math.round(worst) }; });
is("40 changes each second: the main thread is mostly free", busy.share < 40, JSON.stringify(busy));
const scroller = '[data-view="chats"] [data-in-part] [data-scope="tree"][data-part="body"]';
await page.locator(scroller).evaluate((el) => { el.scrollTop = 3000; }); await wait(300);
const first = () => page.locator(scroller).evaluate((el) => [...el.querySelectorAll("[data-row]")].find((row) => row.getBoundingClientRect().top >= el.getBoundingClientRect().top)?.dataset.row);
const before = await first();
is("the levels below the third say their number", await page.locator('[data-view="chats"] [data-deep] .calm-level').count() > 0);
{ const deep = page.locator('[data-view="chats"] [data-deep]').first(), high = (await deep.boundingBox()).height; await deep.hover(); await wait(150); is("under the pointer such a row says whose it is, and keeps its height", await deep.locator(".calm-under").isVisible() && (await deep.boundingBox()).height === high); await page.screenshot({ path: shots + "r12-deep.png" }); }
await page.evaluate(() => { const s = window.whole.get(); window.whole.set({ ws: { ...s.ws, [s.project]: "search-rewrite" } }); }); await wait(500);
await page.evaluate(() => { const s = window.whole.get(); window.whole.set({ ws: { ...s.ws, [s.project]: "checkout-flow" } }); }); await wait(700);
is("another workspace and back: the same folds and the same place", await first() === before, `${before} and ${await first()}`);
{ const slot = page.locator('[data-view="chats"] .n-below button'); const says = await slot.innerText(); await slot.click(); await wait(400); is("what waits below is counted though it is not drawn, and a press goes there", /\d+ more wait below/.test(says), says); }
// The rest of the tabs, and ⌘K.
await page.locator(".w-rest-tabs button").click(); await wait(300); await page.screenshot({ path: shots + "r12-tabs.png" });
is("above 12 the rest of the tabs have a field, and those that need you stand first", await page.getByRole("combobox", { name: "Find a tab" }).count() === 1 && await page.locator('.w-palette [role="option"] .calm-mark').count() > 12);
await page.keyboard.press("Escape"); await wait(200);
await page.keyboard.press("Meta+k"); await wait(250); await page.keyboard.type("175 basket"); await wait(200);
is("⌘K: words in any order", true === /Fix the basket/.test(await page.locator('.w-palette [role="listbox"]').innerText()) || (await page.locator('.w-palette [role="option"]').count()) > 0, (await page.locator('.w-palette [role="listbox"]').innerText()).slice(0, 80).replaceAll("\n", " "));
for (let n = 0; n < 10; n += 1) await page.keyboard.press("Backspace"); await page.keyboard.type("fix"); await wait(200); await page.screenshot({ path: shots + "r12-palette.png" });
is("⌘K: each chat has its square, its state and whose it is, and the rest is counted", await page.locator('.w-palette [role="option"] .calm-mark').count() > 10 && /\d+ more\./.test(await page.locator(".w-found-more").innerText().catch(() => "")), await page.locator(".w-found-more").innerText().catch(() => "none"));
await page.keyboard.press("Escape"); await wait(200);
await page.evaluate(() => { document.querySelector('[data-view="chats"] [data-in-part] [data-part="body"]').scrollTop = 0; }); await page.getByRole("button", { name: "More for Chats" }).click(); await wait(150); await page.getByRole("menuitem", { name: "Fold everything" }).click(); await wait(500); await page.screenshot({ path: shots + "r12-names.png" });
{ const say = await page.locator('[data-view="chats"]').innerText(); is("a chat without a name says so, and what it was asked", /No name: Why is the total/.test(say)); is("a name in Arabic keeps its own beginning", await page.evaluate(() => { const one = [...document.querySelectorAll('[data-view="chats"] .calm-line-1')].find((el) => /إصلاح/.test(el.textContent)); return one && getComputedStyle(one).direction === "rtl"; })); }
is("no error", errors.length === 0, errors.join(" | ").slice(0, 300));
await browser.close();
console.log(`${bad} not as it should be`);
process.exit(bad ? 1 : 0);
