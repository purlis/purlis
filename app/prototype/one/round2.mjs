// PROTOTYPE (#10909), throwaway. What attack 2 (forty asks, a tired hand) found, pressed again with a hand that
// slips and a list that moves: `node prototype/one/round2.mjs`. Pictures in shots/r2-*.png.
import { open } from "./look.mjs";
let bad = 0;
const said = (good, what, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const shots = new URL("../shots/", import.meta.url).pathname;
const { browser, page, errors } = await open({ query: "?bar=off&stop=hand&waiting=0" });
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const take = (name) => page.screenshot({ path: `${shots}r2-${name}.png` });
const step = async (name, act) => { try { await act(); } catch (error) { said(false, `${name} could not be pressed`, String(error.message).split("\n").slice(0, 2).join(" ")); } };
/** These asks and no others, every one open, the pointer away, and time enough for the list to have settled. */
const set = async (cards, settle = 1700) => {
  await page.keyboard.press("Escape"); await page.mouse.move(700, 500);
  await run((some) => {
    const asks = some.map(([card, more], at) => ({ ...notices.make(card, notices.HIDDEN), since: Date.now() - (30 - at) * 60_000, ...(card === "reach" || card === "run" || card === "login" ? { until: Date.now() + (900 + at) * 1000 } : {}), ...more }));
    notices.put({ asks, folded: [], ended: [], works: {}, troubles: {}, stops: {}, shows: null, opened: {}, seen: {}, scope: "project", turned: Object.fromEntries(asks.map((one) => [one.id, true])) });
  }, cards);
  await wait(settle);
};
const ended = () => run(() => notices.q().ended.map((one) => `${one.ask.command ?? one.ask.short}: ${one.says}`));
const spot = async (name, nth = 0) => { const box = await page.locator('[data-view="asks"] article').nth(nth).getByRole("button", { name, exact: true }).boundingBox({ timeout: 3000 }); return [box.x + box.width / 2, box.y + box.height / 2]; };

await step("slip", async () => {
  const wrong = [];
  let n = 0;
  for (const card of ["policy", "run", "small"]) for (const [dx, dy] of [[0, 0], [15, 0], [22, 0], [-20, 6], [10, 20], [0, -22]]) for (const gap of [120, 700, 2600]) {
    await set([[card]]);
    const name = card === "policy" ? "Read them" : card === "run" ? "Read it" : "View changes";
    const [x, y] = await spot(name);
    await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); await wait(gap);
    await page.mouse.move(x + dx, y + dy); await page.mouse.down(); await page.mouse.up(); await wait(250);
    n += 1;
    const now = await ended();
    if (now.length) wrong.push(`${card} ${dx},${dy} after ${gap}: ${now}`);
  }
  said(wrong.length === 0, `read, then a second press up to 22 px beside it, ${n} times, up to 2.6 s later`, wrong.slice(0, 4).join(" | "));
});
await step("then its yes", async () => {
  await set([["policy"]]);
  const [x, y] = await spot("Read them");
  await page.mouse.click(x, y); await wait(400);
  const box = await page.locator('[data-view="asks"] article [data-yes]').boundingBox();
  const under = await run(() => { const card = document.querySelector('[data-view="asks"] article'); return card.querySelector("[data-folded]").getBoundingClientRect().bottom <= card.querySelector("[data-yes]").getBoundingClientRect().top + 1; });
  said(under && Math.hypot(box.x + box.width / 2 - x, box.y + box.height / 2 - y) > 40, "after reading, its yes stands under the text, in another place");
  await take("policy");
  await page.mouse.move(700, 500); await page.locator('[data-view="asks"] article [data-yes]').scrollIntoViewIfNeeded(); await page.waitForFunction(() => { const one = document.querySelector('[data-view="asks"] article [data-yes]'); return one && one.getAttribute('aria-disabled') !== 'true' && !one.hasAttribute('data-early'); }, undefined, { timeout: 20_000 }); await wait(100);
  const at = await page.locator('[data-view="asks"] article [data-yes]').boundingBox();
  await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(700);
  said((await ended()).length === 1, "and a press that came to it counts", (await ended()).join());
});
await step("arrives on top", async () => {
  const wrong = [];
  for (const late of [0, 150, 400, 600]) {
    await set([["reach"]]);
    const [x, y] = await spot("Allow");
    await run(() => notices.add({ ...notices.make("reach", notices.HIDDEN), q: "Reach `api.examp1e.com`?", short: "Reach api.examp1e.com", until: Date.now() + 100_000 }));
    await wait(late);
    await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); await wait(400);
    const now = await run(() => notices.q().ended.map((one) => one.ask.q));
    if (now.some((one) => one.includes("examp1e"))) wrong.push(late);
  }
  said(wrong.length === 0, "a click on its way, as another ask comes on top, answers neither", wrong.join());
  await take("arrive");
});
await step("answered elsewhere", async () => {
  const wrong = [];
  for (const late of [0, 150, 400, 600]) {
    await set([["permission", { command: "npm run test", short: "Run npm run test" }], ["permission", { command: "npm run deploy", short: "Run npm run deploy" }]]);
    const [x, y] = await spot("Allow once");
    await run(() => notices.withdraw([notices.q().asks[0].id], "elsewhere"));
    await wait(late);
    await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); await wait(400);
    if ((await ended()).some((one) => one.startsWith("npm run deploy"))) wrong.push(late);
  }
  said(wrong.length === 0, "a click on its way, as the first goes, does not allow the second", wrong.join());
});
await step("as it is", async () => {
  await set([["permission", { command: "echo `rm -rf ~/work`", short: "Run echo `rm -rf ~/work`" }], ["permission", { command: "npm test\nrm -rf ~/work", short: "Run it" }], ["reach", { q: "Reach `api.examp1e.com`?", short: "Reach api.examp1e.com" }]]);
  const text = await run(() => [...document.querySelectorAll('[data-view="asks"] article')].map((one) => one.innerText).join("\n"));
  said(text.includes("`rm -rf ~/work`"), "a command keeps its backticks");
  said(/npm test ⏎\s*\n\s*rm -rf/.test(text), "a command of two lines is drawn as two");
  said(text.includes("First time in this project"), "what was never allowed here says so");
  said(/Not\s+api\.example\.com, which you know/.test(text), "a host one letter apart is named");
  await take("raw");
});
await step("seen", async () => {
  await set([["ci6"]]);
  await page.locator('[data-view="asks"] article').getByRole("button", { name: "View changes" }).click(); await wait(1300);
  await page.locator(".n-view-scroll").hover();
  for (let n = 0; n < 24; n++) { await page.mouse.wheel(0, 260); await wait(70); }
  said(await run(() => document.querySelector(".n-view [data-yes]")?.getAttribute("aria-disabled") === "true"), "a flick through six files does not turn Push on");
  const said_ = await page.locator(".n-view footer").innerText();
  await run(() => { document.querySelector(".n-view-scroll").scrollTop = 0; });
  for (let n = 0; n < 40; n++) { await wait(1250); const end = await run(() => { const one = document.querySelector(".n-view-scroll"); one.scrollTop += one.clientHeight - 100; return document.querySelector(".n-view [data-yes]")?.getAttribute("aria-disabled") !== "true"; }); if (end) break; }
  said(await run(() => document.querySelector(".n-view [data-yes]")?.getAttribute("aria-disabled") !== "true"), "read screen by screen, Push comes", said_.split("\n")[0].slice(0, 90));
  said(/not opened/.test(await page.locator(".n-view footer").innerText()), "its foot says how many others were not opened", (await page.locator(".n-view footer").innerText()).split("\n")[0]);
  await take("push");
  await page.keyboard.press("Escape");
});
await step("a wide yes", async () => {
  await set([["permission"], ["permission"]]);
  await page.locator('[data-view="asks"] article').first().getByRole("button", { name: "Always…" }).click(); await wait(700);
  await run(() => { for (let n = 0; n < 3; n++) notices.add(notices.make("permission", notices.HIDDEN)); }); await wait(1700);
  await page.getByRole("menuitem", { name: /Always allow in this project/ }).click(); await wait(700);
  said((await ended()).length === 2 && await run(() => notices.q().asks.length) === 3, "it answers as many as the menu named", (await ended()).join(" | "));
  await page.locator('[data-view="asks"] .n-ghost').getByRole("button", { name: "Undo" }).first().click(); await wait(200);
  said(/2 have run already/.test((await ended()).join()), "Undo says what has run already", (await ended()).join(" | ").slice(0, 160));
});
await step("tab", async () => {
  await set([["question"]]);
  await page.locator('[data-view="asks"] article').focus(); await page.keyboard.press("Tab"); await wait(100);
  said(await run(() => document.activeElement.dataset.write !== undefined), "on a question Tab goes to Write… first", await run(() => document.activeElement.textContent));
});
await step("holes", async () => {
  await set(Array.from({ length: 9 }, () => ["permission"]));
  for (let n = 0; n < 3; n++) { const [x, y] = await spot("Allow once"); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); await wait(400); }
  const list = page.locator('[data-view="asks"] .n-asks');
  const before = await list.evaluate((one) => one.scrollHeight);
  await list.hover(); await page.mouse.wheel(0, 700); await wait(400);
  const [after, stays] = await run(() => { const one = document.querySelector('[data-view="asks"] .n-asks'); return [one.scrollHeight, document.querySelectorAll('[data-view="asks"] .n-ghost').length]; });
  said(after < before - 60 && stays === 3, "the room of answered asks goes once they are out of sight", `${before} to ${after}`);
});
said(errors.length === 0, "no errors", errors.slice(0, 2).join(" | "));
console.log(`${bad} not as it should be`);
await browser.close();
process.exitCode = bad ? 1 : 0;
