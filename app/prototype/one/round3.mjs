// PROTOTYPE (#10909), throwaway. The leaders' items 4 to 9, pressed: `node prototype/one/round3.mjs`.
// It leaves its pictures in shots/le-*.png.
import { open } from "./look.mjs";
const { browser, page, errors } = await open({ query: "?theme=dark" });
let bad = 0;
const said = (good, what, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const shots = new URL("../shots/", import.meta.url).pathname;
const take = (name) => page.screenshot({ path: `${shots}le-${name}.png` });
const step = async (name, act) => { try { await act(); } catch (error) { said(false, `${name} could not be pressed`, String(error.message).split("\n").slice(0, 2).join(" ")); } };
const attempt = async (name) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.getByRole("button", { name }).click(); await wait(900); };
const news = () => run(() => Object.values(whole.get().chats).filter((one) => one.project === 0 && one.news).map((one) => one.id));
const front = () => run(() => notices.frontOf(whole.get()));

await step("to read", async () => {
  const all = await news();
  said(all.length > 0, "chats the person started stay to read when they finish", `${all.length}`);
  const tasks = await run(() => Object.values(whole.get().chats).filter((one) => one.news && one.from !== undefined).length);
  said(tasks === 0, "a task is never to read: its result is its parent's");
  const here = await run((ids) => ids.find((id) => whole.get().chats[id].ws === "checkout-flow"), all);
  const id = here ?? all[0];
  await run((one) => whole.set((s) => ({ ws: { ...s.ws, 0: s.chats[one].ws } })), id); await wait(300);
  const row = page.locator(`[data-view="chats"] [data-row="${id}"]`);
  await row.scrollIntoViewIfNeeded(); await row.click(); await wait(400);
  said((await news()).includes(id), "opening it changes nothing");
  await take("toread");
  await page.keyboard.press("Meta+Shift+D"); await wait(200);
  said(!(await news()).includes(id), "Done, one key, and it is read");
});
await step("written to", async () => {
  const id = await run(() => Object.values(whole.get().chats).find((one) => one.project === 0 && one.from === undefined && one.state === "idle")?.id ?? null);
  if (!id) return said(false, "no idle chat to write to");
  await run((one) => whole.set((s) => ({ chats: { ...s.chats, [one]: { ...s.chats[one], state: "ended", news: true } }, ws: { ...s.ws, 0: s.chats[one].ws } })), id); await wait(200);
  await page.locator(`[data-view="chats"] [data-row="${id}"]`).click(); await wait(500);
  await page.locator(`[data-pane="${id}"] .n-term textarea`).focus();
  await page.keyboard.type("And now the tests"); await page.keyboard.press("Enter"); await wait(200);
  said(!(await news()).includes(id), "written to, it is read");
  await page.locator(`[data-pane="${id}"] .one-doing`).click(); await wait(200);
  const words = await page.locator(".one-words").innerText();
  said(words.startsWith("And now the tests"), "a press on the head's line shows the person's last words", words.replaceAll("\n", " "));
  await take("words");
  await page.keyboard.press("Escape"); await wait(150);
  said(await page.locator(".one-words").count() === 0, "Escape closes them");
});
await step("finished", async () => {
  await run(() => whole.set((s) => ({ ws: { ...s.ws, 0: "checkout-flow" } }))); await wait(300);
  const rows = await run(() => [...document.querySelectorAll('[data-view="chats"] [data-row^="finished:"]')].map((one) => one.innerText.replaceAll("\n", " ")));
  const lost = await run(() => { const s = whole.get(); return Object.values(s.chats).filter((one) => one.project === 0 && one.state === "failed" && !s.looked.includes(one.id)).length; });
  await page.getByRole("button", { name: "More for Chats" }).click({ force: true }); await page.getByRole("menuitem", { name: "Unfold everything" }).click(); await wait(400);
  const all = await run(() => [...document.querySelectorAll('[data-view="chats"] [data-row^="finished:"]')].length);
  said(all > 0, "finished tasks have one row under their parent", `${all} in this workspace`);
  await take("finished");
  await page.getByRole("button", { name: "More for Chats" }).click({ force: true }); await page.getByRole("menuitem", { name: "Fold everything", exact: true }).click(); await wait(200);
  console.log(`     folds in view: ${JSON.stringify(rows)}, failed and not looked at: ${lost}`);
});
await step("next", async () => {
  const ask = async (words) => { await page.keyboard.press("Meta+k"); await wait(150); await page.keyboard.type(words); await page.keyboard.press("Enter"); };
  await run(() => whole.set((s) => ({ ws: { ...s.ws, 0: "checkout-flow" } }))); await wait(300);
  const from = await front();
  await page.locator(`[data-pane="${from}"] .n-term textarea`).focus();
  const went = [];
  for (let n = 0; n < 3; n++) { await ask("Next chat that needs you"); await wait(450); went.push(await front()); }
  const waits = await run((ids) => ids.map((id) => whole.get().chats[id].state), went);
  said(new Set(went).size === 3 && waits[0] === "needs", "⌘K, next: goes from one chat that needs the person to the next", waits.join());
  const on = await run(() => [document.activeElement.dataset.pane ?? "", document.activeElement.closest(".w-answers") !== null]);
  said(await run((id) => document.activeElement.closest(".n-term") !== null && document.activeElement.closest("[data-pane]").dataset.pane === id, went[2]) && !on[1], "the keyboard is in its terminal, on none of the answers");
  await ask("Back to where you were"); await wait(450);
  said(await front() === from && await run(() => document.activeElement.closest(".n-term") !== null), "⌘K, back: is back where they were typing");
});
await step("a no", async () => {
  await run(() => { whole.set((s) => ({ right: { ...s.right, top: "asks" } })); notices.put({ scope: "project" }); }); await wait(300);
  const deny = page.locator('[data-view="asks"] article:not([data-kind="stopped"]) [data-no]').first();
  const id = await deny.evaluate((one) => one.closest("[data-ask]").dataset.ask);
  await deny.focus(); await page.keyboard.press("Enter"); await wait(1500);
  const on = await run(() => document.activeElement.dataset.ghost ?? document.activeElement.outerHTML.slice(0, 80));
  said(on === id, "after a no the keyboard stays on that place", on === id ? "" : on);
  await take("no");
  const ended = await run(() => notices.q().asks.length);
  await page.keyboard.press("Enter"); await wait(300);
  said(await run(() => notices.q().asks.length) === ended, "a second Enter answers nothing");
  await page.locator(`[data-ghost="${id}"]`).getByRole("button", { name: "Tell it why" }).click(); await wait(500);
  said(await run(() => document.activeElement.closest(".n-term") !== null), "Tell it why is its terminal");
});
await step("often", async () => {
  await attempt("The same command, a fourth time");
  const pane = await front();
  await page.keyboard.press("Meta+Shift+I"); await wait(400);
  const line = page.locator(".one-often").first();
  if (await line.count() === 0) { const row = page.locator('[data-view="asks"] button[data-ask]').filter({ hasText: "npm test" }).last(); await row.click(); await wait(300); }
  said(await line.count() > 0, "the third yes offers the rule", await line.count() ? await line.innerText() : pane);
  await line.scrollIntoViewIfNeeded(); await take("often");
  const grave = await run(() => [...document.querySelectorAll('[data-view="asks"] article')].filter((one) => one.querySelector(".one-often") && ["push", "merge", "login", "release", "run", "tag"].includes(one.dataset.kind)).length);
  said(grave === 0, "no push, merge, secret, login or release has it");
});
await step("away", async () => {
  await attempt("Back after 40 minutes");
  const card = page.locator(".one-away");
  const text = (await card.innerText()).split("\n").filter(Boolean);
  const true_ = await run(() => { const s = whole.get(); const mine = Object.values(s.chats).filter((one) => one.project === s.project); return [mine.filter((one) => ["failed", "stuck"].includes(one.state) && !s.looked.includes(one.id)).length, notices.q().asks.filter((one) => one.project === s.project).length, mine.filter((one) => one.news).length]; });
  said(true_.every((n) => n === 0 || text.some((one) => one.startsWith(`${n} `))), "its three lines are counted", `${text.join(" / ")} (${true_})`);
  await take("away");
  await card.getByRole("button", { name: /to read/ }).click(); await wait(400);
  const rows = await run(() => [...document.querySelectorAll('[data-view="chats"] [role="row"]')].length);
  said(rows === true_[2], "“to read” shows those chats in the list", `${rows}`);
  await take("away-read");
  await card.getByRole("button", { name: "Dismiss" }).click(); await wait(200);
  said(await card.count() === 0, "dismissed, it is gone");
  const log = await page.locator('[data-view="updates"]').innerText();
  said(/You allowed migrate\.sh/.test(log) && /It failed 4 min later/.test(log), "the Log says what a yes led to");
});
said(errors.length === 0, "no errors", errors.slice(0, 2).join(" | "));
console.log(`${bad} not as it should be`);
await browser.close();
process.exitCode = bad ? 1 : 0;
