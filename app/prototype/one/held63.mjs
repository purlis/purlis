// PROTOTYPE (#10909), throwaway. 63.1: one held list. While the hand or the keyboard is in Repos or Explorer no row comes, goes or changes its place, and a
// press opens the row that was under it; a row's menu names its row. Chats, Log and Notices: hands.mjs. Run: node one/held63.mjs [theme]; PLANT=slides has to fail.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", plant = process.env.PLANT ? `&plant=${process.env.PLANT}` : "", bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${plant}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(6000); const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
const places = (view) => page.evaluate((view) => Object.fromEntries([...document.querySelectorAll(`[data-view="${view}"] [data-row]`)].map((one) => [one.dataset.row, Math.round(one.getBoundingClientRect().top)])), view);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b), hide = (all) => page.evaluate((all) => window.whole.set({ hidden: all }), all), says = (view) => page.locator(`[data-view="${view}"] .w-new`).allInnerTexts().then((all) => all.join());
const away = async () => { await page.mouse.move(760, 420); await page.evaluate(() => document.activeElement?.blur()); await wait(1300); };
for (const view of ["repos", "explorer"]) try {
  await page.evaluate((view) => window.whole.set({ left: { top: view, low: null } }), view); await away(); const all = Object.keys(await places(view)), inside = all.filter((one) => one.split("/").length === (view === "repos" ? 2 : 3)), [first, second, third] = inside, key = (id) => (view === "repos" ? id.split("/").slice(1).join("/") : id);
  ok(inside.length >= 3, `${view}: there are rows to try`, all); await hide([key(first)]); await wait(1300); const row = (id) => page.locator(`[data-view="${view}"] [data-row="${id}"]`).first();
  for (const how of ["hand", "keyboard"]) {
    await hide([key(first)]); await away(); ok(!(first in await places(view)), `${view}, ${how}: one row is not there yet`);
    if (how === "hand") { const at = await row(third).boundingBox(); await page.mouse.move(at.x + 60, at.y + at.height / 2); } else await row(third).focus();
    await wait(1100); const was = await places(view); await hide([]); await wait(400); const now = await places(view); ok(same(was, now), `63.1 ${view}, ${how}: a row that comes in moves nothing`, [was, now]); ok(await says(view) === "1 new", `63.1 ${view}, ${how}: it waits behind "1 new"`, await says(view));
    await hide([key(second)]); await wait(400); ok(same(was, await places(view)), `63.1 ${view}, ${how}: a row that goes moves nothing`, [was, await places(view)]);
    if (how === "hand" && view === "repos") { const at = await page.mouse.down().then(() => page.mouse.up()).then(() => wait(500)).then(() => page.evaluate(() => window.whole.get().branch)); ok(at !== null && third.startsWith(`storefront/${at}`), "63.1 the press opens the branch that was under the hand", [third, at]); await page.evaluate(() => window.whole.set({ branch: null, left: { top: "repos", low: null } })); await wait(300); }
    await away(); const then = await places(view); ok(first in then && !(second in then) && await says(view) === "", `63.1 ${view}, ${how}: with nobody there it is as it is`, Object.keys(then)); await hide([]); await wait(1200);
  }
  const at = await row(third).boundingBox(); await page.mouse.move(at.x + 60, at.y + at.height / 2); await page.mouse.down({ button: "right" }); await page.mouse.up({ button: "right" }); await wait(600); const menu = (await page.locator('[role="menu"]').last().innerText()).split("\n")[0].trim(), name = third.split("/").at(-1); ok(menu === name, `63.1 ${view}: the menu's first line names its row`, [menu, name]); await page.keyboard.press("Escape"); await wait(500);
} catch (error) { ok(false, `${view} runs`, String(error).slice(0, 300)); }
ok(errors.length === 0, "no error", errors[0]); await browser.close(); console.log(bad.length ? `FAIL held63 ${bad.length}` : "PASS held63");
