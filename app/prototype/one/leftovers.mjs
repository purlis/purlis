// PROTOTYPE (#10909), throwaway: never merged. What 142, 145 and 146 left over: the policy in the hand, reports in Notices, one list
// with Revoke, the keyboard after what closes, the lower part's height. `node one/leftovers.mjs [theme]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark";
const { browser, page, errors } = await open({ query: `?theme=${theme}`, scale: 2 });
page.setDefaultTimeout(12000);
mkdirSync("shots/leftovers", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : String(more).slice(0, 300)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const shot = (name) => page.screenshot({ path: `shots/leftovers/${name}-${theme}.png` });
const tried = async (says) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: says, exact: true }).click(); await wait(900); };
const part = async (name, act) => { try { await act(); } catch (error) { check(name, false, error.message.split("\n").slice(0, 4).join(" ")); await shot(`fault-${name.replaceAll(" ", "-")}`); await run(() => window.whole.set({ dialog: null, allWs: false, palette: false })); await wait(300); } };
const keysAt = () => run(() => { const on = document.activeElement; return on?.closest(".w-pane[data-front]") ? "prompt" : `${on?.tagName}.${on?.className}`; });
const title = () => run(() => document.querySelector('[role="dialog"], [role="alertdialog"]')?.textContent ?? "");
await wait(1200);

