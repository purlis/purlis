// PROTOTYPE (#10909), throwaway: never merged. "In view" means a person could read it: one reader for Push, Merge, Allow and Done. And a stopped
// chat that is answered, a field that closes because something else was pressed, files nobody opened. node one/inview.mjs [theme]
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", dir = `shots/inview/${theme}`;
mkdirSync(dir, { recursive: true });
let bad = 0;
const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : (JSON.stringify(more) ?? "").slice(0, 400)); };
async function on(query, width, height, job) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${query}`, width, height, scale: 2 });
  page.setDefaultTimeout(6000);
  const wait = (ms) => page.waitForTimeout(ms);
  await wait(900);
  try { await job(page, wait); } catch (error) { check(`runs: ${query || "plain"} ${width}`, false, String(error).split("\n").slice(0, 2).join(" ")); await page.screenshot({ path: `${dir}/bad-${bad}.png` }); }
  check(`no error in the console (${query || "plain"} ${width})`, errors.length === 0, errors.slice(0, 2));
  await browser.close();
}
const openPush = (page) => page.evaluate(() => { const ask = window.notices.q().asks.find((one) => one.kind === "push" && one.files?.length) ?? window.notices.q().asks.find((one) => one.files?.length); window.__ask = ask?.id; return ask?.id; });
// 1. An act that says "read" never comes on while something lies over its lines. `covered` plants the old reader: it must be caught.
for (const [query, want] of [["", false], ["&plant=covered", true]]) await on(query, 554, 379, async (page, wait) => {
  await page.evaluate(() => window.whole.set({ shut: {} })); await wait(400);
  const row = page.locator('[data-view="chats"] [data-row="0:9101"]').first(); await page.locator('[data-view="chats"] [data-row]').first().hover();
  for (let n = 0; n < 14 && !await row.count(); n += 1) { await page.mouse.wheel(0, 120); await wait(120); }
  await row.scrollIntoViewIfNeeded(); await row.click(); await wait(900);
  if (!want) { const over = await page.evaluate(() => { const on = document.querySelector(".fw-body").getBoundingClientRect(); return !document.querySelector(".fw").contains(document.elementFromPoint(on.left + 8, on.top + on.height / 2)); }); await page.screenshot({ path: `${dir}/row-554.png` }); check("a finished chat pressed in the list folds the list that lay over it", !over, over); }
  await page.evaluate(() => { const on = document.querySelector(".fw-body").getBoundingClientRect(), lid = document.createElement("div"); lid.id = "lid"; lid.style.cssText = `position:fixed;z-index:99;background:#777;top:${on.top}px;height:${on.height}px;right:0;width:${Math.round(on.width * 0.4)}px`; document.body.append(lid); });
  for (let n = 0; n < 14; n += 1) { await page.evaluate((to) => { document.querySelector(".fw-body").scrollTop = to; }, n * 90); await wait(330); }
  const left = await page.evaluate(() => window.whole.truth("0:9101").unseen.length), many = await page.evaluate(() => window.whole.truth("0:9101").many);
  check(want ? "the planted reader reads through a cover (so the check can fail)" : "nothing is read while something lies over the right end of its lines", want ? left < many : left === many, { left, many });
  if (want) return;
  await page.evaluate(() => document.querySelector("#lid").remove());
  for (let n = 0; n < 26; n += 1) { await page.evaluate((to) => { document.querySelector(".fw-body").scrollTop = to; }, n * 60); await wait(1700); if (await page.evaluate(() => window.whole.truth("0:9101").unseen.length) === 0) break; }
  check("uncovered and scrolled through, it is read", await page.evaluate(() => window.whole.truth("0:9101").unseen.length) === 0, await page.evaluate(() => window.whole.truth("0:9101").unseen));
});
// 2. The list of asks folds away when a page to be read opens over the same room.
await on("", 1024, 700, async (page, wait) => {
  await page.locator("button", { hasText: /^8$/ }).first().click(); await wait(600);
  const id = await openPush(page);
  await page.evaluate(async (one) => { const card = document.querySelector(`[data-view="asks"] [data-ask="${one}"]`); card?.scrollIntoView({ block: "center" }); }, id);
  await wait(1900);
  await page.locator(`[data-view="asks"] [data-ask="${id}"] button`, { hasText: /View changes|Read the brief|^View$/ }).first().click(); await wait(1200);
  const over = await page.evaluate(() => [...document.querySelectorAll(".w-side[data-over]")].filter((one) => one.getBoundingClientRect().width > 0 && getComputedStyle(one).visibility !== "hidden").length);
  await page.screenshot({ path: `${dir}/push-1024.png` });
  check("nothing lies over the page that is read", over === 0, over);
});
// 3. A field that closes because something else was pressed keeps its words and takes no keyboard. 4. What was not opened was not read.
await on("", 1440, 900, async (page, wait) => {
  await page.evaluate(() => { const s = window.whole.get(); window.whole.set({ fin: { ...s.fin, "0:9104": { on: "changes", sent: [], comments: [] } } }); window.whole.open("0:9104"); }); await wait(700);
  const fw = page.locator(".fw:visible").first();
  await fw.locator("[data-line]").nth(1).click(); await wait(250); await page.keyboard.type("Keep this one");
  await page.locator('[data-view="chats"] [data-row]').nth(1).click(); await wait(500);
  const kept = await page.evaluate(() => window.whole.get().fin["0:9104"].comments?.map((one) => one.says));
  const at = await page.evaluate(() => { const on = document.activeElement, line = on?.closest("li[data-line]"); return line ? line.outerHTML.slice(0, 200) : null; });
  check("words typed are kept when something else is pressed", kept?.includes("Keep this one"), kept); check("and the keyboard stays where the person pressed", !at, at);
  await page.evaluate(() => window.whole.open("0:9104")); await wait(600);
  await fw.locator("[data-line]").nth(0).click(); await wait(250); await page.keyboard.type("And this"); await page.keyboard.press("Enter"); await wait(300);
  check("after Return it goes back to its line", await page.evaluate(() => !!document.activeElement?.closest("li[data-line]")), null);
  const t = () => page.evaluate(() => window.whole.truth("0:9104").unopened.length), had = await t();
  check("31 files were not opened", had === 31, had);
  const lock = fw.locator('section[aria-label="package-lock.json"] button').first(); await lock.scrollIntoViewIfNeeded(); await page.screenshot({ path: `${dir}/generated.png` });
  check("the lock file stands outside the fold", await lock.isVisible(), null);
  await lock.click(); await fw.locator('section[aria-label="package-lock.json"] .pg-code').scrollIntoViewIfNeeded(); await wait(1500);
  check("opened and in view, it counts", await t() === had - 1, await t());
  await page.screenshot({ path: `${dir}/lock.png` });
  const says = await page.evaluate(() => document.querySelector(".fw-foot")?.innerText);
  check("the foot or the button says how many were not opened", /30 (generated )?files not opened/.test(says ?? "") || /not read yet/.test(says ?? ""), says);
});
// 5. One state of a chat through Stop, an answer and no Undo.
await on("", 1440, 900, async (page, wait) => {
  const id = await page.evaluate(() => { const s = window.whole.get(), ask = window.notices.q().asks.find((one) => one.choices && one.project === s.project && one.chat); return ask && [ask.id, ask.chat]; });
  await page.evaluate((one) => { window.whole.open(one); window.whole.stopChat(one); }, id[1]); await wait(500);
  const state = () => page.evaluate((one) => { const chat = window.whole.get().chats[one]; return { state: chat.state, doing: chat.doing, foot: document.querySelector(".w-foot")?.innerText, asks: window.notices.q().asks.filter((two) => two.chat === one).length }; }, id[1]);
  const stopped = await state(); check("stopped, and it says so", stopped.state === "idle" && stopped.doing === "Stopped by you", stopped);
  await page.screenshot({ path: `${dir}/stopped.png` });
  if (stopped.asks === 0) { check("its question went with the stop, or can still be answered", true); return; }
  const card = page.locator(`[data-ask="${id[0]}"]`).first(); await card.scrollIntoViewIfNeeded(); await card.click(); await wait(2100); await page.screenshot({ path: `${dir}/question.png` });
  await page.locator(`[data-ask="${id[0]}"] [data-choices] button:visible`).first().click(); await wait(900);
  const after = await state(); await page.screenshot({ path: `${dir}/answered.png` });
  check("an answer starts it again and says so, once", after.state === "working" && /started it again/.test(after.doing) && !/Stopped/.test(after.foot ?? ""), after);
});
console.log(bad ? `FAIL ${bad}` : "PASS");
process.exit(bad ? 1 : 0);
