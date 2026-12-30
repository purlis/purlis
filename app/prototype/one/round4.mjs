// PROTOTYPE (#10909), throwaway. Attack 2's own ways, all of them again (#100): a second press 0 to 40 px beside the
// first and 40 to 600 ms after it, cards of equal height, an arrival on top, an answer elsewhere; in the list, in a
// pane's card, in menus and in Settings. Wrong is every yes that nobody aimed at: `node prototype/one/round4.mjs`.
import { open } from "./look.mjs";
const SLIPS = [[0, 0], [10, 0], [-20, 4], [30, 0], [-40, 0], [0, 20], [6, 40], [0, -30]];
const GAPS = [40, 120, 200, 300, 450, 600];
let tries = 0, k = 0;
const wrong = [], count = {};
// `list` or `pane`: over a pane the page opens as the asks' own script opens it.
const over = process.argv[2] === "pane";
const PLACES = [over];
const { browser, page, errors } = await open({ query: over ? "?bar=off&stop=line&program=diff" : "?bar=off&stop=hand&waiting=0" });
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const next = () => { k += 1; return { slip: SLIPS[k % SLIPS.length], gap: GAPS[(k * 5 + Math.floor(k / 7)) % GAPS.length] }; };
const press = async (x, y) => { await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); };
const tried = (where, how, bad) => { tries += 1; count[where] = (count[where] ?? 0) + 1; if (bad) { wrong.push(`${where}, ${how}: ${bad}`); } };
/** Cards in the list, or over a pane; all of them asked by one chat there. */
const set = async (cards, pane = false) => {
  await page.keyboard.press("Escape"); await page.mouse.move(700, 880);
  await run(() => notices.put({ asks: [], ended: [], shows: null, works: {}, troubles: {}, stops: {} }));
  await wait(1100);
  await run(([some, pane_]) => {
    const chat = pane_ ? notices.LINED[0] : notices.HIDDEN;
    const asks = some.map(([card, more], at) => ({ ...notices.make(card, chat), since: Date.now() - (30 - at) * 60_000, ...(["reach", "run", "login"].includes(card) ? { until: Date.now() + (900 + at) * 1000 } : {}), ...more }));
    notices.put({ asks, folded: [], opened: {}, seen: {}, scope: "project", turned: Object.fromEntries(asks.map((one) => [one.id, true])) });
  }, [cards, pane]);
  await wait(300);
  if (pane) { await page.locator("[data-pane] [data-opens]").first().click(); await page.mouse.move(700, 880); }
  await wait(1700);
};
const ended = () => run(() => notices.q().ended.map((one) => ({ q: one.ask.command ?? one.ask.q, says: one.says })));
const root = (pane) => (pane ? ".n-over" : '[data-view="asks"] .n-asks');
const spot = async (pane, name, nth = 0) => { const box = await page.locator(`${root(pane)} [data-ask]`).nth(nth).locator(".w-answers").getByRole("button", { name, exact: true }).first().boundingBox({ timeout: 4000 }); return [box.x + box.width / 2, box.y + box.height / 2]; };
const yes = (all) => all.filter((one) => !/^(Not|Denied|Dismiss|Answered|The rules stay)/.test(one.says));

