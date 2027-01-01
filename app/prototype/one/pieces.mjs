// PROTOTYPE (#10909), throwaway. Finished work, the rest of it: one number for one piece wherever it is said, over all five; the states a
// piece can come to; and small things that were built and never pressed. `node one/pieces.mjs [theme] [width] [height]`
import { mkdirSync } from "node:fs";
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const [, , theme = "dark", w = "1440", h = "900"] = process.argv;
mkdirSync("shots/pieces", { recursive: true });
let bad = 0;
const ok = (says, is, more = "") => { if (!is) bad += 1; console.log(is ? "ok " : "BAD", says, is ? "" : String(typeof more === "string" ? more : JSON.stringify(more)).replaceAll("\n", " ").slice(0, 300)); };
const { browser, page, errors } = await open({ query: `?bar=off&theme=${theme}`, width: Number(w), height: Number(h), scale: 2 });
page.setDefaultTimeout(4000);
const wait = (ms) => page.waitForTimeout(ms), run = (what, more) => page.evaluate(what, more), shot = (name) => page.screenshot({ path: `shots/pieces/${name}-${theme}-${w}.png` });
const step = async (says, what) => { const had = errors.length; try { await what(); if (errors.length > had) console.log("    an error came in:", says); } catch (error) { ok(says, false, error.message); await shot(`fault-${says.replaceAll(" ", "-").slice(0, 20)}`); await page.keyboard.press("Escape"); await wait(200); } };
const show = async (id) => { await run((one) => { const s = window.whole.get(); window.whole.set({ fin: { ...s.fin, [one]: { comments: [], sent: [], ...s.fin[one], on: "changes" } } }); window.whole.open(one); }, id); await wait(700); };
const fw = page.locator(".fw:visible").first(), dialog = page.locator('[role="dialog"], [role="alertdialog"]').last();
const more = async (name) => { await fw.getByRole("button", { name: "More for this work" }).click(); await wait(250); const row = page.getByRole("menuitem", { name }); const n = await row.count(); return { n, press: () => row.first().click() }; };

