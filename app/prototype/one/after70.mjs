// PROTOTYPE (#10909), throwaway. What the fresh tester found on 277 (after-70.md, 70.1 to 70.9 and 245). Each part has to fail on 277.
//   node one/after70.mjs [dark|light]      ONLY=counts|stop|stopped|away|room|own|gone|form|low|names
//   PLANT=elsewhere|onlyworks|stillasks|keepsroom|ownwaits has to fail
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, plant = process.env.PLANT ? `&plant=${process.env.PLANT}` : "", bad = [];
const ok = (is, says, saw) => { if (!is) { bad.push(says); console.log("BAD", says, JSON.stringify(saw)?.slice(0, 420)); } };
async function part(name, run) {
  if (only && !only.split(",").includes(name)) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${plant}`, width: 1440, height: 900, scale: 1 });
  page.setDefaultTimeout(6000);
  const wait = (ms) => page.waitForTimeout(ms);
  await wait(1000);
  const until = async (is, ms = 4000) => { for (const end = Date.now() + ms; Date.now() < end; await wait(80)) if (await is()) return true; return false; };
  const press = async (way) => { const at = await way.boundingBox(); await page.mouse.move(at.x + at.width / 2 - 3, at.y + at.height / 2); await page.mouse.down(); await page.mouse.up(); await wait(100); };
  try { await run({ page, wait, until, press }); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 300)); }
  ok(errors.length === 0, `${name}: no error on the page`, errors[0]);
  await browser.close();
}
/** The numbers of the switch, and what truly belongs to each view, counted here from the chats themselves. */
const numbers = (page) => page.evaluate(() => {
  const s = window.whole.get(), asks = window.notices.q().asks.filter((one) => one.project === s.project), ws = s.ws[s.project];
  const stopped = (id) => s.chats[id]?.state === "idle" && s.chats[id].doing === "Stopped by you";
  const shown = [...document.querySelectorAll("[data-pane]")].map((one) => one.dataset.pane), live = asks.filter((one) => !stopped(one.chat));
  const said = [...document.querySelectorAll('[data-view="asks"] .w-seg')].map((one) => Number((/\d+/.exec(one.textContent) ?? ["0"])[0]));
  return { ws, said, true_: [live.filter((one) => shown.includes(one.chat)).length, live.filter((one) => s.chats[one.chat]?.ws === ws).length, live.length], shown };
});
await part("counts", async ({ page, wait }) => {
  const same = async (says) => { await wait(450); const now = await numbers(page); if (now.said.length === 3) ok(JSON.stringify(now.said) === JSON.stringify(now.true_), `70.2 each view counts its own: ${says}`, now); else ok(now.true_[2] === 0, `70.2 the switch is there: ${says}`, now); };
  await same("as it opens");
  const places = page.locator(".w-ws"), n = Math.min(5, await places.count());
  for (let at = 0; at < n; at++) { await places.nth(at).click(); await same(`place ${at}`); }
  await places.nth(1).click(); await wait(300);
  await page.evaluate(() => { const s = window.whole.get(), ids = [document.querySelector("[data-pane]").dataset.pane, Object.values(s.chats).find((one) => one.project === s.project && one.ws !== s.ws[s.project] && one.ws !== "Project root").id]; for (let at = 0; at < 10; at++) window.notices.add(window.notices.make(["question", "reach", "permission", "login", "question"][at % 5], ids[at % 2])); });
  await same("ten at once");
  for (let at = 0; at < 3; at++) { await page.evaluate(() => window.notices.withdraw([window.notices.q().asks[0].id], "elsewhere")); await same(`after one went, ${at}`); }
});
await part("stop", async ({ page, wait }) => {
  await page.evaluate(() => { const s = window.whole.get(), id = Object.values(s.chats).find((one) => one.ws === "Project root" && one.project === s.project).id; window.__id = id; window.whole.set((was) => ({ chats: Object.fromEntries(Object.entries(was.chats).map(([key, one]) => [key, one.ws === "Project root" && one.project === was.project ? { ...one, state: key === id ? "working" : "idle", doing: key === id ? "Thinking" : "Idle" } : one])) })); });
  await page.locator(".w-root").click(); await wait(500);
  const foot = () => page.locator(".w-stop-all").first().innerText().catch(() => "");
  ok(/^Stop 1\b/.test((await foot()).trim()), "70.1 the house's Stop means its one chat", await foot());
  await page.evaluate(() => window.notices.add(window.notices.make("question", window.__id))); await wait(500);
  const now = (await foot()).trim();
  ok(/^Stop 1\b/.test(now) && /Project root/.test(now), "70.1 and it still does when that chat needs the person", now);
  await page.locator(".w-stop-all").first().click(); await wait(500);
  const dialog = page.getByRole("dialog").last();
  ok(/Stop 1 chat\?/.test(await dialog.innerText()), "70.1 its question names one chat", (await dialog.innerText()).slice(0, 200));
  ok(await dialog.getByRole("button", { name: /^Stop all \d+ chats in lantern/ }).count() === 1, "70.1 the whole project is a named press of its own in it", (await dialog.innerText()).slice(0, 300));
});
await part("stopped", async ({ page, wait }) => {
  const ids = await page.evaluate(() => { const s = window.whole.get(), on = Object.values(s.chats).filter((one) => one.project === s.project && one.ws === s.ws[s.project] && !one.from).slice(0, 2).map((one) => one.id); window.notices.put({ asks: [{ ...window.notices.make("permission", on[0]), id: "s-right", until: undefined }, { ...window.notices.make("question", on[0]), id: "s-question", until: undefined }, { ...window.notices.make("permission", on[1]), id: "s-other", until: undefined }], ended: [], turned: { "s-question": true } }); return on; });
  await wait(500); await page.evaluate((id) => window.whole.stopChat(id), ids[0]); await wait(600);
  const left = await page.evaluate(() => window.notices.q().asks.map((one) => one.id));
  ok(!left.includes("s-right"), "70.4 what it asked a right for ends with the chat", left);
  ok(left.includes("s-question") && left.includes("s-other"), "70.4 its question, and the others' asks, stay", left);
  const now = await numbers(page); ok(now.said.at(-1) === 1 || now.said.length === 0, "70.4 nothing counts the question of a stopped chat", now);
  ok(/^\D*1\D*$/.test(await page.locator(".w-hand").first().innerText()), "70.4 nor does the hand", await page.locator(".w-hand").first().innerText());
  const card = page.locator('[data-view="asks"] [data-ask="s-question"]').first();
  ok(/Stopped by you/.test(await card.innerText()), "70.4 its card says so before any press", await card.innerText());
  const write = card.locator("[data-write]"); if (await write.count()) { await write.click(); await wait(300); }
  ok(/Send and start/.test(await card.innerText()), "70.4 and its button says that it starts it", await card.innerText());
});
await part("away", async ({ page, wait }) => {
  const at = await page.evaluate(() => { const box = document.querySelector(".w-project-now").getBoundingClientRect(); return { inside: document.querySelector(".w-project-now").textContent.trim(), bottom: box.bottom, others: [...document.querySelectorAll(".w-away button")].map((one) => ({ text: one.textContent, top: one.getBoundingClientRect().top, says: one.getAttribute("aria-label") })) }; });
  ok(!/\d/.test(at.inside), "70.8 no number of another project on this one's letter", at);
  ok(at.others.length === 1 && at.others[0].top >= at.bottom && /\d/.test(at.others[0].text), "70.8 it has a place under it, and says whose", at);
  const icon = () => page.evaluate(() => document.querySelector(".w-view-icon").getBoundingClientRect().top), before = await icon();
  await page.evaluate(() => window.notices.put((s) => ({ asks: s.asks.filter((one) => one.project === window.whole.get().project) }))); await wait(300);
  ok(await icon() === before, "70.8 and nothing moves when it goes", [before, await icon()]);
});
await part("room", async ({ page, wait, until, press }) => {
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put({ asks: Array.from({ length: 10 }, (_, at) => ({ ...window.notices.make("permission", id), id: `r${at}`, until: undefined, command: `npm run step-${at}`, short: `Run npm run step-${at}` })), ended: [], turned: {} }); });
  await wait(1900);
  const list = page.locator('[data-view="asks"] .n-asks').first(), view = await list.boundingBox();
  const state = () => list.evaluate((el) => { const box = el.getBoundingClientRect(), live = [...el.querySelectorAll("[data-ask]")].map((one) => one.getBoundingClientRect()), ghosts = [...el.querySelectorAll("[data-ghost]")].map((one) => one.getBoundingClientRect()).filter((one) => one.bottom > box.top && one.top < box.bottom); return { empty: Math.round(ghosts.reduce((sum, one) => sum + one.height, 0)), first: live[0] ? Math.round(live[0].top - box.top) : null, high: box.height, n: live.length }; });
  for (let n = 0; n < 8; n++) {
    const no = list.locator("[data-ask] [data-no]").first();
    // A row opens by a press, as a person would.
    if (await no.count() === 0) { await press(list.locator(".n-row").first()); await wait(300); }
    const had = (await state()).n;
    ok(await until(async () => { await press(list.locator("[data-ask] [data-no]").first()); await wait(150); return (await state()).n < had; }, 9000), `70.3 answer ${n} counts`, await state());
    await wait(250); const now = await state();
    ok(now.first === null || now.first < now.high - 60, `70.3 after answer ${n} the next ask is in sight`, now);
  }
  await page.mouse.move(700, 500); await wait(1000);
  const left = await state();
  ok(left.empty < 130, "70.3 a moment after the hand left no more than one card's room is empty", left);
  ok(left.first !== null && left.first < 130, "70.3 and the next ask stands at the top", left);
  // One with a time comes while the hand is in the list.
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put((s) => ({ asks: [...s.asks, ...Array.from({ length: 5 }, (_, at) => ({ ...window.notices.make("permission", id), id: `t${at}`, until: undefined }))] })); });
  await wait(700); await page.mouse.move(view.x + 60, view.y + 40); await wait(300);
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put((s) => ({ asks: [...s.asks, { ...window.notices.make("reach", id), id: "soon", until: Date.now() + 60_000 }] })); });
  await wait(400);
  const order = await list.evaluate((el) => [...el.querySelectorAll("[data-ask]")].map((one) => one.dataset.ask));
  ok(order.indexOf("soon") === 1, "70.3 an ask with a time is the first below the hand", order);
});
await part("own", async ({ page, wait, press }) => {
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put({ asks: [{ ...window.notices.make("permission", id), id: "mine", until: undefined }], ended: [], scope: "project" }); });
  await wait(2200);
  const seg = (at) => page.locator('[data-view="asks"] .w-seg').nth(at);
  await press(seg(0)); await wait(200); await press(page.locator('[data-view="asks"] [data-ask="mine"] [data-yes]').first()); await wait(300);
  const gone = await page.evaluate(() => { const q = window.notices.q(); return !q.asks.some((one) => one.id === "mine") || q.works.mine !== undefined; });
  ok(gone, "70.7 after the person's own switch the first press counts", await page.locator(".n-told").innerText().catch(() => ""));
  // What comes by itself still waits, and every press that is not counted says why, in sight.
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put({ asks: [{ ...window.notices.make("permission", id), id: "new", until: undefined }], ended: [], turned: { new: true } }); });
  await wait(300); await press(page.locator('[data-view="asks"] [data-ask="new"] [data-yes]').first());
  const told = await page.evaluate(() => { const word = document.querySelector(".n-told"), at = word?.getBoundingClientRect(); return { says: word?.textContent ?? "", seen: !!at && at.width > 20 && at.top >= 0 && at.bottom <= innerHeight && at.right <= innerWidth + 1, still: window.notices.q().asks.some((one) => one.id === "new") }; });
  ok(told.still, "70.7 what came by itself still waits", told);
  ok(told.seen && /Too soon|Not counted/.test(told.says), "70.7 and a press that is not counted says so", told);
});
await part("gone", async ({ page, wait }) => {
  await page.evaluate(() => { const id = document.querySelector("[data-pane]").dataset.pane; window.notices.put({ asks: [{ ...window.notices.make("ci2", "0:77777"), id: "g" }, { ...window.notices.make("ci2", id), id: "h" }], ended: [], turned: { g: true, h: true } }); }); await wait(600);
  const [a, b] = await page.evaluate(() => ["g", "h"].map((id) => { const card = document.querySelector(`[data-view="asks"] [data-ask="${id}"]`), head = card?.querySelector("h3"); return { icon: !!card?.querySelector(".n-kind"), left: head && Math.round(head.getBoundingClientRect().left - card.getBoundingClientRect().left), weight: head && getComputedStyle(head).fontWeight, text: card?.innerText }; }));
  ok(a.icon && a.left === b.left && a.weight === b.weight, "70.9 the card of a gone chat is the same card", [a, b]);
  ok(/Its chat is gone/.test(a.text) && /Dismiss/.test(a.text), "70.9 with one line more and a way out", a);
});
await part("form", async ({ page, wait }) => {
  await page.evaluate(() => window.whole.ask({ is: "workspace" })); const field = page.getByRole("dialog").locator("input").first(); await field.waitFor();
  await field.fill("zebra-stripes"); await page.keyboard.press("Enter"); await wait(600);
  ok(await page.evaluate(() => window.whole.get().ws[window.whole.get().project]) === "zebra-stripes", "245 a form sends at the first Return", await page.evaluate(() => [document.querySelector(".n-told")?.textContent, document.querySelector('[role="dialog"]')?.innerText?.slice(0, 120)]));
});
await part("low", async ({ page, wait }) => {
  const low = page.locator('.w-side [data-ask="question-4"]').first(); await low.click(); await wait(2100);
  const button = low.locator(".w-answers[data-choices] button").first(), box = await button.boundingBox(); await button.click();
  const under = () => page.evaluate(([x, y]) => { const at = document.elementFromPoint(x, y)?.closest("[data-ghost], [data-ask]"); return at?.dataset.ghost ?? at?.dataset.ask ?? null; }, [box.x + 20, box.y + 10]);
  for (const ms of [200, 500, 900]) { await wait(ms); ok((await page.locator('[data-ghost="question-4"]').count()) === 1 && (await under()) === "question-4", "70.3 the answer just given stays under the hand, also low in the column", await under()); }
});
await part("names", async ({ page, wait }) => {
  const bar = await page.evaluate(() => { const at = (one) => { const el = document.querySelector(one), box = el?.getBoundingClientRect(); return { says: el?.innerText.trim(), left: box?.left, weight: el && getComputedStyle(el).fontWeight }; }; return { title: at(".w-title-name .w-project"), root: at(".w-root"), first: at(".w-workspaces .w-ws") }; });
  ok(bar.title.says === "lantern" && Number(bar.title.weight) < 500 && bar.title.left < bar.root.left && bar.root.left < bar.first.left, "70.5 the project's name stands first, quiet, then the house, then the workspaces", bar);
  ok(bar.root.says === "Project root", "70.5 the house is called Project root in the title bar", bar);
  const fits = await page.evaluate(() => { const button = document.querySelector(".w-title-name button").getBoundingClientRect(), name = document.querySelector(".w-title-name .w-project"); return { button: button.width, name: name.scrollWidth, shown: name.clientWidth }; });
  ok(fits.button >= fits.name && fits.shown >= fits.name, "70.5 the name's button is as wide as the name", fits);
  await page.locator(".w-title-name button").click(); await wait(300);
  const rows = await page.getByRole("menuitem").allInnerTexts(); ok(rows.some((one) => /^Save all/.test(one.trim())) && rows.some((one) => /^Close the project/.test(one.trim())), "70.5 a press on the name opens the project's menu", rows);
  await page.keyboard.press("Escape"); await wait(200);
  await page.evaluate(() => window.whole.set((s) => ({ chats: Object.fromEntries(Object.entries(s.chats).filter(([, one]) => one.ws !== "Project root")), order: s.order.filter((id) => s.chats[id]?.ws !== "Project root"), tabs: s.tabs.filter((one) => one.ws !== "Project root") })));
  await page.locator(".w-root").click(); await wait(600);
  const stage = await page.locator(".w-start").first().innerText().catch(() => "");
  ok(/^Project root: for work on the project itself, outside every workspace\./.test(stage.trim()), "70.6 the empty house says first what it is", stage);
});
console.log(bad.length ? `FAIL after70 ${bad.length}` : "PASS after70");
process.exit(bad.length ? 1 : 0);
