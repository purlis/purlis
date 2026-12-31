// PROTOTYPE (#10909), throwaway: never merged. What attack 34 found: time that runs out is seen from everywhere, an opened ask stands wholly
// in view, the true reason of a press that does not count, and a chat that is back after a stop. `node one/runsout.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", shots = process.env.TMPDIR ?? "/tmp";
let bad = 0;
const ok = (is, says, saw = "") => { if (!is) bad++; console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(saw)?.slice(0, 400)); };
const hand = () => { const on = document.querySelector(".w-hand"), at = on.getBoundingClientRect(); return { says: on.innerText.trim(), label: on.ariaLabel, wide: Math.round(at.width * 10) / 10, right: Math.round(at.right), beside: Math.round([...document.querySelectorAll(".w-title button")].filter((one) => one.getBoundingClientRect().right <= at.left + 1).at(-1)?.getBoundingClientRect().right ?? 0), cut: on.scrollWidth > on.clientWidth + 1 }; };
const TIME = /^(\d\d? s|\d min)$/;
async function window_(query, width, height, does) {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${query}`, width, height });
  page.setDefaultTimeout(12_000);
  const wait = (ms) => page.waitForTimeout(ms), run = (what, ...more) => page.evaluate(what, ...more);
  await wait(700);
  /** An ask of 60 seconds from a chat of this or another project, put in as an arriving one is. */
  const soon = (project = 0, left = 58_000) => run(([project, left]) => {
    const s = window.whole.get(), id = s.order.find((one) => s.chats[one].project === project && s.chats[one].state === "working" && s.chats[one].ws !== s.ws[project]) ?? s.order.find((one) => s.chats[one].project === project);
    const ask = { ...window.notices.make("reach", id, project), until: Date.now() + left }; window.notices.add(ask); return ask.id;
  }, [project, left]);
  const opened = (id) => run((id) => { const card = document.querySelector(`[data-view="asks"] [data-ask="${id}"]`), list = card?.closest(".n-asks")?.getBoundingClientRect(), at = card?.getBoundingClientRect(); return at ? { open: card.querySelector(".w-answers") !== null, whole: at.top >= list.top - 1 && at.bottom <= list.bottom + 1, on: card.contains(document.activeElement) || card === document.activeElement, at: [at.top, at.bottom, list.top, list.bottom].map(Math.round) } : null; }, id);
  await does({ page, wait, run, soon, opened });
  ok(errors.length === 0, "no error on the page", errors);
  await browser.close();
}
await window_("", 1440, 900, async ({ page, wait, run, soon, opened }) => {
  const rest = await run(hand); ok(/^\d+\+?$/.test(rest.says), "at rest the hand has its number", rest);
  await run(() => window.settings.put({ open: true })); await wait(300);
  const id = await soon(); await wait(900); const now = await run(hand);
  ok(TIME.test(now.says) && now.right === rest.right && now.beside === rest.beside && now.wide > rest.wide && !now.cut, "Settings in front: the hand shows the time, grows to its left, and nothing beside it moves", [rest, now]);
  await page.screenshot({ path: `${shots}/runs-settings-${theme}.png` });
  await page.locator(".w-hand").click(); await wait(900); const at = await opened(id); ok(at?.open && at.whole && at.on, "a press opens that ask, wholly in view", at);
  ok(!TIME.test((await run(hand)).says), "in sight the number is back", await run(hand));
  // Asks closed by its icon.
  await run(() => window.whole.showEnd("right", "notices")); await wait(900); ok(TIME.test((await run(hand)).says), "Asks closed: the time", await run(hand));
  await run((id) => window.notices.withdraw([id], "elsewhere"), id); await run(() => window.whole.showEnd("right", "asks")); await wait(700);
  // Another project's.
  const far = await soon(1); await wait(900); const there = await run(hand); ok(TIME.test(there.says) && /one of them in/.test(there.label), "another project's: the time, and where it is", there);
  await page.locator(".w-hand").click(); await wait(1100); ok((await opened(far))?.open && await run(() => window.whole.get().project === 1), "a press goes there and opens it", await opened(far));
  await run((id) => window.notices.withdraw([id], "elsewhere"), far); await run(() => window.whole.set({ project: 0 })); await wait(400);
  // A row near the foot: opened, it is wholly in view.
  await run(() => { for (let at = 0; at < 14; at += 1) { const s = window.whole.get(), id = s.order.filter((one) => s.chats[one].project === 0)[at]; window.notices.add(window.notices.make("question", id)); } window.notices.put({ scope: "project" }); }); await wait(700);
  const low = await run(() => { const list = document.querySelector('[data-view="asks"] .n-asks'); list.scrollTop = 0; const row = [...list.querySelectorAll("[data-ask]")].filter((one) => !one.querySelector(".w-answers"))[3]; list.scrollTop += row.getBoundingClientRect().top - (list.getBoundingClientRect().bottom - 40); return row.dataset.ask; });
  const box = await page.locator(`[data-view="asks"] [data-ask="${low}"]`).boundingBox(); await wait(500); await page.mouse.click(box.x + box.width / 2, box.y + 14); await wait(700); const it = await opened(low); ok(it?.open && it.whole, "an ask opened near the foot stands wholly in view", it);
  // A chat that is back after a stop.
  const before = await run(hand); const back = await run(() => { const s = window.whole.get(), id = s.order.find((one) => s.chats[one].project === 0 && s.chats[one].state === "working" && s.chats[one].from === undefined && !window.notices.q().asks.some((ask) => ask.chat === one)); window.whole.open(id); return id; }); await wait(300);
  await run((id) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "idle", doing: "Back, waits for you" } } })), back); await wait(500);
  const row = await run((id) => { const one = document.querySelector(`[data-view="chats"] [data-row="${id}"]`), tab = document.querySelector(".w-tab[data-on]"); return { row: one?.innerText, hand: Boolean(one?.querySelector('[data-state="needs"]')), tab: Boolean(tab?.querySelector('[data-state="needs"]')), asks: document.querySelector(`[data-back="${id}"]`)?.innerText, n: window.whole.get().asks.filter((ask) => ask.project === 0).length }; }, back);
  ok(/Back, waits for you/.test(row.row ?? "") && row.hand && row.tab, "back after a stop: row and tab say it, with the hand", row); ok(/Back, waits for you/.test(row.asks ?? ""), "and Asks has it", row); void before;
});
await window_("", 554, 379, async ({ page, wait, run, soon, opened }) => {
  const rest = await run(hand), id = await soon(); await wait(1000); const now = await run(hand); ok((TIME.test(now.says) || (await opened(id))?.open) && (!TIME.test(now.says) || now.right === rest.right || rest.says === "") && !now.cut, "1024 by 700 at text 24, which is 554 by 379: the time or the ask is in sight", [rest, now, await opened(id)]);
  await page.screenshot({ path: `${shots}/runs-small-${theme}.png` });
});
console.log(bad ? `${bad} not as it should be` : "PASS");
