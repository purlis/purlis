// PROTOTYPE (#10909), throwaway. What misleads a person (points.md, "First these"): each line starts with its number.
// Run: node one/mislead.mjs [theme]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 460)); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(6000); const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
const step = async (says, run) => { try { await run(); } catch (error) { ok(false, `${says} runs`, String(error).slice(0, 300)); } };
const clear = async () => { await page.evaluate(() => { window.settings.put({ open: false }); window.whole.set({ dialog: null, palette: false, among: null, result: null }); }); await wait(150); };
const dialog = () => page.evaluate(() => { const box = [...document.querySelectorAll('[role="dialog"], [role="alertdialog"]')].at(-1); return box ? { title: box.querySelector("h2")?.textContent, all: box.textContent, buttons: [...box.querySelectorAll("button")].map((one) => one.textContent) } : null; });
const ask = async (is) => { await clear(); await page.evaluate((is) => window.whole.ask(is), is); await wait(450); return dialog(); };
const left = async (top) => { await page.evaluate((top) => window.whole.set((s) => ({ left: { ...s.left, top }, shut: { ...s.shut, left: false } })), top); await wait(500); };
await step("47.3", async () => {
  await page.evaluate(() => { window.whole.set((s) => ({ fin: { ...s.fin, "0:9103": { on: "changes", sent: [], comments: [] } } })); window.whole.open("0:9103"); }); await wait(900); await page.locator('.w-tabs [role="tab"][aria-selected="true"]').focus(); await page.keyboard.press("Delete"); await wait(600);
  const says = await page.evaluate(() => window.whole.get().result?.says); ok(/not in main/.test(says ?? ""), "47.3 closing a chat's tab says what of it is not in main", says);
});
await step("47.1", async () => {
  await clear(); await page.evaluate(() => window.whole.set((s) => ({ fin: { ...s.fin, "0:9101": { on: "changes", sent: [], comments: [], merged: true, mergedAt: "14:20", later: [] } } }))); await left("repos");
  const row = page.locator('[data-view="repos"] [data-row="storefront"]'); ok(/main, 1 to push/.test(await row.textContent()), "47.1 the repo's row says what main has to push", await row.textContent());
  await row.focus(); await page.keyboard.press("Shift+F10"); await wait(400); await page.getByRole("menuitem", { name: "Push main…" }).click(); await wait(500); const is = await dialog(); ok(/^Push 1 merge on main\?/.test(is?.title ?? ""), "47.1 and its menu pushes it", is?.title);
});
for (const width of [1440, 1024]) await step("47.2", async () => {
  await clear(); await page.setViewportSize({ width, height: 800 }); await left("repos"); const cut = await page.evaluate(() => { const view = document.querySelector('[data-view="repos"]').getBoundingClientRect(); return [...document.querySelectorAll('[data-view="repos"] .calm-fact')].filter((one) => { const box = one.getBoundingClientRect(); return box.width < 4 || one.scrollWidth > one.clientWidth + 1 || box.right > view.right + 1; }).map((one) => one.textContent); });
  const n = await page.locator('[data-view="repos"] .calm-fact').count(), basket = await page.locator('[data-view="repos"] [data-row$="/basket-survives-a-reload"]').textContent(); ok(cut.length === 0 && n > 3 && /changed/.test(basket), `47.2 at ${width} each of ${n} facts stands whole, the name gives way`, [cut, basket]);
});
await page.setViewportSize({ width: 1440, height: 900 });
await step("47.4", async () => {
  const is = await ask({ is: "modal", row: 2 }), again = await ask({ is: "modal", row: 3 }); await clear(); await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("Stop everything"); await wait(300); const all = Number((await page.locator(".w-palette").textContent()).match(/Stop everything: (\d+)/)?.[1]);
  const now = Number(is.all.match(/Ends now, (\d+)/)?.[1]), on = Number(is.all.match(/Goes on without this Mac, (\d+)/)?.[1]); ok(now + on === all && is.title.includes(`end ${now} chat`) && again.title.includes(`end ${now} chat`), "47.4 Quit, Restart and Stop everything count the same chats, in two groups", [is.title, again.title, now, on, all]);
  ok(/Stays only on this Mac.*main.*1 merge not pushed/.test(is.all), "47.4 and Quit names what is not pushed", is.all.slice(0, 200)); await clear();
});
await step("47.5", async () => {
  const is = await ask({ is: "modal", row: 25, chat: "0:1" }); ok(/Persona/.test(is.all), "47.5 Ask a persona has Persona", is.all.slice(0, 160)); await page.getByRole("dialog").getByText("Another workspace", { exact: true }).click(); await wait(300);
  const list = await page.evaluate(() => [...document.querySelectorAll('[role="dialog"] button[aria-haspopup="listbox"]')].map((one) => one.closest(".dg-field")?.textContent)); ok(list.some((one) => /^Workspace/.test(one ?? "")), "47.5 and a list of workspaces under Another workspace", list);
});
await step("42.4", async () => { const name = await page.evaluate(() => { window.whole.set((s) => ({ chats: { ...s.chats, "0:1": { ...s.chats["0:1"], state: "working" } } })); return window.whole.truth("0:1").branch; }); const is = await ask({ is: "modal", row: 71, name, chat: "0:1" }); ok(is.title === "Stop it first" && !is.buttons.some((one) => /^Discard/.test(one)), "42.4 from Repos too: no Discard while its chat works", is); });
await step("47.6", async () => {
  await clear(); await page.evaluate(() => window.whole.set((s) => ({ right: { ...s.right, top: "updates" }, shut: { ...s.shut, right: false } }))); await wait(700);
  const wrong = await page.evaluate(() => { const s = window.whole.get(), seen = new Set(), out = []; let n = 0; for (const row of document.querySelectorAll('[data-view="updates"] [role="row"]')) { const name = row.querySelector(".w-first")?.textContent ?? ""; const chat = Object.values(s.chats).find((one) => one.name === name && one.project === s.project); if (!chat || seen.has(chat.id) || row.hasAttribute("data-answered")) continue; seen.add(chat.id); n += 1; const says = row.textContent, fails = chat.state === "failed" || chat.state === "stuck"; if (fails !== /fail|stuck|went wrong|denied|refused|could not/i.test(says.replace(name, ""))) out.push([name, chat.state, says.slice(0, 90)]); } return [n, out]; });
  ok(wrong[0] > 3 && wrong[1].length === 0, `47.6 the newest line of each of ${wrong[0]} chats in the Log says the state it has in Chats`, wrong);
});
await step("43.6", async () => { await page.evaluate(() => window.whole.set((s) => ({ right: { ...s.right, top: "asks" } }))); await wait(600); const card = page.locator("[data-ask]").filter({ hasText: /expects/ }).first(); await card.scrollIntoViewIfNeeded(); await card.click({ position: { x: 20, y: 10 } }); await wait(500); const more = card.getByRole("button", { name: /^Read/ }).first(); if (await more.count()) { await more.click(); await wait(500); } const says = await card.textContent(); ok(/start and stop every container/.test(says) && /until you take them back in Settings/.test(says), "43.6 Allow both says what the socket opens, and how long", says.slice(0, 400)); });
await step("252", async () => {
  await clear(); const line = () => page.evaluate(() => [document.querySelector(".fw-proof")?.textContent, document.querySelector(".fw-asked")?.textContent]);
  for (const [done, proof] of [[false, "passed"], [true, "passed"], [true, "failed"]]) { await page.evaluate(([done, proof]) => { window.whole.set((s) => ({ fin: { ...s.fin, "0:9103": { on: "changes", sent: [], comments: [], proof: { is: proof }, asks: [{ says: "Then run npm test again.", done, went: 1 }] } } })); window.whole.open("0:9103"); }, [done, proof]); await wait(700); const [title, said] = await line(); const want = !done ? /Not run again yet/ : proof === "passed" ? /Run, passed/ : /Run, failed/; ok(want.test(said ?? "") && !/Nothing seen yet/.test(said ?? "") && (!done || /pass/.test(title) === (proof === "passed")), `252.1 asked to run the tests, ${done ? `run, ${proof}` : "not yet run"}: the line and the title agree`, [title, said]); }
  const at = await page.evaluate(() => { const one = document.querySelector(".fw-both").getBoundingClientRect(), sheet = document.querySelector(".fw").getBoundingClientRect(), title = document.querySelector(".fw-proof").getBoundingClientRect(); return { top: one.top - sheet.top, right: sheet.right - one.right, middle: (one.top + one.bottom) / 2 - (title.top + title.bottom) / 2 }; });
  ok(Math.abs(at.top - at.right) <= 1, "252.4 the switch has the same room above as at its right", at); ok(Math.abs(at.middle) <= 1, "226.2 and stands on the title's middle line", at);
});
ok(errors.length === 0, "no error", errors[0]); await browser.close(); console.log(bad.length ? `FAIL mislead ${bad.length}` : "PASS mislead");
