// PROTOTYPE (#10909), throwaway. One record: answers every ask of the scene, one after another, and after
// each compares every place that says so: the chats' own state, the list's marks and counts, the hand, the
// lines in the panes and the list of asks. `node prototype/one/agree.mjs`.
import { open } from "./look.mjs";
const { browser, page, errors } = await open({ query: "?bar=off" });
let bad = 0;
const said = (good, what, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more ? `: ${more}` : ""}`); };
const compare = () => page.evaluate(() => {
  const w = globalThis.whole.get(), { asks } = globalThis.notices.q();
  const mine = asks.filter((one) => one.project === w.project);
  const asking = new Set(mine.map((one) => one.chat).filter(Boolean));
  const wrong = [];
  const chats = Object.values(w.chats).filter((one) => one.project === w.project);
  for (const one of chats) if ((one.state === "needs") !== asking.has(one.id)) wrong.push(`state of ${one.name} is ${one.state}, asks ${asking.has(one.id)}`);
  const over = (id) => { const out = []; for (let at = w.chats[id]?.from; at && w.chats[at]; at = w.chats[at].from) out.push(at); return out; };
  for (const row of document.querySelectorAll('[data-view="chats"] [data-row][data-waits]')) {
    const id = row.dataset.row, chat = w.chats[id];
    if (!chat) continue;
    const under = [...asking].filter((one) => over(one).includes(id) && w.chats[one].ws === chat.ws).length;
    const folded = row.getAttribute("aria-expanded") === "false";
    const want = Number(asking.has(id)) + (folded ? under : 0);
    if (Number(row.dataset.waits) !== want) wrong.push(`row ${chat.name} says ${row.dataset.waits}, ${want} ask`);
    if (want > 0 && !row.querySelector('.calm-shape[data-state="needs"]')) wrong.push(`row ${chat.name} has no hand`);
    if (want === 0 && row.querySelector('.calm-shape[data-state="needs"]')) wrong.push(`row ${chat.name} has a hand and nothing asks`);
  }
  const hand = document.querySelector(".w-hand span")?.textContent ?? "0";
  if (!hand.endsWith("+") && Number(hand) !== mine.length) wrong.push(`the hand says ${hand}, ${mine.length} ask`);
  for (const pane of document.querySelectorAll("[data-pane]")) {
    const id = pane.dataset.pane;
    if (!w.chats[id]) continue;
    const line = pane.querySelector(".n-line, .n-asked-head, .n-over, .n-bell") !== null;
    // What is in sight in Asks is not said a second time in the pane.
    const told = mine.some((one) => one.chat === id && !globalThis.notices.q().inSight.includes(one.id));
    if (line !== told) wrong.push(`pane ${w.chats[id].name}: line ${line}, to be said ${told}`);
  }
  const listed = new Set([...document.querySelectorAll('[data-view="asks"] .n-asks [data-ask]')].map((one) => one.dataset.ask));
  if (document.querySelector('[data-view="asks"]')) for (const one of mine) if (!listed.has(one.id)) wrong.push(`${one.id} is not in the list`);
  const names = chats.map((one) => one.name);
  const twice = names.filter((one, at) => names.indexOf(one) !== at);
  if (twice.length) wrong.push(`two chats are called ${twice[0]}`);
  return { wrong, left: mine.length };
});
await page.evaluate(() => globalThis.notices.openAsks?.("project"));
await page.evaluate(() => { globalThis.whole.set({ right: { ...globalThis.whole.get().right, top: "asks" } }); globalThis.notices.put({ scope: "project" }); });
await page.waitForTimeout(400);
let now = await compare();
said(now.wrong.length === 0, `at first, ${now.left} asks`, now.wrong.join("; "));
for (let n = 0; n < 60 && now.left > 0; n++) {
  const id = await page.evaluate(() => { const { q } = globalThis.notices, w = globalThis.whole.get(); return q().asks.find((one) => one.project === w.project).id; });
  // As its refusal, its first choice or its yes would: through the answer itself.
  const row = page.locator(`[data-view="asks"] .n-asks [data-ask="${id}"]`);
  if (await row.evaluate((one) => one.matches("button"))) { await row.click(); await page.mouse.move(5, 5); await page.waitForTimeout(300); }
  const card = page.locator(`[data-view="asks"] [data-ask="${id}"]`);
  const no = card.locator("[data-no]");
  // A choice has to stand in sight for 1.5 s before it counts.
  if (!(await no.count())) { await card.locator("[data-choices] button, [data-yes]").first().scrollIntoViewIfNeeded(); await page.waitForTimeout(1900); }
  await (await no.count() ? no : card.locator("[data-choices] button, [data-yes]")).first().click();
  const gone = await page.waitForFunction((which) => !globalThis.notices.q().asks.some((one) => one.id === which), id, { timeout: 6000 }).then(() => true, () => false);
  await page.waitForTimeout(1200);
  now = await compare();
  const on = await page.evaluate(() => { const at = document.activeElement; return at.matches("[data-ask]") ? "the next ask" : at.matches(".n-ghost") && /Tell it why/.test(at.textContent) ? "the place of the no" : at.closest(".n-term") ? "a terminal" : at.matches(".n-asks") ? "the list" : `${at.tagName} ${at.className} ${(at.textContent ?? "").slice(0, 30)}`; });
  said(gone && now.wrong.length === 0 && (now.left > 0 ? on === "the next ask" || on === "the place of the no" : on !== "a terminal"), `${id} answered, ${now.left} left, the keyboard on ${on}`, now.wrong.join("; "));
  if (!gone) break;
}
said(errors.length === 0, "no errors", errors.join(" | ").slice(0, 400));
console.log(`${bad} not as it should be`);
await browser.close();
process.exit(bad ? 1 : 0);
