// PROTOTYPE (#10909), throwaway: never merged. The first hour, lived in lantern (Allow, then Deny) and in notes, with real presses and
// keys, and what attack 33 found in it. `node one/hour.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", shots = process.env.TMPDIR ?? "/tmp";
let bad = 0;
const ok = (is, says, saw = "") => { if (!is) bad++; console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(saw)?.slice(0, 500)); };
const LEAVES = "What a chat reads goes to the maker of its model, here Claude.";
async function live(name, words, answer, more = "") {
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}&way=welcome${more}`, width: 1440, height: 900 });
  page.setDefaultTimeout(15_000);
  const wait = (ms) => page.waitForTimeout(ms), run = (what, ...rest) => page.evaluate(what, ...rest), text = () => run(() => document.querySelector(".wi, .w-window")?.innerText ?? "");
  const press = async (says) => { const way = page.locator(".wi"); await ((await way.count()) ? way : page).getByRole("button", { name: says }).first().click(); await wait(250); };
  await press(/^Open a folder/); await press(new RegExp(`^${name}`));
  ok((await run(() => document.querySelector(".wi").innerText)).includes(LEAVES) && await run(() => [...document.querySelectorAll(".wi dt")].some((one) => one.innerText === "Leaves this Mac")), `${name}: the page says what leaves this Mac`);
  await run(() => { const box = document.querySelector(".wi-main"); box.scrollTop = box.scrollHeight; }); await wait(1900);
  await press("Open project"); await wait(900);
  await page.keyboard.type(words); await page.keyboard.press("Enter");
  if (answer) {
    const yes = page.locator('[data-view="asks"] .w-answers button', { hasText: answer }).first(); await yes.waitFor(); await wait(2100); await yes.click();
  }
  await page.waitForFunction(() => { const s = window.whole.get(); return s.chats[s.first.chat].state === "ended"; }, null, { timeout: 25_000 });
  await wait(300);
  const id = await run(() => window.whole.get().first.chat);
  await press("Changes"); await wait(400);
  const page_ = () => run(() => ({ proof: document.querySelector(".fw-proof")?.innerText.trim(), says: document.querySelector(".fw-facts")?.innerText ?? "", all: document.querySelector(".fw")?.innerText ?? "" }));
  return { browser, page, errors, wait, run, press, text, id, page_ };
}

{ // lantern, allowed: the page and the chat say the same.
  const { browser, page, errors, wait, run, press, id, page_ } = await live("lantern", "Add a dark mode", /^Allow once/);
  const it = await page_();
  ok(/npm test passed after the last edit/.test(it.proof), "lantern, allowed: the tests passed", it); ok(/12 passed/.test(it.says) && !/Nothing was tried/.test(it.all), "It says what the chat said", it.says);
  await page.screenshot({ path: `${shots}/hour-allowed-${theme}.png` });
  // Merged: the next step stays on the page.
  await run((id) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], committed: true } } })), id); await wait(200);
  await press(/^Merge…?$/); await wait(1900); await page.locator('[role="dialog"] button, [role="alertdialog"] button').filter({ hasText: /^Merge/ }).last().click(); await wait(500);
  ok(/main is ahead by 1/.test((await page_()).all), "after the merge: main is ahead by 1, with Push", (await page_()).all.slice(0, 400));
  await page.locator(".fw-ahead button").click(); await wait(1900); await page.getByRole("button", { name: "Push main" }).click(); await wait(500);
  ok(/and pushed/.test((await page_()).all) && !/ahead/.test((await page_()).all), "pushed: the line says so and goes", (await page_()).all.slice(0, 300));
  // A new project beside the old one, and the way back.
  await page.locator(".w-project-now").first().click({ button: "right" }); await wait(300); const rows = await page.locator('[role="menuitem"]').allInnerTexts(); ok(rows.includes("Open a folder…"), "the menu of the project's square opens a folder", rows);
  await page.locator('[role="menuitem"]', { hasText: "New project" }).click(); await wait(400); ok((await run(() => document.querySelector(".wi").innerText)).includes(LEAVES), "New project says what leaves this Mac");
  await page.keyboard.press("Escape"); await wait(300); ok(await run((id) => window.whole.get().way === null && Boolean(window.whole.get().chats[id]), id), "Escape leads back to where one was");
  await page.keyboard.press("Meta+k"); await page.keyboard.type("open a folder"); await wait(200); await page.keyboard.press("Enter"); await wait(300);
  await press(/^notes/); await wait(300); await press("Don't open"); ok(await run((id) => window.whole.get().way === null && Boolean(window.whole.get().chats[id]), id), "so does Don't open");
  await page.keyboard.press("Meta+k"); await page.keyboard.type("open a folder"); await wait(200); await page.keyboard.press("Enter"); await wait(300); await press(/^notes/);
  await run(() => { const box = document.querySelector(".wi-main"); box.scrollTop = box.scrollHeight; }); await wait(1900); await press("Open project"); await wait(900);
  ok(/Only on this Mac/.test(await run(() => document.querySelector(".title-bar").innerText)), "a plain folder is only on this Mac");
  await page.locator(".w-project-icon .w-project-now").first().click(); await wait(300); const side = await run(() => [...document.querySelectorAll(".w-project-group button")].map((one) => one.ariaLabel)); ok(side.some((one) => /^lantern/.test(one)) && side.some((one) => /^notes/.test(one)), "both projects stand in the side", side);
  await page.locator('.w-project-group button[aria-label^="lantern"]').click(); await wait(700);
  ok(await run((id) => window.whole.get().chats[id]?.state === "ended" && document.querySelector(".w-project").innerText === "lantern", id), "lantern comes back with its chat");
  await page.keyboard.press("Meta+p"); await wait(200); ok(/^notes/.test(await run(() => document.querySelector('#w-found [role="option"]').innerText)), "⌘P has the last project first"); await page.keyboard.press("Escape");
  ok(errors.length === 0, "no error on the page", errors); await browser.close();
}
{ // lantern, denied.
  const { browser, errors, page_, page } = await live("lantern", "Add a dark mode", /^Deny|^No/);
  const it = await page_(); ok(it.proof === "Not tested. You did not allow npm test", "lantern, denied: not tested, and why", it); ok(/did not run it/.test(it.says), "It says what the chat said", it.says);
  await page.screenshot({ path: `${shots}/hour-denied-${theme}.png` }); ok(errors.length === 0, "no error on the page", errors); await browser.close();
}
{ // notes: the writer goes back, and undoes that.
  const { browser, page, errors, wait, run, press, page_ } = await live("notes", "Make it shorter", null);
  const it = await page_(); ok(/The change is in .*in this folder/.test(it.says) && !/npm test/.test(it.all), "notes: its own words, and no tests", it);
  const versions = async (name) => { await run(() => window.whole.ask({ is: "versions" })); await wait(1900); await page.getByRole("button", { name }).first().click(); await wait(1900); await page.locator('[role="dialog"] button', { hasText: /^Go back$|^Undo going back$/ }).last().click(); await wait(400); await page.keyboard.press("Escape"); await wait(300); if (await page.locator('[role="dialog"]').count()) await page.keyboard.press("Escape"); await wait(300); };
  await versions(/^Go back to .*Before "/); const back = await page_(); ok(/You went back at \d\d:\d\d/.test(back.proof) && /no longer in your folder/.test(back.all) && !(await page.locator('.fw [data-is="gone"]').count()), "after Go back the page says so, and shows no red line", back.all.slice(0, 300));
  await page.screenshot({ path: `${shots}/hour-back-${theme}.png` });
  await versions(/^Undo going back/); ok(/changed while this chat worked/.test((await page_()).all), "undone again: the changes are in the folder", (await page_()).all.slice(0, 300));
  await run(() => window.whole.ask({ is: "modal", row: 16 })); await wait(500); const asks = await run(() => document.querySelector('[role="dialog"], [role="alertdialog"]')?.innerText ?? ""); ok(/Publish notes to GitHub\?/.test(asks), "Publish names the open project", asks.slice(0, 160));
  ok(errors.length === 0, "no error on the page", errors); await browser.close();
}
{ // Text 20 in a small window, with Asks folded.
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}&way=welcome`, width: 665, height: 455 });
  const wait = (ms) => page.waitForTimeout(ms), run = (what) => page.evaluate(what);
  for (const one of [/^Open a folder/, /^lantern/]) { await page.locator(".wi").getByRole("button", { name: one }).first().click(); await wait(300); }
  await run(() => { const box = document.querySelector(".wi-main"); box.scrollTop = box.scrollHeight; }); await wait(1900); await page.getByRole("button", { name: "Open project" }).click(); await wait(900);
  await page.keyboard.type("Add a dark mode"); await page.keyboard.press("Enter"); await page.waitForFunction(() => window.notices.q().asks.length > 0, null, { timeout: 15_000 }); await wait(600);
  const at = await run(() => ({ asks: Boolean(document.querySelector('[data-view="asks"]')?.checkVisibility()), line: [...document.querySelectorAll(".n-line button, .n-asked-head button")].filter((one) => one.checkVisibility()).map((one) => one.innerText) }));
  ok(at.asks || at.line.includes("Answer"), "text 20 at 1024 by 700, which is 665 by 455: the ask can be answered in sight", at);
  await page.screenshot({ path: `${shots}/hour-small-${theme}.png` }); ok(errors.length === 0, "no error on the page", errors); await browser.close();
}
console.log(bad ? `${bad} not as it should be` : "PASS");