const WANT = { "0:9101": 0, "0:9102": 7, "0:9103": 3, "0:9104": 41, "0:9105": 1 };
for (const [id, want] of Object.entries(WANT)) await step(`one number for ${id}`, async () => {
  await run((one) => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, [one]: { ...s.chats[one], committed: true } }, fin: { ...s.fin, [one]: { comments: [], sent: [], upToDate: true } } }); }, id); await show(id);
  const top = Number(/(\d+) files?/.exec(await fw.locator(".fw-files").innerText())[1]), foot = /of (\d+) files?/.exec(await fw.locator(".fw-foot > p").innerText())?.[1];
  const said = { top, foot: foot && Number(foot) }, name = await run((one) => { const b = window.whole.get().chats[one]; return b.name; }, id);
  const merge = fw.getByRole("button", { name: "Merge…" });
  if (await merge.count() || (id !== "0:9105" && (await fw.getByRole("button", { name: "More for this work" }).count()))) {
    if (await merge.count()) await merge.click(); else await (await more("Merge…")).press();
    if (await dialog.count()) { await wait(400); const says = await dialog.innerText(); said.merge = Number(/with (\d+) changed files?/.exec(says)?.[1] ?? /(\d+) changed files? on it/.exec(says)?.[1]); await page.keyboard.press("Escape"); await wait(300); }
  }
  const all = Object.values(said).filter((one) => one !== undefined);
  ok(`${name}: ${top} everywhere`, new Set(all).size === 1 && (want === 0 || top === want), said);
});
await step("it asks to push", async () => {
  await run(() => { window.notices.add(window.notices.make("slow", "0:9101")); }); await show("0:9101"); await shot("1-asks-to-push");
  ok("the one next press is its ask, and Merge is gone", (await fw.locator("[data-main]").innerText()) === "Open the ask" && (await fw.getByRole("button", { name: "Merge…" }).count()) === 0 && (await page.locator(".w-pane[data-front] .n-line:visible").count()) === 0, await fw.locator(".fw-foot").innerText());
  await fw.locator("[data-main]").click(); await wait(700);
  ok("it leads to that ask, never to an answer", await run(() => document.activeElement?.closest("[data-ask]")?.dataset.ask?.startsWith("slow") && !document.activeElement.matches("button.w-yes, .w-answers button")), await run(() => document.activeElement?.outerHTML.slice(0, 200)));
  await run(() => { const it = window.notices.q().asks.find((one) => one.id.startsWith("slow")); window.notices.withdraw([it.id], "elsewhere"); }); await wait(200);
});
await step("lines that change while one reads", async () => {
  await show("0:9102"); const lines = fw.locator("[data-line]");
  await lines.nth(1).click(); await wait(200); await page.keyboard.type("Why not here"); await page.keyboard.press("Enter"); await wait(200);
  await lines.nth(3).click(); await wait(200); await page.keyboard.type("Say why"); await page.keyboard.press("Enter"); await wait(200);
  await fw.locator("[data-main]").click(); await fw.getByText(/1 file changed since/).waitFor({ timeout: 6000 }).catch(() => {});
  const says = await fw.locator(".fw-bar").innerText(); ok("while it works one line says what changed since", /1 file changed since\./.test(says) && /7 files/.test(says), says);
  await fw.getByRole("button", { name: "Show", exact: true }).click(); await wait(300); await shot("2-changed-since");
  ok("Show shows it", (await fw.getByText("Since you looked", { exact: true }).count()) === 1);
  await wait(3200); await shot("3-line-gone"); ok("a comment on a line that went says so", /The line is gone/.test(await fw.innerText()), (await fw.innerText()).slice(0, 400));
});
await step("not committed", async () => {
  await run(() => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, "0:9102": { ...s.chats["0:9102"], committed: false } }, fin: { ...s.fin, "0:9102": { on: "changes", comments: [], sent: [] } } }); }); await wait(300);
  const at = await more("Discard…"); await at.press(); await wait(400); const says = await dialog.innerText(); await shot("4-discard");
  ok("Discard names the two that would be lost", /2 files not committed go for good: src\/invoice\/tax.ts and/.test(says), says); await page.keyboard.press("Escape"); await wait(300);
});
await step("its runner is gone", async () => {
  await run(() => { const s = window.whole.get(); window.whole.set({ fin: { ...s.fin, "0:9103": { on: "changes", sent: [], gone: "pushed", seen: "14:22", comments: [{ id: "k1", file: "src/net/again.ts", hunk: "n1", from: 1, to: 1, line: "+ x", says: "Wait longer" }] } } }); });
  await show("0:9103"); await shot("5-runner-gone"); const n = await run(() => window.whole.get().order.length);
  ok("what is written goes to nobody who is gone: the next press starts from the record", (await fw.locator("[data-main]").innerText()) === "Start from this record");
  await fw.locator("[data-main]").click(); await wait(700);
  const now = await run(() => { const s = window.whole.get(); return { n: s.order.length, wrote: Object.values(s.wrote).map((one) => one?.says ?? one).slice(-1), kept: s.fin["0:9103"].comments.length }; });
  ok("and has a branch of its own", new Set(await run(() => ["0:9103", window.whole.get().order.find((one) => /:new/.test(one))].map((id) => window.whole.truth(id).branch))).size === 2);
  ok("a new chat begins with the record and the comments, which stay", now.n === n + 1 && now.kept === 1 && /Wait longer/.test(JSON.stringify(now.wrote)), now); await shot("6-from-record");
});
await step("versions", async () => {
  await show("0:9105"); ok("a text says what changed and speaks of no tests", /1 file changed while this chat worked/.test(await fw.locator(".fw-proof").innerText()) && !/tests ran/i.test(await fw.innerText()));
  await fw.getByRole("button", { name: "Versions", exact: true }).click(); await wait(400); await shot("7-versions");
  ok("what was too large to keep is named", /3 files not kept: too large/.test(await dialog.innerText()), await dialog.innerText()); await page.keyboard.press("Escape"); await wait(300);
});
await step("rows", async () => {
  const rows = await run(() => { const s = window.whole.get(); window.whole.set({ chats: { ...s.chats, "0:9102": { ...s.chats["0:9102"], state: "ended", news: false, committed: false } } }); return true; }); await wait(300);
  const list = await page.locator('[data-view="chats"]').boundingBox(); await page.mouse.move(list.x + 100, list.y + 200);
  let says = ""; for (let n = 0; n < 14 && !/not committed/i.test(says); n++) { const row = page.locator('[data-view="chats"] [data-row="0:9102"]'); if (await row.count()) says = await row.innerText(); await page.mouse.wheel(0, 100); await wait(90); }
  ok("a read row with work that is nowhere else says Not committed", rows && /not committed/i.test(says), says);
  const row = page.locator('[data-view="chats"] [data-row="0:9105"]'); if (await row.count()) ok("the row of a text has no second line", !/tests/i.test(await row.innerText()), await row.innerText());
});
await step("who waits elsewhere", async () => {
  await page.locator(".w-project-now").first().hover(); await wait(500); const says = await page.locator(".w-project-says").innerText(); ok("the project icon says how many wait and where", /asks? waits?/.test(says) && / in /.test(says), says);
});
await step("a push is told once", async () => {
  await page.mouse.move(Number(w) / 2, 400);
  const branch = await run(() => { const s = window.whole.get(); return Object.values(s.chats).find((one) => /basket survive/.test(one.name))?.id; }); await run((id) => window.whole.open(id), branch); await wait(400);
  await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type("push"); await wait(300); const found = await page.locator("#w-found").innerText(); await page.keyboard.press("Escape"); await wait(300);
  await run(() => window.whole.page("diff", "basket-survives-a-reload")); await wait(500);
  const push = page.getByRole("button", { name: /^Push/ }).first(); await push.click(); await wait(2000); const yes = dialog.getByRole("button", { name: /^Push/ }).last(); await yes.click(); await wait(1500); await shot("8-pushed");
  const said = await run(() => [document.querySelector(".w-status")?.innerText ?? "", document.querySelector('[data-view="asks"]')?.innerText ?? ""]);
  ok("a push stands in the list of asks and not in the foot too", /Pushed/.test(said[1]) && !/Pushed/.test(said[0]), { said: said.map((one) => one.slice(0, 160)), found: found.slice(0, 60) });
});
await step("Tab reaches a pane's buttons", async () => {
  await run(() => { const s = window.whole.get(); window.whole.open(Object.values(s.chats).find((one) => /basket survive/.test(one.name)).id); }); await wait(600);
  const on = () => run(() => { const el = document.activeElement; return { name: el.getAttribute("aria-label") ?? "", head: el.closest(".w-pane-head, .w-pane-buttons, .w-tabs") !== null && !el.matches("[role=tab]"), tab: el.matches("[role=tab]"), none: el === document.body, seen: el.checkVisibility({ opacityProperty: true }) }; });
  await run(() => document.querySelector('.w-tabs [role=tab][aria-selected="true"]').focus()); await page.keyboard.press("Tab"); const first = await on(), had = [first];
  for (let n = 0; n < 9; n++) { await page.keyboard.press("ArrowRight"); await wait(40); had.push(await on()); }
  ok("Tab goes from a tab to its pane's head, the arrows to its menu and to Close, and each is seen", first.head && had.every((one) => one.seen) && had.some((one) => /^More for/.test(one.name)) && had.some((one) => /^Close the/.test(one.name)), had.map((one) => one.name));
  await run(() => document.querySelector('.w-tabs [role=tab][aria-selected="true"]').focus()); let lost = 0; for (let n = 0; n < 10; n++) { await page.keyboard.press("ArrowRight"); await wait(260); if ((await on()).none) lost++; }
  ok("ten arrows in the tabs never lose the keyboard", lost === 0, String(lost));
});
await step("Fewer edges", async () => {
  const boxes = () => run(() => [...document.querySelectorAll(".w-window button, .w-window [role=row]")].map((el) => { const b = el.getBoundingClientRect(); return [b.x, b.y, b.width, b.height].map(Math.round).join(); }).join("|"));
  const was = await boxes(); await run(() => document.documentElement.toggleAttribute("data-few-edges")); await wait(300); await shot("9-fewer-edges"); ok("Fewer edges moves nothing", (await boxes()) === was); await run(() => document.documentElement.toggleAttribute("data-few-edges"));
});
ok("no error", errors.length === 0, errors.slice(0, 2).join(" | "));
console.log(bad ? `${bad} not as it should be` : "PASS");
await browser.close();
