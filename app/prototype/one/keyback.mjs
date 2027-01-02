// PROTOTYPE (#10909), throwaway. One way back for the keyboard (attack 46): after every row of a menu, every dialog and its Cancel, one second later the
// keyboard stands on the row, the next row or the new thing, and never in a prompt. And a menu takes the keys pressed before it is drawn.
// Run: node one/wayback.mjs [theme] [menus|dialogs|early]
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", part = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 300)); if (!is) bad.push(says); };
const fresh = async () => { const all = await open({ query: `?bar=off&theme=${theme}`, width: 1440, height: 900, scale: 1 }); all.page.setDefaultTimeout(8000); await all.page.waitForTimeout(900); return all; };
const where = (page) => page.evaluate(() => { const on = document.activeElement, row = on?.closest("[data-row]"); return { prompt: !!on?.closest(".n-term, .w-term"), none: !on || on === document.body, view: on?.closest("[data-view]")?.dataset.view ?? "", row: row?.dataset.row ?? "", on: `${on?.tagName} ${on?.getAttribute("aria-label") ?? on?.innerText?.slice(0, 40) ?? ""}`, over: !!on?.closest('[role="dialog"], [role="alertdialog"], [role="menu"], .hm-typed, .w-palette, .wi') }; });
// Going somewhere is meant to take the keyboard there; everything else gives it back.
const GOES = /^(Open|Go to|Restart|Resume|Fork|New|Ask it|Answer|Start|Show|Split|Merge|View|See|Find|Terminal|Changes|Copy of|Read|Shell)/;
const focusRow = async (page, view, id) => { await page.evaluate(([view, id]) => document.querySelector(`[data-view="${view}"] [data-row="${CSS.escape(id)}"]`)?.focus(), [view, id]); await page.waitForTimeout(150); };
if (!part || part === "menus") for (const [view, nth] of [["chats", 3], ["explorer", 4], ["repos", 2]]) {
  let all = await fresh(), names = []; const errors = [];
  const ready = async () => { await all.page.evaluate((view) => { if (view === "explorer") window.whole.set((s) => ({ left: { ...s.left, top: "explorer" } })); }, view); await all.page.waitForTimeout(300); return all.page.evaluate(([view, nth]) => [...document.querySelectorAll(`[data-view="${view}"] [data-row]`)].map((one) => one.dataset.row)[nth], [view, nth]); };
  const id = await ready(); await focusRow(all.page, view, id); await all.page.keyboard.press("Shift+F10"); await all.page.locator('[role="menu"]').first().waitFor(); await all.page.waitForTimeout(250);
  names = await all.page.locator('[role="menu"] [role^="menuitem"]').evaluateAll((list) => list.filter((one) => one.getAttribute("aria-disabled") !== "true" && !one.getAttribute("aria-haspopup")).map((one) => one.innerText.split("\n")[0])); await all.browser.close();
  ok(names.length > 2, `${view}: the menu has ${names.length} rows`);
  for (const name of names) {
    all = await fresh(); const { page } = all, row = await ready(); await focusRow(page, view, row); await page.keyboard.press("Shift+F10"); await page.locator('[role="menu"]').first().waitFor(); await page.waitForTimeout(200);
    for (let n = 0; n < 30; n += 1) { if (await page.evaluate((name) => document.activeElement?.innerText?.split("\n")[0] === name, name)) break; await page.keyboard.press("ArrowDown"); }
    await page.keyboard.press("Enter"); if (/New file/.test(name)) await page.locator(".hm-typed input:focus").waitFor({ timeout: 5000 }).catch(() => ok(false, "the field for the name comes")); else await page.waitForTimeout(700); let on = await where(page);
    if (on.over) { if (/New file/.test(name)) { await page.keyboard.type("a.ts"); await page.keyboard.press("Enter"); } else await page.keyboard.press("Escape"); await page.waitForTimeout(1000); on = await where(page); } else await page.waitForTimeout(300);
    const went = GOES.test(name) && !/New file/.test(name);
    ok(went ? !on.none : !on.prompt && !on.none && (on.view === view || on.view === "") && (!/New file/.test(name) || /a\.ts$/.test(on.row)), `${view}, "${name}": the keyboard is at ${on.prompt ? "a prompt" : on.row || on.on}`, on);
    errors.push(...all.errors); await all.browser.close();
  }
  ok(errors.length === 0, `${view}: errors ${errors.length}`, errors[0]);
}
if (!part || part === "dialogs") {
  // Each from the third chat's row: Cancel by Return, and Escape.
  for (const [says, dialog] of [["End", (id) => ({ is: "end", id })], ["Close", (id) => ({ is: "leave", id })], ["Discard", (id) => ({ is: "modal", row: 71, name: "basket-survives-a-reload", chat: id })], ["Delete a workspace", () => ({ is: "modal", row: 67, name: "search-rewrite" })], ["Start a chat", () => ({ is: "start" })], ["Ask a persona", (id) => ({ is: "modal", row: 25, chat: id })], ["Hand to", (id) => ({ is: "hand", id })], ["New workspace", () => ({ is: "workspace" })]]) {
    const { browser, page, errors } = await fresh(), id = await page.evaluate(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')][3].dataset.row);
    await focusRow(page, "chats", id); await page.evaluate(([code, id]) => window.whole.ask(new Function(`return (${code})`)()(id)), [dialog.toString(), id]); await page.waitForTimeout(700); const drawn = await page.locator('[role="dialog"], [role="alertdialog"]').count();
    await page.keyboard.press("Escape"); await page.waitForTimeout(1000); let on = await where(page); ok(drawn > 0 && on.row === id, `${says}, Escape: back on its row`, { drawn, on });
    await focusRow(page, "chats", id); await page.evaluate(([code, id]) => window.whole.ask(new Function(`return (${code})`)()(id)), [dialog.toString(), id]); await page.waitForTimeout(700); await page.getByRole("button", { name: "Cancel", exact: true }).first().focus().catch(() => {}); await page.waitForTimeout(1200); await page.keyboard.press("Enter"); await page.waitForTimeout(1000); on = await where(page);
    ok(on.row === id, `${says}, Return on Cancel: back on its row`, on); ok(errors.length === 0, `${says}: errors ${errors.length}`, errors[0]); await browser.close();
  }
  const { browser, page } = await fresh(); await focusRow(page, "chats", await page.evaluate(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')][3].dataset.row)); const id = (await where(page)).row;
  await page.keyboard.press("Meta+k"); await page.waitForTimeout(500); await page.keyboard.press("Escape"); await page.waitForTimeout(700); ok((await where(page)).row === id, "Command K and Escape: back on its row", await where(page)); await browser.close();
}
if (!part || part === "opens") for (const slow of [1, 6, 12]) {
  // A project that opens on a busy Mac: the keyboard is in its first chat, and the words land there.
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}&way=welcome`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(20000); const net = await page.context().newCDPSession(page);
  for (const says of [/^Open a folder/, /^lantern/]) { await page.locator(".wi").getByRole("button", { name: says }).first().click(); await page.waitForTimeout(300); }
  await page.evaluate(() => { const box = document.querySelector(".wi-main"); box.scrollTop = box.scrollHeight; }); await page.waitForTimeout(1900); await net.send("Emulation.setCPUThrottlingRate", { rate: slow });
  await page.locator(".wi").getByRole("button", { name: "Open project" }).click(); await page.waitForTimeout(2500); const on = await where(page); ok(on.prompt, `slowed ${slow} times: after Open project the keyboard is in the first chat`, on);
  await page.keyboard.type("Add a dark mode"); await page.keyboard.press("Enter"); const came = await page.waitForFunction(() => window.notices.get().asks.length > 0, null, { timeout: 15000 }).then(() => true, () => false); ok(came && errors.length === 0, `slowed ${slow} times: the words were sent, its ask came`, errors[0]); await browser.close();
}
if (!part || part === "settings") {
  const { browser, page } = await fresh(); await focusRow(page, "chats", await page.evaluate(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')][3].dataset.row)); const id = (await where(page)).row;
  await page.keyboard.press("Meta+,"); await page.locator(".sf-settings").waitFor(); await page.waitForTimeout(900); await page.keyboard.press("Meta+,"); await page.waitForTimeout(900); const on = await where(page); ok(on.row === id, "Settings opened and closed by key: back on its row", on); await browser.close();
}
if (!part || part === "panes") {
  const { browser, page, errors } = await fresh(), pane = () => page.evaluate(() => document.activeElement?.closest("[data-pane]")?.dataset.pane ?? ""), front = () => page.evaluate(() => document.querySelector(".w-pane[data-front]")?.dataset.pane);
  await page.locator(".w-pane[data-front] textarea").first().focus(); const seen = [await pane()]; for (const key of ["ArrowRight", "ArrowDown"]) { await page.keyboard.press(`Meta+Alt+${key}`); await page.waitForTimeout(500); seen.push(await pane()); ok(await front() === seen.at(-1), `after ${key} the pane with the keyboard is the one in front`, seen); }
  ok(new Set(seen).size === 3, "Command, Option and an arrow reach all three panes", seen); const name = await page.evaluate((id) => window.whole.get().chats[id].name, seen[2]);
  await page.keyboard.press("Meta+k"); await page.waitForTimeout(400); for (const [words, line] of [["restart without", "Restart without the sandbox…"], ["brief", "Its task: Brief"], ["stop the task", "Stop the task…"]]) { await page.keyboard.press("Meta+a"); await page.keyboard.type(words); await page.waitForTimeout(300); const text = await page.locator(".w-palette").innerText(); ok(text.includes(line) && text.includes(name), `Command K has "${line}" for that pane, and says whose it is`, text.slice(0, 250)); }
  ok(errors.length === 0, `panes: errors ${errors.length}`, errors[0]); await browser.close();
}
if (!part || part === "early") for (const slow of [1, 6]) {
  const { browser, page } = await fresh(), net = await page.context().newCDPSession(page); await net.send("Emulation.setCPUThrottlingRate", { rate: slow });
  const ids = await page.evaluate(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')].map((one) => one.dataset.row)), front = () => page.evaluate(() => document.querySelector('.w-tabs [role="tab"][aria-selected="true"]')?.innerText);
  await focusRow(page, "chats", ids[3]); await page.keyboard.press("Shift+F10"); await page.locator('[role="menu"]').waitFor(); await page.waitForTimeout(400); await page.keyboard.press("ArrowDown"); await page.keyboard.press("ArrowDown"); await page.waitForTimeout(300); const third = await page.evaluate(() => document.activeElement.innerText); await page.keyboard.press("Escape"); await page.waitForTimeout(500);
  await focusRow(page, "chats", ids[3]); const was = await front(); const key = (type, key, code, modifiers = 0) => net.send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code, modifiers });
  // In their order and without a wait: playwright's own presses mix when they are not awaited.
  await Promise.all([key("rawKeyDown", "F10", 121, 8), key("keyUp", "F10", 121, 8), ...[1, 2].flatMap(() => [key("rawKeyDown", "ArrowDown", 40), key("keyUp", "ArrowDown", 40)])]); await page.waitForTimeout(1500);
  ok(await page.evaluate(() => document.activeElement?.innerText) === third && await front() === was, `slowed ${slow} times: two arrows pressed at once after Shift-F10 go to the menu's third row`, [third, await where(page)]);
  await page.evaluate(() => document.querySelector('[data-view="chats"] [data-row]').focus()); await page.keyboard.press("Escape"); await page.waitForTimeout(600); ok(await page.locator('[role="menu"]').count() === 0, `slowed ${slow} times: Escape closes the menu, wherever the keyboard is`); await browser.close();
}
console.log(bad.length ? `FAIL wayback ${bad.length}` : "PASS wayback");
