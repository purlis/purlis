// PROTOTYPE (#10909), throwaway: never merged. The modals (137): the first ten from their real places by real presses, and every
// other one drawn once from the data. `node one/modals.mjs [theme]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const OUT = new URL("../shots/modals/", import.meta.url).pathname; mkdirSync(OUT, { recursive: true });
const theme = process.argv[2] ?? "dark"; let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${saw === "" ? "" : ` (${String(saw).slice(0, 400)})`}`); };
const { browser, page, errors } = await open({ query: `?theme=${theme}`, scale: 1.5 }); page.setDefaultTimeout(10_000);
const run = (what, ...more) => page.evaluate(what, ...more), wait = (ms) => page.waitForTimeout(ms), key = (one) => page.keyboard.press(one);
const shot = (name) => page.screenshot({ path: `${OUT}${name}-${theme}.png` });
const seen = () => run(() => { const one = document.querySelector('[role="alertdialog"], [role="dialog"]'); return one && { title: one.querySelector("h1, h2, [data-part=title]")?.textContent, on: document.activeElement?.textContent?.trim().slice(0, 60), answers: [...one.querySelectorAll("[data-dialog-action]")].map((each) => `${each.textContent.trim()}:${each.dataset.variant}`), out: one.getBoundingClientRect().bottom > innerHeight || [...one.querySelectorAll("*")].some((each) => each.scrollWidth > each.clientWidth + 2 && getComputedStyle(each).overflowX === "visible" && each.clientWidth > 0 && getComputedStyle(each).display !== "inline") }; });
const step = async (says, go, want) => { try { await go(); await wait(500); const now = await seen(); await shot(says.replace(/\W+/g, "-")); check(says, want(now), JSON.stringify(now)); } catch (error) { check(says, false, error.message); await shot(`fail-${says.replace(/\W+/g, "-")}`); } await key("Escape"); await wait(300); };
const act = async (words) => { await key("Meta+k"); await page.waitForFunction(() => document.activeElement?.closest(".w-palette")); await wait(100); await page.keyboard.type(words); await wait(400); await key("Enter"); };
const tried = async (says) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try button", { hasText: says }).first().click(); };

await step("37 stop everything below", () => act("Stop this chat and everything"), (now) => /and everything below it\?$/.test(now?.title) && now.on === "Cancel" && now.answers.at(-1).endsWith(":danger"));
await step("34 end a chat", () => tried("End the chat in front"), (now) => /^End chat/.test(now?.title) && now.answers.length === 3 && now.on === "Smart close");
await step("22 start a chat", () => act("Start a chat with choices"), (now) => now?.answers.at(-1) === "Start chat:primary");
await step("22 without the sandbox", async () => { await act("Start a chat with choices"); await wait(400); await page.getByText("Start without the sandbox").first().click(); }, (now) => now?.answers.at(-1) === "Start without the sandbox:grants");
await step("76 save all", () => act("Save all"), (now) => /^Save/.test(now?.title) && now.on === "Cancel");
await step("67 delete a workspace", async () => { await page.locator(".w-ws", { hasText: "mobile-onboarding" }).click({ button: "right" }); await wait(300); await page.getByRole("menuitem", { name: "Delete…" }).click(); }, (now) => /mobile-onboarding/.test(now?.title) && now.on === "Cancel");
await step("67 the second step", async () => { await page.locator(".w-ws", { hasText: "mobile-onboarding" }).click({ button: "right" }); await wait(300); await page.getByRole("menuitem", { name: "Delete…" }).click(); await wait(1900); await page.getByRole("button", { name: "Delete workspace" }).click(); await wait(1200); }, (now) => /anyway/.test(now?.answers.at(-1)) && now.on === "Cancel");
await step("42 without the sandbox", async () => { await page.locator('.w-pane[data-front] [aria-label^="More for"], .w-tabs [aria-label^="More for Make"]').first().click(); await wait(300); await page.getByRole("menuitem", { name: "Restart without the sandbox…" }).click(); }, (now) => /without the sandbox\?$/.test(now?.title) && now.answers.at(-1).endsWith(":grants") && now.on === "Cancel");
await step("14 the policy", () => run(() => window.whole.set({ dialog: { is: "modal", row: 14 } })), (now) => now?.answers.at(-1) === "Accept:grants" && now.on === "Keep my current rules");
await run(() => window.whole.set({ dialog: { is: "modal", row: 14 } })); await page.getByRole("button", { name: "Accept", exact: true }).click(); check("14 pressed right after it is drawn: nothing is done", await run(() => window.whole.get().dialog?.row === 14)); await key("Escape"); await wait(300);
await step("53 discard while a chat works there", async () => { await run(() => { const s = window.whole.get(), id = Object.values(s.chats).find((one) => /basket survive/.test(one.name)).id; window.whole.set({ chats: { ...s.chats, [id]: { ...s.chats[id], state: "working" } } }); window.whole.open(Object.values(s.chats).find((one) => /Move the search index/.test(one.name)).id); }); await wait(300); await tried("Changes"); await wait(1900); await page.locator('[aria-label^="Discard the change"]').first().click(); }, (now) => /^Discard this change while/.test(now?.title) && now.on === "Cancel");
await step("2 quit", () => act("Quit purlis"), (now) => /^Quitting ends/.test(now?.title) && now.on === "Cancel");
await act("Quit purlis"); await wait(1900); await page.getByRole("button", { name: "Quit purlis" }).click(); await wait(500); await shot("1-reopen"); check("1 after a quit, the page that reopens, on Reopen all", await run(() => document.activeElement.textContent === "Reopen all sessions" && /Reopen your sessions/.test(document.querySelector(".wi").textContent))); await key("Enter"); await wait(300); check("1 Return reopens all", await run(() => document.querySelector(".wi") === null));
await tried("Open this project?"); await wait(500); await shot("11-trust"); check("11 the trust page has every row, the line, and the grant's look", await run(() => { const text = document.querySelector(".wi").textContent; return ["Plugins", "Environment", "without a prompt", "Font files", "Programs", "Chats it would start", "no judgement"].every((one) => text.includes(one)) && document.activeElement.textContent === "Don't open" && document.querySelector('.wi [data-variant="grants"]') !== null; }));
await run(() => window.whole.set({ way: null })); await wait(300);

// Every one, once.
await tried("Every modal"); await wait(400); await shot("every"); const wrong = [];
const rows = await run(() => [...document.querySelectorAll(".one-every-rows button b")].map((one) => one.textContent));
for (const row of rows) {
  await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === row).click(), row); await wait(40);
  const fault = await run(() => { const stage = document.querySelector(".one-every-stage"), one = stage.querySelector('[data-scope="dialog"]'); if (!one) return "not drawn"; const wide = [...one.querySelectorAll("*")].find((each) => each.getBoundingClientRect().right > one.getBoundingClientRect().right + 1 && getComputedStyle(each).position !== "absolute"); const n = one.querySelectorAll("[data-dialog-action]").length; return wide ? `runs out: ${wide.className || wide.tagName}` : n > 3 ? `${n} answers` : ""; });
  if (fault) wrong.push(`${row} ${fault}`);
}
check(`every modal is drawn once, ${rows.length} of them, and stays in its box`, wrong.length === 0, wrong.join("; "));
for (const row of [14, 27, 39, 83, 100, 124]) { if (!rows.includes(String(row))) continue; await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === String(row)).click(), row); await wait(150); await shot(`every-${row}`); }
check("no error", errors.length === 0, errors.join());
await browser.close(); console.log(bad ? `${bad} not as it should be` : "PASS");
