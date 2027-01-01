// PROTOTYPE (#10909), throwaway: never merged. Finished work by real presses: five pieces, comments, "Read, next", Undo, a refused merge, and
// a chat that finishes in front of the person. node one/done.mjs [theme] [width]
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440), dir = `shots/done/${theme}-${width}`;
mkdirSync(dir, { recursive: true });
let bad = 0;
const check = (says, ok, more) => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : (JSON.stringify(more) ?? "").slice(0, 500)); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width, height: width < 1100 ? 700 : 900, scale: 2 });
page.setDefaultTimeout(9000);
const wait = (ms) => page.waitForTimeout(ms), shot = (says) => page.screenshot({ path: `${dir}/${says}.png` });
const front = () => page.evaluate(() => document.querySelector(".w-pane[data-front]")?.dataset.pane ?? document.querySelector("[data-pane]")?.dataset.pane);
const sends = async () => await page.locator(".fw:visible").first().locator("[data-send]").count() === 1 && !/^Send/.test(await page.locator(".fw:visible").first().locator("[data-main]").innerText());
const fw = page.locator(".fw:visible").first(), main = fw.locator("[data-main]"), under = fw.locator(".fw-foot > p"), proof = fw.locator(".fw-proof");
const state = async () => ({ front: await front(), proof: (await proof.innerText()).trim(), warn: await proof.getAttribute("data-warn") !== null, main: (await main.innerText()).trim(), under: (await under.innerText()).trim() });
const mainAt = () => main.evaluate((el) => { const at = el.getBoundingClientRect(); return [Math.round(at.right), Math.round(at.top)].join(); });
const step = async (says, act) => { try { await act(); } catch (error) { check(says, false, String(error).split("\n").slice(0, 3).join(" ")); await shot(`bad-${bad}`); } };
await wait(900);
await step("opens", async () => {
  const row = page.locator('[data-view="chats"] [data-row="0:9101"]').first(); if (!await page.locator('[data-view="chats"]').first().isVisible()) { await page.getByRole("button", { name: /^Chats/ }).first().click(); await wait(400); }
  await page.locator('[data-view="chats"] [data-row]').first().hover(); for (let n = 0; n < 12 && !await row.count(); n += 1) { await page.mouse.wheel(0, 160); await wait(120); }
  await row.click(); await wait(700); await shot("1-passed");
  const now = await state(); check("1 from the list it shows its change, one honest sentence, no triangle", now.front === "0:9101" && now.proof === "npm test passed after the last edit" && !now.warn && now.main === "Read, next", now);
  check("the next one is named", now.under.startsWith("Next: Round tax"), now.under);
});
const spot = await mainAt().catch(() => "");
await step("done, next", async () => {
  await main.dblclick(); await wait(700); const now = await state(); await shot("2-edits");
  check("a double press goes on by one piece only, in the same tab", now.front === "0:9102" && now.proof === "3 edits came after npm test passed" && now.warn, now);
  check("the main button did not move", await mainAt() === spot, [spot, await mainAt()]);
  check("edited after the tests and tests that lost lines come first", (await fw.locator(".pg-file > h3 em").allInnerTexts()).join() === "Edited after the tests,Edited after the tests,Edited after the tests,A test lost 4 lines", await fw.locator(".pg-file > h3 em").allInnerTexts());
});
await step("comments", async () => {
  await wait(600);
  const lines = fw.locator("[data-line]"), tops = () => lines.evaluateAll((all) => all.map((one) => Math.round(one.getBoundingClientRect().top)).join()), was = await tops(), above = (all) => all.split(",").slice(0, 4).join();
  await lines.nth(3).click(); await wait(250); await shot("3-writing"); check("a comment field opens under its line; that line and all above it stay", await fw.locator(".fw-write textarea").count() === 1 && above(await tops()) === above(was) && await tops() !== was, null);
  await page.keyboard.type("Keep the name sum here"); await page.keyboard.press("Enter"); await wait(250);
  check("Return keeps it; Send comes beside the field", await sends() && above(await tops()) === above(was), await state());
  const a = await lines.nth(6).boundingBox(), b = await lines.nth(5).boundingBox();
  await page.mouse.move(b.x + 200, b.y + 6); await page.mouse.down(); await page.mouse.move(a.x + 200, a.y + 6, { steps: 4 }); await page.mouse.up(); await wait(250);
  check("over several lines", (await fw.locator(".fw-write textarea").getAttribute("aria-label")) === "Comment on 2 lines", null);
  await page.keyboard.type("Say from which day"); await page.keyboard.press("Escape"); await wait(250);
  check("Escape closes and keeps", await sends() && await page.evaluate(() => window.whole.get().fin["0:9102"].comments.length) === 2, await state()); await shot("4-two-comments");
  await page.keyboard.press("Meta+Shift+D"); await wait(300); const no = await state(); check("⌘⇧D with words unsent marks nothing", no.front === "0:9102" && no.under === "Send or remove your 2 comments first.", no);
  await fw.locator(".fw-foot textarea").click(); await page.keyboard.type("Two small things"); await page.keyboard.press("Meta+Enter"); await wait(500); const at = await state();
  check("sent as one message; one stays; it works again", at.front === "0:9102" && at.proof === "3 edits came after npm test passed" && (await fw.locator(".fw-now").innerText()).startsWith("It works again. You see") && at.main === "Next", at); await shot("5-works-again");
  await wait(6600); const back = await state(), chips = await fw.locator(".fw-chip b").allInnerTexts(); await shot("6-came-back");
  check("it comes back: Since you looked, and each comment says what became of it", chips.length > 0 && chips.every((one) => /hanged since/.test(one)) && await fw.getByText("Since you looked", { exact: true }).count() === 1, { back, chips });
  check("where a line stayed as it was, that is said", /1 of 2 commented lines not changed/.test(await fw.locator(".fw-where").innerText()), await fw.locator(".fw-where").innerText());
});
await step("failed", async () => {
  await main.click(); await wait(800); const now = await state(); await shot("7-failed");
  check("failed tests: Show what failed first", now.front === "0:9103" && now.proof === "npm test failed" && now.main === "Show what failed", now);
  await page.keyboard.press("Meta+Shift+D"); await wait(400); const key = await state(); await shot("8-what-failed");
  check("⌘⇧D opens the failure and stops", key.front === "0:9103" && await fw.locator(".fw-out").count() === 1 && key.main === "Ask it to fix" && await fw.locator("[data-done]").innerText() === "Read, next", key);
  await wait(700); await fw.locator("[data-done]").click(); await wait(800);
});
await step("41 files", async () => {
  const now = await state(); await shot("9-41-files");
  check("41 files: 30 generated ones in one line, the lock file beside them", now.front === "0:9104" && /41 files/.test(await fw.locator(".fw-files").innerText()) && await fw.getByText("30 generated files", { exact: true }).count() === 1 && await fw.locator('section[aria-label="package-lock.json"]').count() === 1, { now, files: await fw.locator(".fw-files").innerText() });
  await fw.getByRole("button", { name: "Merge…" }).click(); await wait(500); const no = await state(); await shot("11-not-merged");
  check("what would surely be refused is said in the line under the field, before any question, and no button changes", await page.locator('[role="dialog"], [role="alertdialog"]').count() === 0 && no.proof === "npm test passed, 1 test skipped" && /Not merged: main has 4 newer commits/.test(await fw.locator(".fw-foot > p").innerText()) && /^Read/.test(no.main) && await fw.getByRole("button", { name: "Merge…" }).count() === 1, no);
  await fw.getByRole("button", { name: "Ask it to fix" }).click(); await wait(400); check("it fills the field and sends nothing", /Merge main into .*Then run npm test again/.test(await fw.locator(".fw-foot textarea").inputValue()) && await sends(), await state());
  await fw.locator(".fw-foot textarea").fill(""); await wait(600);
  await page.evaluate(() => window.whole.set((s) => ({ fin: { ...s.fin, "0:9104": { ...s.fin["0:9104"], clash: false, upToDate: true } } }))); await wait(200);
  await fw.getByRole("button", { name: "Merge…" }).click(); await wait(2200); await shot("10-merge");
  const box = page.locator('[role="dialog"], [role="alertdialog"]').last(); const asks = await box.innerText(); check("Merge counts as the page does and names every doubt, and so does its button", /with 41 changed files/.test(asks) && /npm test passed, 1 test skipped/.test(asks) && /of 41 files not shown/.test(asks) && /not shown, 31 of them generated or lock files/.test(asks) && /Merge with 1 skipped test and \d+ files not shown/.test(asks), asks);
  await page.keyboard.press("Escape"); await wait(600); await main.click(); await wait(800);
});
await step("no repo", async () => {
  const now = await state(); await shot("12-no-repo");
  check("no repo, only a text: it says what changed and speaks of no tests", now.front === "0:9105" && now.proof === "1 file changed while this chat worked" && !now.warn && await fw.getByRole("button", { name: "Versions", exact: true }).count() === 1 && /1 file/.test(await fw.locator(".fw-files").innerText()), now);
  await page.keyboard.press("Meta+Shift+D"); await wait(800); const on = await state();
  await page.keyboard.press("Meta+z"); await wait(700); const undone = await state(); check("⌘Z brings it back to read, in its place", undone.front === "0:9105" && /^Read/.test(undone.main), { on, undone });
  const text = await fw.innerText(); check("never Accept, Approve, Done at or a score", !/Accept|Approve|Done at|score/i.test(text), text.slice(0, 200));
});
await step("in front", async () => {
  const id = await page.evaluate(() => { const s = window.whole.get(); return s.order.find((one) => s.chats[one].state === "working" && s.chats[one].project === s.project && s.chats[one].ws === "checkout-flow" && !s.chats[one].from); });
  await page.evaluate((one) => window.whole.open(one), id); await wait(700); const box = page.locator(`[data-pane="${id}"]`), was = await box.locator(".n-term-box").evaluate((el) => JSON.stringify(el.getBoundingClientRect()));
  await page.evaluate((one) => window.whole.set((s) => ({ chats: { ...s.chats, [one]: { ...s.chats[one], state: "ended", news: true } } })), id); await wait(700); await shot("13-finished-in-front");
  check("a chat that finishes in front stays on its terminal, and nothing moves", await box.locator(".fw").count() === 0 && await box.locator(".n-term-box").evaluate((el) => JSON.stringify(el.getBoundingClientRect())) === was, id);
});
check("no error in the console", errors.length === 0, errors.slice(0, 3));
console.log(bad ? `FAIL ${bad}` : "PASS");
await browser.close();
