// PROTOTYPE (#10909), throwaway. Attack 50: words a person wrote are never sent half, never dropped, never out of sight; each point has its own line.
// Run: node one/words50.mjs [theme] [folder for pictures]; PLANT=turning|halves|wipes puts one old fault back and has to fail.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", pics = process.argv[3], bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
const ID = "0:9102";
async function piece(id, run, bar = "bar=off&") {
  const { browser, page, errors } = await open({ query: `?${bar}theme=${theme}${process.env.PLANT ? `&plant=${process.env.PLANT}` : ""}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(9000);
  const wait = (ms) => page.waitForTimeout(ms), fw = page.locator(".fw:visible").first(), main = fw.locator("[data-main]"), fin = () => page.evaluate((id) => { const one = window.whole.get().fin[id] ?? {}; return { comments: (one.comments ?? []).map((two) => two.says), sent: (one.sent ?? []).map((two) => `${two.says}/${two.is}`), held: one.held, state: window.whole.get().chats[id].state }; }, id);
  await wait(900); await page.evaluate((id) => { window.whole.set((s) => ({ fin: { ...s.fin, [id]: { on: "changes", sent: [], comments: [] } } })); window.whole.open(id); }, id); await fw.waitFor(); await wait(2200);
  const write = async (n, says) => { await fw.locator("[data-line]").nth(n).click(); await fw.locator(".fw-write textarea").waitFor(); await page.keyboard.type(says); await wait(150); };
  try { await run({ page, wait, fw, main, fin, write, shot: (name) => (pics ? page.screenshot({ path: `${pics}/${name}.png` }) : undefined) }); } catch (error) { ok(false, `${id} runs`, String(error).slice(0, 260)); }
  ok(errors.length === 0, `${id}: errors ${errors.length}`, errors[0]); await browser.close();
}
const only = process.env.PLANT;
if (!only || only === "turning") await piece(ID, async ({ page, wait, main, fin, write, shot }) => { // 1
  await write(3, "Is this rou"); const says = (await main.innerText()).trim(), at = await main.boundingBox(); await page.mouse.move(at.x + at.width / 2, at.y + at.height / 2); await page.mouse.down(); await wait(220); await page.mouse.up(); await wait(700); await shot("50-1");
  const now = await fin(); ok(/^Read/.test(says) && now.state === "ended" && now.comments.join() === "Is this rou" && now.sent.length === 0, `1 one press on "${says}" with words in a field sends nothing and keeps them`, now); ok((await main.innerText()).trim() === "Send", "1 the button then says Send", await main.innerText());
  await page.mouse.down(); await page.mouse.up(); await wait(400); ok((await fin()).sent.length === 0, "1 nor does the second half of a double press", await fin());
});
if (!only || only === "halves") await piece(ID, async ({ page, wait, fw, fin, write }) => { // 2
  await write(3, "Why round before the sum?"); await page.keyboard.press("Enter"); await wait(200); await fw.locator(".fw-chip").first().click(); await fw.locator(".fw-write textarea").waitFor(); await page.keyboard.press("End"); await page.keyboard.type(" Do not change it before I answer."); await page.keyboard.press("Meta+Enter"); await wait(500);
  ok((await fin()).sent.join() === "Why round before the sum? Do not change it before I answer./sent", "2 Command Return sends the added words too", await fin()); ok(await fw.locator(".fw-write").count() === 0, "2 and the field is over");
});
if (!only) await piece(ID, async ({ page, wait, fw, fin, write, shot }) => { // 2 and 3
  await write(3, "First words"); await page.keyboard.press("Meta+Enter"); await wait(400); ok((await fin()).sent.join() === "First words/sent", "2 Command Return works in a first remark", await fin());
  ok(/First words\s*Nothing seen yet/.test(await fw.locator(".fw-asked").innerText()) && await fw.locator('.fw-chip[data-is="sent"]').count() === 1, "3 what was sent stays on its line, and says that nothing is seen yet", await fw.locator(".fw-asked").innerText());
  const foot = fw.locator(".fw-foot textarea"); await foot.click(); await page.keyboard.type("SECOND words"); await page.keyboard.press("Meta+Enter"); await page.waitForFunction((id) => { const one = window.whole.get(); return one.chats[id].state === "ended" && (one.fin[id].asks ?? []).some((two) => two.done); }, ID, { timeout: 20000 }); await wait(700); await shot("50-3");
  const asked = await fw.locator(".fw-asked").innerText(), all = await fw.innerText(); ok(asked.indexOf("First words") < asked.indexOf("SECOND words"), "3 in the order they were sent", asked); ok(/SECOND words\s*Answered/.test(asked) && /First words\s*Changed/.test(asked), "3 You asked names both messages, each with what became of it", asked); ok(!/Nothing else changed|No file changed/.test(all), "3 purlis does not say that nothing else changed"); ok(await fw.locator('.fw-chip[data-is="changed"]').count() > 0, "3 the remark is on its line still");
});
if (!only || only === "wipes") await piece(ID, async ({ page, wait, fw, write }) => { // 3, the old fault
  await write(3, "First words"); await page.keyboard.press("Enter"); await wait(150); await page.keyboard.press("Meta+Enter"); const over = () => page.waitForFunction((id) => window.whole.get().chats[id].state === "ended", ID, { timeout: 20000 }); await wait(400); await over(); await wait(300); await fw.locator(".fw-foot textarea").click(); await page.keyboard.type("SECOND words"); await page.keyboard.press("Meta+Enter"); await wait(600); await over(); await wait(500);
  const asked = await fw.locator(".fw-asked").innerText(); ok(/First words/.test(asked) && /SECOND/.test(asked), "3 a second message after the first has ended leaves the first in sight", asked);
});
if (!only) await piece("0:9101", async ({ page, wait }) => { // 5 and 9: the pieces that can be merged
  const box = page.locator('[role="dialog"], [role="alertdialog"]').last();
  for (const id of ["0:9101", "0:9103"]) { await page.evaluate((id) => window.whole.ask({ is: "modal", row: 70, name: window.whole.truth(id).branch, chat: id }), id); await box.waitFor(); await wait(300); const one = await box.innerText(); ok(!/Your own folder/.test(one), `9 no line about your own folder (${id})`, one); const left = await page.evaluate((id) => window.whole.truth(id).unseen.length, id); ok(/\d of \d files? not shown/.test(one) === left > 0 && !/not read/.test(one), `5 the question says how many were not shown, ${left} (${id})`, one); await page.keyboard.press("Escape"); await wait(900); }
});
if (!only) await piece("0:9101", async ({ page, wait, shot }) => { // 4: the piece with a file outside its folder
  await page.getByRole("button", { name: "Try", exact: true }).click(); await page.getByRole("button", { name: /^Hard to read/ }).click(); await page.locator(".fw .fw-hard").first().waitFor(); await wait(500); await page.getByRole("button", { name: "Merge…" }).click(); const box = page.locator('[role="dialog"], [role="alertdialog"]').last(); await box.waitFor(); await wait(400); const says = await box.innerText(); await shot("50-4");
  ok(/Stays behind\s+\.\.\/rates\/eu\.ts/.test(says), "4 what stays behind is named in the question", says);
  const goes = says.match(/with (\d+) changed files/)?.[1], shown = says.match(/\d+ of (\d+) files? not shown/)?.[1]; ok(goes !== undefined && goes === shown, "4 files that go and files shown are one count", [goes, shown]); ok(/What goes\s+1 commit of/.test(says), "8 what was committed from the start is counted once", says);
}, "");
if (!only) await piece(ID, async ({ page, wait, fw }) => { // 8
  const box = page.locator('[role="dialog"], [role="alertdialog"]').last(), count = () => page.evaluate((id) => window.whole.truth(id).loose.length, ID); await fw.getByRole("button", { name: "Merge…" }).click(); await wait(400); const why = await fw.locator(".fw-foot > p").innerText(), t = await page.evaluate((id) => window.whole.truth(id).behind, ID);
  ok(/not committed/.test(why) && (t === 0 || /newer commit/.test(why)), "8 every reason is said at once", [why, t]); await fw.getByRole("button", { name: "Ask it to fix" }).click(); await wait(200); ok(/^Commit the \d files/.test(await fw.locator(".fw-foot textarea").inputValue()), "8 and asked for at once", await fw.locator(".fw-foot textarea").inputValue());
  await fw.locator("[data-main]").click(); await page.waitForFunction((id) => window.whole.get().chats[id].state === "ended" && window.whole.get().chats[id].committed, ID, { timeout: 20000 }); await wait(500); ok(await count() === 0, "8 they are committed"); await fw.getByRole("button", { name: "Merge…" }).click(); await box.waitFor(); await wait(300); const says = await box.innerText(); ok(/What goes\s+([2-9]) commits/.test(says), "8 the commits are counted again", says); const ahead = await page.evaluate((id) => { const name = window.whole.truth(id).branch, row = [...document.querySelectorAll('[data-view="repos"] [data-part="root"]')].find((one) => one.textContent.includes(name)); return row?.textContent; }, ID); ok(ahead?.includes(`${says.match(/(\d) commits/)?.[1]} ahead`), "8 and Repos says the same number", ahead);
});
if (!only) await piece(ID, async ({ page, wait, fw, fin, write }) => { // 6
  await write(3, "Keep the name"); await page.keyboard.press("Enter"); await wait(250); await page.keyboard.press("Enter"); await wait(300); const field = fw.locator(".fw-write textarea"); ok(await field.count() === 1 && await field.inputValue() === "Keep the name", "6 Return on a line with a remark opens that remark", await fw.locator(".fw-write").count());
  await page.keyboard.press("Meta+a"); await page.keyboard.press("Backspace"); await page.keyboard.press("Backspace"); await wait(500); ok((await fin()).comments.length === 0, "6 Delete in an emptied remark takes it away", await fin());
  await page.locator("button:visible", { hasText: /^Undo$/ }).first().click(); await wait(300); ok((await fin()).comments.join() === "Keep the name", "6 and Undo brings it back", await fin());
});
if (!only) await piece("0:9101", async ({ page, wait, fw }) => { // 7
  const merge = fw.getByRole("button", { name: "Merge…" }); await merge.focus(); await page.keyboard.press("Enter"); const box = page.locator('[role="dialog"], [role="alertdialog"]').last(); await box.waitFor(); await wait(2000); await box.getByRole("button", { name: /^Merge/ }).last().focus(); await page.keyboard.press("Enter"); await wait(1500);
  const on = () => page.evaluate(() => ({ says: document.activeElement?.textContent?.slice(0, 40), fw: document.activeElement?.closest(".fw") != null, ahead: document.activeElement?.closest(".fw-ahead") != null })); const first = await on(); ok(first.ahead, "7 after Merge by keys the keyboard is on Push", first);
  await wait(900); await page.keyboard.press("Enter"); await box.waitFor(); await wait(2000); await box.getByRole("button", { name: "Push main" }).focus(); await page.keyboard.press("Enter"); await wait(1500); const then = await on(); ok(then.fw, "7 after Push it is still in the finished work", then);
});
console.log(bad.length ? `FAIL words50 ${bad.length}` : "PASS words50");