await part("policy", async () => {
  await tried("Three projects changed their policy");
  check("policy: three asks, no dialog", await run(() => window.notices.q().asks.filter((one) => one.kind === "loosen").length === 3 && window.whole.get().dialog === null));
  await run(() => window.notices.put({ scope: "project" })); await wait(500);
  const card = page.locator('[data-view="asks"] [data-ask="loosen-lantern"]'); await card.scrollIntoViewIfNeeded(); await wait(300);
  if (await card.getByRole("button", { name: "Read the 3 rules" }).count() === 0) { await card.click(); await wait(500); }
  await shot("policy-card"); await card.getByRole("button", { name: "Read the 3 rules" }).click(); await wait(400);
  const one = await title(); await shot("policy-page");
  check("policy: its page says 1 of 3, and leaving it decides nothing", /1 of 3/.test(one) && /Decide later/.test(one) && !/Keep my current/.test(one), one);
  await page.keyboard.press("Escape"); await wait(400);
  check("policy: it stays in the hand after Escape", await run(() => window.notices.q().asks.filter((each) => each.kind === "loosen").length === 3));
  await card.getByRole("button", { name: "Read the 3 rules" }).click(); await wait(300);
  await page.getByRole("button", { name: "Loosen 3 rules", exact: true }).click(); await wait(300);
  check("policy: pressed at once it does not count", await run(() => window.notices.q().asks.filter((each) => each.kind === "loosen").length === 3));
  await wait(1900); await page.getByRole("button", { name: "Loosen 3 rules", exact: true }).click(); await wait(700);
  const two = await title(); check("policy: the next project follows, 2 of 3", /2 of 3/.test(two) && /tidepool/.test(two), two); await page.keyboard.press("Escape"); await wait(400);
  check("policy: two are left", await run(() => window.notices.q().asks.filter((each) => each.kind === "loosen").length === 2));
});
await part("reports", async () => {
  await tried("5. Reports, a quiet card in Notices"); await wait(300); await shot("reports");
  const save = page.locator(".w-reports").getByRole("button", { name: "Save" });
  const off = () => run(() => { const one = [...document.querySelectorAll(".w-reports button")].find((each) => each.textContent.trim() === "Save"); return one.disabled || one.getAttribute("aria-disabled") === "true"; });
  check("reports: Save is off, nothing is chosen", (await off()) && await run(() => document.querySelectorAll('.w-reports input:checked').length === 0));
  await page.locator(".w-reports").getByText("Don't send", { exact: true }).click(); await page.locator(".w-reports").getByText("Allow", { exact: true }).click(); await wait(1800);
  check("reports: both chosen, Save is on", !(await off())); await save.click(); await wait(300);
  check("reports: the card is gone", await run(() => document.querySelector(".w-reports") === null));
});
await part("a task", async () => {
  await run(() => { const id = Object.values(window.whole.get().chats).find((one) => /basket survive/.test(one.name)).id; window.notices.put({ asks: [], ended: [] }); window.notices.add({ ...window.notices.make("reach", id), until: undefined }); window.whole.showEnd("right", "asks"); window.notices.put({ scope: "project" }); }); await wait(2200);
  await page.locator('[data-view="asks"]').getByRole("button", { name: "Allow for…" }).click(); await wait(1900); await shot("task-menu");
  await page.getByRole("menuitem", { name: /Allow for this task and its children/ }).click(); await wait(900);
  await run(() => document.querySelector('[aria-label="Settings"], [aria-label^="Settings"]')?.click()); await wait(900);
  await page.getByRole("radio", { name: "You" }).or(page.getByRole("button", { name: "You", exact: true })).first().click({ force: true }); await wait(400); await page.getByText("Allowed", { exact: true }).first().click(); await wait(600);
  const text = await run(() => [...document.querySelectorAll('[data-setting^="allowed:"]')].map((one) => one.textContent)); await shot("revoke");
  check("a task: the commands and the task's right stand in one list", text.length === 6 && text.some((one) => /api\.example\.com/.test(one)), text.join(" | "));
  await page.getByRole("button", { name: /^Revoke: Make the basket/ }).click(); await wait(300);
  check("a task: Revoke, with Undo", await run(() => [...document.querySelectorAll('[data-setting^="allowed:"]')].filter((one) => /Revoked/.test(one.textContent)).length === 1));
  await run(() => location.reload()); await wait(1500);
});
await part("148", async () => {
  const hand = await run(() => { const own = document.querySelector(".w-project-now > .w-own"), range = document.createRange(); range.selectNodeContents(own); const a = range.getBoundingClientRect(), b = document.querySelector(".w-project-now > .w-elsewhere").getBoundingClientRect(); return { right: a.right, left: b.left - 2, bottom: a.bottom, top: b.top }; });
  check("148 a: the hand does not cover the letter", hand.right <= hand.left + 0.5, JSON.stringify(hand));
  await tried("Every modal"); await run(() => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === "57").click()); await page.getByRole("button", { name: "Show it where it belongs" }).click(); await wait(700);
  await run(() => { window.whole.set({ past: [{ says: "design-kit is removed from checkout-flow. Nothing is deleted", at: Date.now(), project: 0 }, { says: "Rank results by what was bought", second: "Finished in search-rewrite, for Make the basket survive a reload", chat: Object.keys(window.whole.get().chats)[1], at: Date.now(), project: 0 }] }); window.whole.showEnd("right", "updates"); }); await wait(500); await shot("log");
  const rows = await run(() => [...document.querySelectorAll('[data-view="updates"] [data-row], [data-view="updates"] [role="row"]')].slice(0, 5).map((one) => ({ high: Math.round(one.getBoundingClientRect().height), left: Math.round(one.querySelector(".w-first").getBoundingClientRect().left) })));
  check("148 b: one height and one left edge in Log", new Set(rows.map((one) => one.high)).size === 1 && new Set(rows.map((one) => one.left)).size === 1, JSON.stringify(rows));
  await run(() => window.whole.open(Object.values(window.whole.get().chats).find((one) => /^Rank results/.test(one.name)).id)); await wait(600); await shot("elsewhere");
  check("148 c: a tab says the whole workspace, and no asker", await run(() => { const place = document.querySelector(".w-tabs .w-in-place > span"); return place.scrollWidth <= place.clientWidth && document.querySelector(".w-tab .w-for-whom") === null; }));
  await page.setViewportSize({ width: 1024, height: 700 }); await run(() => { window.notices.put({ scope: "project" }); window.whole.showEnd("right", "asks"); }); await wait(700); await shot("push");
  const uneven = await run(() => [...document.querySelectorAll('[data-view="asks"] .n-ask .w-answers')].filter((box) => { const all = [...box.children].filter((one) => one.dataset.scope === "button").map((one) => one.getBoundingClientRect()); return new Set(all.map((one) => Math.round(one.top))).size > 1 && new Set(all.map((one) => Math.round(one.width))).size > 1; }).map((one) => one.textContent));
  check("148 d: answers on one line, or each the whole width", uneven.length === 0, uneven.join(" | "));
  await page.setViewportSize({ width: 1440, height: 900 }); await run(() => location.reload()); await wait(1500);
});
await part("undo", async () => {
  await tried("Every modal"); await run(() => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === "68").click()); await page.getByRole("button", { name: "Show it where it belongs" }).click(); await wait(900);
  const has = () => run(() => /design-kit/.test([...document.querySelectorAll('[data-view="repos"] [data-row]')].map((one) => one.dataset.row).join()));
  const gone = !(await has()); await page.getByRole("button", { name: "Undo", exact: true }).click(); await wait(500); check("undo: the repo goes, and comes back", gone && await has(), `${gone}`);
});
await part("keyboard", async () => {
  await run(() => window.whole.showEnd("left", "chats")); await wait(200);
  const row = page.locator('[data-view="chats"] [role="row"]').first(); await row.click(); await wait(500); await row.focus(); await page.keyboard.press("F2"); await wait(500); await page.keyboard.type("Another name"); await page.keyboard.press("Enter"); await wait(900);
  check("keyboard: a name typed in its row, then the prompt", (await keysAt()) === "prompt", await keysAt());
  await page.keyboard.press("Meta+k"); await wait(400); await page.keyboard.type("Plan the spring"); await wait(300); await page.keyboard.press("Enter"); await wait(900); check("keyboard: ⌘K, then the prompt", (await keysAt()) === "prompt", await keysAt());
  const lost = [];
  for (const dialog of [{ is: "start" }, { is: "workspace" }, { is: "repo" }, { is: "modal", row: 66 }, { is: "modal", row: 76 }, { is: "modal", row: 2 }, { is: "modal", row: 42 }]) {
    await run((dialog) => { document.activeElement?.blur(); window.whole.set({ dialog }); }, dialog); await wait(350); await page.keyboard.press("Escape"); await wait(700);
    if ((await keysAt()) !== "prompt") lost.push(`${JSON.stringify(dialog)}: ${await keysAt()}`);
  }
  check("keyboard: seven dialogs closed by Escape, then the prompt", lost.length === 0, lost.join("; "));
});
await part("could", async () => {
  await run(() => window.whole.showEnd("left", "repos")); await wait(300);
  const line = page.locator('.w-side[data-side="left"] .w-handle[data-at="low"]'); const tall = () => run(() => document.querySelector('.w-side[data-side="left"] [data-low]')?.getBoundingClientRect().height ?? 0);
  const box = await line.boundingBox(); await page.mouse.move(box.x + 60, box.y + 2); await page.mouse.down(); await page.mouse.move(box.x + 60, box.y - 80, { steps: 4 }); await page.mouse.up(); await wait(200); const was = await tall();
  const now = await line.boundingBox(); await page.mouse.move(now.x + 60, now.y + 2); await page.mouse.down(); await page.mouse.move(now.x + 60, 890, { steps: 10 }); await page.mouse.up(); await wait(200); const shut = await tall();
  await page.locator('[data-view-icon="repos"] button').first().click(); await wait(400); const back = await tall();
  check("could: dragged shut, it comes back as high as it was", Math.abs(back - was) < 4 && shut < 60 && was > 200, `${was} ${shut} ${back}`);
  await page.setViewportSize({ width: 760, height: 560 }); await wait(500); await run(() => window.whole.showEnd("left", "chats")); await wait(500);
  await page.locator('[data-view-icon="repos"] button').first().click(); await wait(600); await shot("small");
  check("could: at 760 the Repos icon shows Repos", await run(() => { const one = document.querySelector('[data-view="repos"]'); return one !== null && one.getBoundingClientRect().height > 80; }), await run(() => JSON.stringify({ left: window.whole.get().left, shut: window.whole.get().shut, by: window.whole.get().byHand })));
  await page.setViewportSize({ width: 1440, height: 900 }); await wait(300);
  await tried("Welcome"); await tried("Every modal"); check("could: the way in does not stay over what comes", await run(() => window.whole.get().way === null));
});
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
