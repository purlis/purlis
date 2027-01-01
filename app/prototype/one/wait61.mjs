// PROTOTYPE (#10909), throwaway. Words that wait for a turn (attack 61): 61.1 with the cursor in them they never go by themselves, 61.2 a field that is
// open stays as it is, 61.3 a stopped turn leaves the page in doubt, 61.4 after a Stop nothing goes by itself. Run: node one/wait61.mjs [theme];
// ONLY=foot|remark|box|stop runs one part; PLANT=sendsopen|moves|stoptick puts an old fault back and has to fail.
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", only = process.env.ONLY, plant = process.env.PLANT ? `&plant=${process.env.PLANT}` : "", ID = "0:9102", bad = [], ok = (is, says, more) => { console.log(is ? "ok " : "BAD", says, is ? "" : JSON.stringify(more)?.slice(0, 420)); if (!is) bad.push(says); };
async function part(name, run) {
  if (only && only !== name) return;
  const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}${plant}`, width: 1440, height: 900, scale: 1 }); page.setDefaultTimeout(6000); const wait = (ms) => page.waitForTimeout(ms); await wait(1000);
  const fw = page.locator(`[data-pane="${ID}"] .fw`), foot = fw.locator(".fw-foot textarea"), field = fw.locator(".fw-write textarea"), under = () => fw.locator(".fw-foot > p").innerText(), row = () => page.locator(`[data-view="chats"] [data-row="${ID}"]`).innerText();
  const is = (state, doing = "") => page.evaluate(([id, state, doing]) => window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state, doing, news: true } } })), [ID, state, doing]);
  const fin = () => page.evaluate((id) => { const one = window.whole.get().fin[id]; return { asks: (one.asks ?? []).map((two) => two.says), sent: one.sent.map((two) => two.says), held: one.held ?? false, waits: one.waits, words: one.words, comments: one.comments.map((two) => `${two.says}${two.half ? "/half" : ""}`) }; }, ID);
  const went = async () => { const now = await fin(); return now.asks.length + now.sent.length; }, write = async (n, says) => { await fw.locator("[data-line]").nth(n).click(); await field.waitFor(); await page.keyboard.type(says); await wait(120); };
  await page.evaluate((id) => { window.whole.set((s) => ({ fin: { ...s.fin, [id]: { on: "changes", sent: [], comments: [] } } })); window.whole.open(id); }, ID); await fw.waitFor(); await wait(1600);
  try { await run({ page, wait, fw, foot, field, under, row, is, fin, went, write }); } catch (error) { ok(false, `${name} runs`, String(error).slice(0, 300)); }
  ok(errors.length === 0, `${name}: no error`, errors[0]); await browser.close();
}
const SAYS = "Keep the old sum too.";
await part("return", async ({ page, wait, foot, is, fin, went }) => {
  await is("working"); await foot.click(); await page.keyboard.type("And the docs"); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().fin[id].held === true, ID); await wait(300); await is("ended"); await page.waitForFunction((id) => (window.whole.get().fin[id].asks ?? []).length === 1, ID, { timeout: 4000 }).catch(() => undefined); ok(await went() === 1, "61.1 Return said they are done: they go when the turn ends, though the cursor still stands there", await fin());
});
await part("foot", async ({ page, wait, foot, under, is, fin, went }) => {
  await is("working"); await foot.click(); await page.keyboard.type("First. "); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().fin[id].held === true, ID); ok(/Goes when its turn ends/.test(await under()), "61.1 words wait for the turn", await under());
  let text = await foot.inputValue(); const lost = [];
  for (const letter of SAYS) { await is("working"); await page.keyboard.type(letter); text += letter; await is("ended"); await wait(480); if (await went() || await foot.inputValue() !== text) { lost.push([letter, await fin()]); break; } }
  ok(lost.length === 0, `61.1 the turn ends at each of ${SAYS.length} letters: nothing goes, no letter is lost`, lost); ok(/Waits until you are done/.test(await under()), "61.1 and it says that it waits for the person", await under());
  await wait(1500); ok(await went() === 0, "61.1 however long the cursor rests there", await fin()); await page.locator('[data-view="chats"] [data-row]').first().focus(); await page.waitForFunction((id) => (window.whole.get().fin[id].asks ?? []).length === 1, ID, { timeout: 4000 }).catch(() => undefined); const now = await fin(); ok(now.asks.join() === text.trim(), "61.1 done, they go, whole", [now, text]);
});
await part("remark", async ({ page, wait, foot, field, under, is, fin, went, write }) => {
  await is("working"); await foot.click(); await page.keyboard.type("Look again"); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().fin[id].held === true, ID); await write(3, "W"); let text = "W"; const lost = [];
  for (const letter of SAYS) { await is("working"); await page.keyboard.type(letter); text += letter; await is("ended"); await wait(480); if (await went() || await field.count() !== 1 || await field.inputValue() !== text) { lost.push([letter, await fin()]); break; } }
  ok(lost.length === 0, "61.1 nor while a remark is open", lost); ok(/Waits until you are done/.test(await under()), "61.1 the foot says so", await under()); await page.keyboard.press("Enter"); await page.waitForFunction((id) => (window.whole.get().fin[id].asks ?? []).length === 1, ID, { timeout: 4000 }).catch(() => undefined); const now = await fin(); ok(now.asks.join() === "Look again" && now.sent.join() === text, "61.1 kept, both go as one message", now);
});
await part("box", async ({ page, wait, fw, field, is, fin, write }) => {
  // Everything was in sight, so the file of the open remark leaves the list when the turn ends.
  await page.evaluate((id) => { for (const one of window.whole.truth(id).piece.files) window.whole.seen(id).add(one.file); }, ID);
  await write(3, "Why round"); await page.keyboard.press("Enter"); await wait(200); await page.keyboard.press("Meta+Enter"); await page.waitForFunction((id) => window.whole.get().chats[id].state === "working", ID); await wait(900);
  const lines = fw.locator("[data-line]"), at = await lines.evaluateAll((all) => all.findIndex((one) => one.dataset.file === "src/money/round.ts")); await write(at, "Is this right for 0.5?"); for (let n = 0; n < 5; n += 1) await page.keyboard.press("ArrowLeft"); await field.evaluate((one) => { one.mine = true; });
  const now = () => field.evaluate((one) => [one.mine === true, one.value, one.selectionStart, document.activeElement === one, one.closest(".pg-file").dataset.of]).catch(() => "no field"), want = JSON.stringify([true, "Is this right for 0.5?", 17, true, "src/money/round.ts"]);
  await page.waitForFunction((id) => window.whole.get().chats[id].state === "ended", ID, { timeout: 9000 }); await wait(700); const since = await page.evaluate((id) => window.whole.get().fin[id].since?.map((one) => one.file), ID); ok(since?.length > 0 && !since.includes("src/money/round.ts"), "61.2 (its file did leave the list, so this can fail)", since); ok(JSON.stringify(await now()) === want, "61.2 the turn ends and the list gets short: box, words and cursor are as they were", await now());
  await is("working"); await wait(200); await is("idle", "Stopped by you"); await wait(500); ok(JSON.stringify(await now()) === want, "61.2 the chat is stopped: as they were", await now());
  await page.evaluate(() => window.whole.open("0:1")); await wait(700); ok((await fin()).comments.some((one) => one === "Is this right for 0.5?/half"), "61.2 the page is left: the words are kept", await fin()); await page.evaluate((id) => window.whole.open(id), ID); await wait(1000); const back = await now(); ok(back[1] === "Is this right for 0.5?" && back[2] === 17, "61.2 come back to: the field is open, its cursor in the same place", back);
});
await part("stop", async ({ page, wait, fw, foot, under, row, is, fin, went }) => {
  await foot.click(); await page.keyboard.type("Make it shorter"); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().chats[id].state === "working", ID); await wait(900); await foot.fill("And this"); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().fin[id].held === true, ID); const before = await went();
  const still = await page.evaluate((id) => { const is = window.whole.get().chats[id].state; window.whole.stopChat(id); return is; }, ID); ok(still === "working", "61.3 (it was at work when it was stopped)", still); await wait(900); const head = await fw.locator(".fw-proof").innerText(); ok(/^Stopped in the middle\. Not tested since\./.test(head.trim()), "61.3 the headline says it", head); ok(/Stopped in the middle/.test(await row()), "61.3 the row in Chats says the same", await row()); ok(await fw.locator(".fw-proof .lucide-check").count() === 0, "61.3 no tick of an older test");
  ok(/Not sent: you stopped it/.test(await under()) && await fw.locator("[data-send]").count() === 1 && /Take back/.test(await fw.locator("[data-main]").innerText()), "61.4 the waiting words say so, with Send and Take back", await under()); await page.locator('[data-view="chats"] [data-row]').first().focus(); await wait(5600); ok(await went() === before, "61.4 nothing goes by itself after a Stop", await fin());
  const merge = await page.evaluate((id) => window.whole.truth(id), ID); ok(merge.proof.warn && merge.doubt, "61.3 the work is in doubt, for Merge too", merge.proof); await fw.locator("[data-send]").click(); await page.waitForFunction((n) => (window.whole.get().fin["0:9102"].asks ?? []).length > n, before, { timeout: 4000 }).catch(() => undefined); ok(await went() === before + 1, "61.4 Send sends them", await fin());
});
await part("moment", async ({ page, wait, foot, under, is, fin, went }) => {
  // The moment after Return: what is typed then is no part of what went, and no word is cut in two.
  await foot.click(); await page.keyboard.type("Keep the old sum"); await page.keyboard.press("Enter"); for (const one of ", too") { await page.keyboard.type(one); await wait(50); } await wait(1500);
  const asks = (await fin()).asks ?? [], left = await foot.inputValue(); ok(asks.at(-1) === "Keep the old sum" && left === ", too", "61.1 Return sends the words as they stood, and what is typed after it stays whole", [asks, left]);
  await page.waitForFunction((id) => window.whole.get().chats[id].state !== "working", ID, { timeout: 20000 }); await wait(900); await is("working"); /* No turn of the sample: its clock cannot end it. */ await foot.fill("And the docs"); const had = await went(); await page.keyboard.press("Enter");
  const at = await page.evaluate((id) => { const is = window.whole.get().chats[id].state; window.whole.stopChat(id); return is; }, ID); ok(at === "working", "61.4 (it was at work when it was stopped)", at); await wait(2600); ok(await went() === had && /Not sent: you stopped it/.test(await under()), "61.4 a Stop right after Return holds the words", [await fin(), await under()]);
});
await part("between", async ({ page, wait, foot, under, is, fin, went }) => {
  await is("working"); await foot.click(); await page.keyboard.type("And the docs"); await page.keyboard.press("Enter"); await page.waitForFunction((id) => window.whole.get().fin[id].held === true, ID);
  await page.evaluate((id) => { window.whole.set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "ended", doing: "Finished just now" } } })); window.whole.stopChat(id); }, ID); await wait(1600); ok(await went() === 0 && /Not sent: you stopped it/.test(await under()), "61.4 a Stop in the moment between two turns holds them too", [await fin(), await under()]);
});
console.log(bad.length ? `FAIL wait61 ${bad.length}` : "PASS wait61");
