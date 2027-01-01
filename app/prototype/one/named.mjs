// PROTOTYPE (#10909), throwaway. 46.7: a question names the row it was asked from, never the sample's. And 57.4 to 57.11, the smaller points of "every dialog by keys".
// Run: node one/named.mjs [theme]; ONLY=names|keys runs one part.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(6000); const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
const step = async (says, run) => { try { await run(); } catch (error) { ok(false, `${says} runs`, String(error).slice(0, 300)); } };
const at = () => page.evaluate(() => { const on = document.activeElement; return `${on.tagName} ${(on.getAttribute("aria-label") ?? on.textContent ?? "").slice(0, 60)}`; });
const clear = async () => { await page.evaluate(() => { window.settings.put({ open: false }); window.whole.set({ dialog: null, palette: false, among: null, result: null }); }); await wait(150); };
// Each question of a menu that is on a row, asked from a row of a name no sample has.
const ROWS = { secret: [["ZZ_NAMED_KEY"], ["LANTERN_API_KEY", "APP_PASSWORD"]], persona: [["zz-named"], ["writer", "reviewer"]], pool: [["zz-named"], ["harbour"]], vault: [["zz-named"], ["lantern-keys"]], skill: [["zz-named"], ["release-notes", "purlis-tidy-memory"]], workspace: [["zz-named"], ["checkout-flow", "search-rewrite"]], file: [["zz-named.ts"], ["checkout.ts"]] };
if (only !== "keys") await step("46.7", async () => {
  const wrong = []; let asked = 0, silent = [];
  for (const [place, [[name], samples]] of Object.entries(ROWS)) for (const row of await page.evaluate((place) => window.ways.WAYS[place].flat().map(([row]) => row), place)) {
    if ([88, 90, 116, 24, 48].includes(row)) continue; // these make or open something, they are about no row
    await clear(); await page.evaluate(([row, name]) => window.ways.way.go(row, { name }), [row, name]); await wait(260);
    const says = await page.evaluate(() => [...document.querySelectorAll('[role="dialog"], [role="alertdialog"], .w-palette')].map((one) => [one.textContent, one.getAttribute("aria-label"), ...[...one.querySelectorAll("input")].map((two) => `${two.placeholder} ${two.value}`)].join(" ")).join(" ")); if (says === "") { silent.push(row); continue; }
    asked += 1; /* What goes along with a publish lies in other workspaces too, by its path. */ const other = samples.find((one) => says.includes(one) && !(row === 66 && one === "search-rewrite")); if (other || !says.includes(name)) wrong.push([place, row, other ?? "no name", says.slice(0, 60)]);
  }
  ok(wrong.length === 0 && asked >= 15, `46.7 ${asked} questions name the row they were asked from (answered without a question, or on a page: ${silent.join(" ")})`, wrong);
});
if (only !== "names") {
  await step("57.5", async () => { await clear(); await page.evaluate(() => window.whole.ask({ is: "modal", row: 78 })); await wait(500); const is = await page.evaluate(() => { const box = document.querySelector('[role="dialog"]'); return [box.querySelectorAll('input:not([type="checkbox"]), textarea').length, box.querySelector(".wi-code")?.textContent]; }); ok(is[0] === 0 && /-/.test(is[1] ?? ""), "57.5 GitHub's code is read, and no field", is); });
  await step("57.6", async () => {
    await clear(); await page.evaluate(() => window.whole.set((s) => ({ left: { ...s.left, top: "explorer" }, shut: { ...s.shut, left: false } }))); await wait(600);
    const row = page.locator('[data-view="explorer"] [data-row$="keep.ts"]').first(); await row.focus(); await page.keyboard.press("Shift+F10"); await wait(400); await page.getByRole("menuitem", { name: /^Rename/ }).first().click(); await wait(2200); await page.getByRole("button", { name: /^Rename anyway/ }).click(); await wait(700);
    const field = page.locator(".hm-typed input"); ok(await field.count() === 1 && (await field.inputValue()) === "keep.ts", "57.6 Rename anyway opens the field on its name", await at()); await page.keyboard.press("Escape"); await wait(300);
  });
  await step("57.7", async () => {
    await clear(); await page.keyboard.press("Meta+k"); await wait(400); await page.keyboard.type("Add a repo"); await wait(300); await page.keyboard.press("Enter"); await wait(700); ok(await page.getByRole("dialog", { name: "Add a repo" }).count() === 1, "57.7 Command K finds Add a repo", await at()); await clear();
    await page.evaluate(() => window.whole.set((s) => ({ left: { ...s.left, top: "repos" } }))); await wait(500); await page.locator('[data-view="repos"]').getByRole("button", { name: /^More/ }).first().click(); await wait(400); ok(await page.getByRole("menuitem", { name: "Add a repo…" }).count() === 1, "57.7 and the menu of Repos has it", await at()); await page.keyboard.press("Escape"); await wait(300);
  });
  await step("57.11", async () => {
    await clear(); const ws = await page.evaluate(() => document.querySelector('.w-ws[aria-current]').textContent); await page.locator('.w-ws[aria-current]').first().focus(); await page.keyboard.press("Shift+F10"); await wait(400); const fork = page.getByRole("menuitem", { name: /^Fork / }); const says = await fork.textContent(); await fork.click(); await wait(600); const title = await page.locator('[role="dialog"] h2').first().textContent();
    ok(/^Fork \S+…$/.test(says) && title === says.replace("…", ""), "57.11 Fork says what it forks, in the menu and in the dialog", [ws, says, title]); await clear();
  });
  await step("57.10", async () => {
    await clear(); await page.locator('.w-tabs [role="tab"][aria-selected="true"]').focus(); await page.keyboard.press("F2"); await wait(500); await page.keyboard.type("Basket, twice"); await page.keyboard.press("Tab"); await wait(400);
    const is = await page.evaluate(() => { const on = document.activeElement, tab = document.querySelector('.w-tabs [role="tab"][aria-selected="true"]'); return [tab.textContent.includes("Basket, twice"), Boolean(tab.compareDocumentPosition(on) & Node.DOCUMENT_POSITION_FOLLOWING), on.closest(".w-status") !== null, on.tagName, on.getBoundingClientRect().top]; }); ok(is[0] && is[1] && !is[2] && is[3] !== "BODY" && is[4] < 200, "57.10 a name kept by Tab: the keyboard goes on after that tab", is);
  });
  await step("57.4", async () => {
    await clear(); const ask = await page.evaluate(() => { const q = window.notices.q(), one = q.asks.find((one) => one.kind === "question" && one.chat && window.whole.get().chats[one.chat]) ?? q.asks.find((one) => /question/.test(one.id)); window.whole.open(one.chat); window.whole.set((s) => ({ shut: { ...s.shut, right: true } })); return [one.id, one.chat]; }); await wait(1200);
    const pane = page.locator(`[data-pane="${ask[1]}"]`), answer = pane.locator("[data-opens]").first(); await answer.focus(); await page.keyboard.press("Enter"); await wait(800);
    const first = await page.evaluate(() => { const on = document.activeElement, all = [...document.querySelectorAll(".n-over [data-choices] button")]; return [all.length, all.indexOf(on.closest("button"))]; }); ok(first[0] > 1 && first[1] === 0, "57.4 the card over a pane starts on the first choice", [ask, first, await at()]);
    let n = 0; for (; n < 12 && await page.locator(".n-over").count(); n += 1) { await page.keyboard.press("Tab"); await wait(120); } await wait(400);
    const after = await page.evaluate((id) => [document.querySelectorAll(".n-over").length, document.activeElement.closest("[data-pane]")?.dataset.pane === id, document.activeElement.tagName], ask[1]); ok(after[0] === 0 && after[1], `57.4 Tab past the last one (${n}) folds it and goes into the pane`, after);
    await page.keyboard.press("Shift+Tab"); await wait(600); ok(await page.locator(".n-over").count() === 1 && await page.evaluate(() => document.activeElement.closest(".n-over") !== null), "57.4 Shift-Tab brings it back", await at()); await page.keyboard.press("Escape"); await wait(400);
  });
  await step("57.9", async () => {
    await clear(); await page.evaluate(() => { window.whole.set((s) => ({ shut: { ...s.shut, right: false }, right: { ...s.right, top: "asks" } })); }); await wait(600);
    const push = page.locator('[data-view="asks"] [data-ask]').filter({ hasText: "View changes" }).first(); await push.getByRole("button", { name: /View changes/ }).first().click(); await wait(1500); const stops = await page.evaluate(() => [...document.querySelectorAll(".n-view > footer button")].filter((one) => one.tabIndex >= 0).map((one) => one.textContent)); ok(stops.length > 0 && /^Don't/.test(stops[0]), "57.9 in the view too Tab comes to Don't push first", stops);
  });
}
ok(errors.length === 0, "no error", errors[0]); await browser.close(); console.log(bad.length ? `FAIL named ${bad.length}` : "PASS named");