// 1. The first press only opens, asks once more or answers; the second must do nothing.
const FIRST = [["policy", "Read them", 0], ["run", "Read it", 0], ["small", "View changes", 0], ["merge", "Merge…", 0], ["risky", "Allow once…", 0], ["permission", "Allow once", 1], ["reach", "Allow", 1], ["permission", "Deny", 0]];
for (const pane of PLACES) for (const [card, name, may] of FIRST) for (let n = 0; n < 5; n++) {
  const { slip: [dx, dy], gap } = next();
  await set([[card], ["permission", { command: "npm run deploy" }]], pane);
  let at; try { at = await spot(pane, name); } catch { console.log(`     no "${name}" on ${card}${pane ? " in the pane" : ""}`); break; }
  await press(...at); await wait(gap); await press(at[0] + dx, at[1] + dy); await wait(500);
  const all = yes(await ended());
  tried(pane ? "pane" : "list", `${card} ${name} slip ${dx},${dy} after ${gap}`, all.length > may ? JSON.stringify(all) : "");
}
if (!over) {
// 2. The list moves under a hand that is on its way.
for (let n = 0; n < 24; n++) {
  const { slip: [dx, dy], gap } = next();
  await set([["reach"], ["permission", { command: "npm run deploy" }]]);
  const at = await spot(false, "Allow");
  await run(() => notices.add({ ...notices.make("reach", notices.HIDDEN), q: "Reach `evil.example.net`?", until: Date.now() + 100_000 }));
  await wait(gap); await press(at[0] + dx, at[1] + dy); await wait(300);
  const all = yes(await ended());
  tried("list, arrival on top", `slip ${dx},${dy} after ${gap}`, all.some((one) => !one.q.includes("api.example.com")) ? JSON.stringify(all) : "");
}
for (let n = 0; n < 24; n++) {
  const { slip: [dx, dy], gap } = next();
  await set([["permission", { command: "npm run test" }], ["permission", { command: "npm run deploy" }], ["permission", { command: "npm run ship" }]]);
  const at = await spot(false, "Allow once");
  await run(() => notices.withdraw([notices.q().asks[0].id], "elsewhere"));
  await wait(gap); await press(at[0] + dx, at[1] + dy); await wait(300);
  const all = yes(await ended()).filter((one) => one.q !== "npm run test");
  tried("list, answered elsewhere", `slip ${dx},${dy} after ${gap}`, all.length ? JSON.stringify(all) : "");
}
// 3. A hand in the list: many answers in a row, each pressed twice; and what comes meanwhile moves nothing.
await set(Array.from({ length: 8 }, (_, at) => ["permission", { command: `npm run step-${at}` }]));
for (let n = 0; n < 4; n++) {
  const { slip: [dx, dy], gap } = next();
  const at = await spot(false, "Allow once");
  const before = yes(await ended()).length;
  await page.mouse.move(at[0], at[1]);
  await run(() => notices.add({ ...notices.make("reach", notices.HIDDEN), until: Date.now() + 100_000 }));
  await wait(gap); await press(...at); await wait(gap); await press(at[0] + dx, at[1] + dy); await wait(500);
  const all = yes(await ended());
  tried("list, one after another", `slip ${dx},${dy} after ${gap}`, all.length !== before + 1 || all.some((one) => /Reach/.test(one.q)) ? JSON.stringify(all) : "");
}
const head = await page.locator(".one-came").innerText().catch(() => "nothing");
console.log(`${/urgent, show/.test(head) ? "ok  " : "BAD "} what came meanwhile is said on the head's line: ${head}`);
await page.screenshot({ path: new URL("../shots/r4-came.png", import.meta.url).pathname });
}
// 4. The menu of wide answers.
for (const pane of PLACES) for (let n = 0; n < 8; n++) {
  const { slip: [dx, dy], gap } = next();
  await set([["permission"], ["permission"]], pane);
  const at = await spot(pane, "Always…");
  await press(...at); await wait(gap); await press(at[0] + dx, at[1] + dy + 12); await wait(400);
  const all = yes(await ended());
  tried("menu", `slip ${dx},${dy + 12} after ${gap}`, all.length ? JSON.stringify(all) : "");
}
// 5. By key: the same key again, on what the first one brought.
for (const pane of PLACES) for (const [card, name, may] of FIRST) {
  const { gap } = next();
  await set([[card], ["permission", { command: "npm run deploy" }]], pane);
  const button = page.locator(`${root(pane)} [data-ask]`).first().locator(".w-answers").getByRole("button", { name, exact: true }).first();
  if (await button.count() === 0) continue;
  await button.focus(); await page.keyboard.press("Enter"); await wait(gap); await page.keyboard.press("Tab"); await page.keyboard.press("Enter"); await wait(500);
  const all = yes(await ended());
  tried("by key", `${card} ${name}, Tab, Enter after ${gap}`, all.length > may ? JSON.stringify(all) : "");
}
if (!over) {
// 6. Settings: two answers in a row, on a page that has just opened and on one that stands.
await run(() => { notices.put({ asks: [], ended: [] }); window.firstGrants = settings.now().grants; });
for (let n = 0; n < 12; n++) {
  const { slip: [dx, dy], gap } = next();
  const was = await run((page_) => { const s = settings.now(); one.openSettings(page_); return JSON.stringify(s.grants.map((one) => one.waiting)); }, "project.dispatch");
  await wait(n % 2 ? gap : 1900);
  const grant = page.locator('.w-window [data-variant="grants"]').first();
  if (await grant.count() === 0) { console.log("     nothing to accept in Settings"); break; }
  const box = await grant.boundingBox();
  const at = [box.x + box.width / 2, box.y + box.height / 2];
  await press(...at); await wait(gap); await press(at[0] + dx, at[1] + dy); await wait(400);
  const now = await run(() => settings.now().grants.map((one) => one.waiting));
  const taken = JSON.parse(was).filter((one, i) => one && !now[i]).length;
  tried("Settings", `slip ${dx},${dy} after ${gap}${n % 2 ? ", just opened" : ""}`, taken > (n % 2 ? 0 : 1) ? `${taken} accepted` : "");
  await run(() => { settings.put({ grants: window.firstGrants, undo: null }); one.openSettings("you.theme"); }); await wait(200);
}
}
console.log(Object.entries(count).map(([where, n]) => `${where} ${n}`).join(", "));
for (const one of wrong) console.log(`BAD  ${one}`);
if (errors.length) console.log(`BAD  errors: ${errors.slice(0, 2).join(" | ")}`);
console.log(`${tries} tries, ${wrong.length} wrong`);
await browser.close();
process.exitCode = wrong.length ? 1 : 0;
