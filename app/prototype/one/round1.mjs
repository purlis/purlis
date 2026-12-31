// PROTOTYPE (#10909), throwaway. What the first attack found, pressed again: `node prototype/one/round1.mjs`.
// It leaves its pictures in shots/r1-*.png.
import { open } from "./look.mjs";
const { browser, page, errors } = await open({ query: "?bar=off" });
let bad = 0;
const said = (good, what, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const shots = new URL("../shots/", import.meta.url).pathname;
const take = (name) => page.screenshot({ path: `${shots}r1-${name}.png` });
const step = async (name, act) => { await run(() => globalThis.settings.put({ open: false })); try { await act(); } catch (error) { said(false, `${name} could not be pressed`, String(error.message).split("\n")[0]); await take(`bad-${name}`); } };

await step("folded", async () => {
  const asked = page.locator(".calm-asked").first();
  const name = await asked.getAttribute("aria-label");
  const before = await run(() => globalThis.whole.get().tabs.length);
  await asked.click(); await wait(500);
  const on = await run(() => document.activeElement.dataset.ask ?? "");
  said(on !== "" && before === await run(() => globalThis.whole.get().tabs.length), `a folded row, “${name}”, goes to its ask`, on);
});
await step("dots", async () => {
  const row = page.locator('[data-view="chats"] [data-row]:has(.calm-beside)').first();
  await row.hover(); await wait(250);
  const both = await row.evaluate((one) => {
    const box = (css) => { const at = one.querySelector(css); return at && Number(getComputedStyle(at).opacity) > 0.9 ? at.getBoundingClientRect() : null; };
    const mark = box(".calm-beside"), dots = box(".calm-more"), label = one.querySelector('[data-part="label"]').getBoundingClientRect();
    return { mark: !!mark, dots: !!dots, after: !!mark && !!dots && dots.left >= mark.right - 1, name: Math.round(label.width) };
  });
  said(both.mark && both.dots && both.after, "a row keeps its marks under the pointer, and the dots stand after them", JSON.stringify(both));
  await take("dots");
});
await step("stop", async () => {
  const count = () => run(() => { const w = globalThis.whole.get(); const on = Object.values(w.chats).filter((one) => one.state === "working"); const ws = w.ws[w.project]; return [on.filter((one) => one.project === w.project && one.ws === ws).length, on.filter((one) => one.project === w.project).length, on.length]; });
  const n = await count();
  const stop = page.locator(".w-stop-all");
  said((await stop.innerText()).trim() === `Stop ${n[0]}` && await stop.evaluate((one) => one.scrollWidth <= one.clientWidth), "Stop says how many it stops, whole", await stop.innerText());
  await take("stop");
  await stop.click(); await wait(300);
  const left = await count();
  said(left[0] === 0 && left[2] === n[2] - n[0], "and stops this workspace alone", left.join(", "));
  await page.getByRole("button", { name: /Let chats start/ }).click(); await wait(300);
  said((await count())[2] === n[2], "and starts them again");
  await page.getByRole("button", { name: /Stop more/ }).click(); await wait(250);
  const rows = await page.getByRole("menuitem").allInnerTexts();
  said(rows[0].includes(`${n[1]} `) && rows[1].includes(`${n[2]} `), "the wider ones say their number and their reach", rows.join(" | "));
  await page.keyboard.press("Escape"); await wait(150);
});
await step("split", async () => {
  // One pane alone has room for a second one.
  await run(() => { const w = globalThis.whole.get(); globalThis.whole.set({ tabs: w.tabs.map((one) => ({ ...one, tree: { kind: "chat", id: one.focus } })) }); });
  await wait(300);
  await page.getByRole("button", { name: "Split to the right" }).first().click(); await wait(300);
  const rows = await page.getByRole("menuitem").allInnerTexts();
  said(rows.length > 1 && rows.at(-1) === "New chat", "a split offers the open chats, then a new one", rows.join(" | "));
  await take("split");
  await page.getByRole("menuitem").first().click(); await wait(400);
  said(await page.locator("[data-pane]").count() === 2, "and the chosen one stands beside");
});
await step("settings", async () => {
  await page.keyboard.press("Meta+,"); await wait(500);
  await take("settings");
  const title = () => page.locator(".r2-title > div").innerText();
  const seen = [];
  for (const name of ["Project", "Workspace", "You"]) { await page.locator(".sf-settings label").filter({ hasText: name }).first().click(); await wait(300); seen.push(`${name}: ${await title()}`); }
  said(new Set(seen.map((one) => one.split(": ")[1])).size === 3, "You, Project and Workspace each open a page of their own", seen.join(" | "));
  const gap = await run(() => Math.round(document.querySelector(".r2-main").getBoundingClientRect().left - document.querySelector(".sf-page").getBoundingClientRect().left));
  said(gap <= 48, "the page stands beside its list", `${gap} px`);
  await run(() => globalThis.settings.put((s) => ({ set: { ...s.set, persona: "reviewer" } })));
  await page.keyboard.press("Meta+,"); await wait(300);
  await run(() => { document.activeElement?.blur(); });
  const had = await run(() => new Set(Object.keys(globalThis.whole.get().chats)).size);
  await page.getByRole("button", { name: /^New chat/ }).first().click(); await wait(500);
  const made = await run(() => Object.values(globalThis.whole.get().chats).filter((one) => one.id.includes("new")).at(-1)?.who);
  said(made === "reviewer", "a new chat starts with the persona just set", `${made}, ${had} before`);
});
await step("log", async () => {
  await run(() => globalThis.whole.set({ right: { ...globalThis.whole.get().right, top: "asks" } })); await wait(300);
  await run(() => globalThis.notices.put({ scope: "project" })); await wait(200);
  const card = page.locator('[data-view="asks"] article.n-ask').first();
  await card.locator("[data-no], [data-choices] button, [data-yes]").first().click(); await wait(2600);
  await run(() => globalThis.whole.set({ right: { ...globalThis.whole.get().right, top: "updates" } })); await wait(400);
  const first = await page.locator("[data-answered]").first().innerText();
  said(/You: /.test(first), "the answer is in the Log", first.replaceAll("\n", " | "));
  await take("log");
});
await step("todos", async () => {
  await run(() => globalThis.whole.set({ right: { ...globalThis.whole.get().right, low: "todos" } })); await wait(400);
  const over = await run(() => { const all = [...document.querySelectorAll(".w-todos > *")].map((one) => one.getBoundingClientRect()); return [all.length, all.filter((one, at) => at > 0 && one.top < all[at - 1].bottom - 0.5).length]; });
  said(over[0] > 1 && over[1] === 0, "no todo lies on another", over.join(", "));
  await take("todos");
});
await step("whole name", async () => {
  await run(() => globalThis.whole.set({ right: { ...globalThis.whole.get().right, top: "asks" } })); await wait(300);
  const cut = await run(() => { const all = [...document.querySelectorAll('.w-side [data-part="label"]')]; const at = all.findIndex((one) => one.scrollWidth > one.clientWidth + 2); all[at]?.setAttribute("data-r1", ""); return at; });
  if (cut < 0) return said(false, "no name is cut");
  await page.locator("[data-r1]").hover(); await wait(1200);
  await take("whole-name");
});
said(errors.length === 0, "no errors", errors.join(" | ").slice(0, 500));
console.log(`${bad} not as it should be`);
await browser.close();
process.exit(bad ? 1 : 0);
