// PROTOTYPE (#10909), throwaway. Attack 3's list again, with no pointer: `node prototype/one/round5.mjs`.
// Pictures in shots/r5-*.png.
import { open } from "./look.mjs";
let bad = 0;
const said = (good, what, more = "") => { if (!good) bad += 1; console.log(`${good ? "ok  " : "BAD "} ${what}${more === "" ? "" : `: ${more}`}`); };
const shots = new URL("../shots/", import.meta.url).pathname;
const { browser, page, errors } = await open({ query: "?bar=off" });
const wait = (ms) => page.waitForTimeout(ms);
const run = (f, arg) => page.evaluate(f, arg);
const key = async (...all) => { for (const one of all) { await page.keyboard.press(one); await wait(60); } await wait(350); };
const step = async (name, act) => { try { await act(); } catch (error) { said(false, `${name} could not be done`, String(error.message).split("\n")[0]); } };
/** Where the keyboard is, in words. */
const at = () => run(() => {
  const on = document.activeElement;
  if (!on || on === document.body) return "nothing";
  const pane = on.closest("[data-pane]")?.dataset.pane;
  if (on.closest(".n-term")) return `terminal ${whole.get().chats[pane].name}`;
  if (on.matches("[data-ask]")) return `ask ${on.dataset.ask}`;
  if (on.closest(".w-answers")) return `ANSWER ${on.textContent}`;
  const view = on.closest(".w-view")?.dataset.view;
  return `${view ? `${view}: ` : ""}${on.getAttribute("role") ?? on.tagName.toLowerCase()} ${(on.getAttribute("aria-label") ?? on.textContent ?? "").slice(0, 40)}`;
});
const front = () => run(() => { const s = whole.get(); const id = document.querySelector(".w-pane[data-front]")?.dataset.pane; return s.chats[id]?.name; });
const terminal = async () => { await page.locator(".w-pane[data-front] .n-term textarea").focus(); await wait(80); };

await step("F6", async () => {
  await terminal();
  const seen = [await at()];
  await key("F6"); said((await at()) === seen[0], "F6 belongs to the program in the terminal");
  for (let n = 0; n < 16; n++) { await key("Control+Tab"); const now = await at(); if (now === seen[0]) break; seen.push(now); }
  const panes = await run(() => document.querySelectorAll(".w-pane").length);
  said(new Set(seen.filter((one) => one.startsWith("terminal"))).size === panes, `⌃Tab goes to all ${panes} panes and back`, seen.join(" > "));
  said(seen.some((one) => one.startsWith("ask ")) && !seen.some((one) => one.startsWith("ANSWER")) && !seen.includes("nothing"), "and to the ask itself, never to an answer");
});
await step("F6, Enter", async () => {
  await run(() => { notices.put({ asks: [{ ...notices.make("permission", notices.HIDDEN) }], ended: [], scope: "project" }); });
  await terminal();
  for (let n = 0; n < 16 && !(await at()).startsWith("ask "); n++) await key("F6");
  await wait(1700); await key("Enter");
  said(await run(() => notices.q().ended.length === 0 && notices.q().asks.length === 1), "Enter there answers nothing", await at());
});
await step("palette", async () => {
  await terminal(); await key("Meta+k"); await page.keyboard.type("Audit every"); await key("Enter");
  await wait(300);
  said((await at()) === `terminal ${await front()}` && /Audit/.test(await front()), "⌘K brings a chat and the keyboard into it", await at());
  await key("Meta+k"); await page.keyboard.type("Retire the old"); await key("Enter"); await wait(300);
  said((await at()) === `terminal ${await front()}` && /Retire/.test(await front()), "also one that was not open", await at());
  await key("Meta+k"); await page.keyboard.type("Go to docs-site"); await key("Enter"); await wait(300);
  said((await at()).startsWith("terminal") || /Start a chat/.test(await at()), "and after another workspace", await at());
  await key("Meta+1"); said((await run(() => whole.get().ws[0])) === "checkout-flow", "⌘1 goes to the first workspace", await at());
});
await step("terminal's own", async () => {
  await terminal();
  await key("Control+k"); said(!(await run(() => whole.get().palette)), "⌃K stays the terminal's");
  const low = await run(() => JSON.stringify(whole.get().byHand)); await key("Control+j");
  said(low === await run(() => JSON.stringify(whole.get().byHand)), "⌃J stays the terminal's");
});
await step("tabs and panes", async () => {
  const one = await front(); await key("Meta+Shift+]"); const two = await front();
  said(one !== two && (await at()).startsWith("terminal"), "⌘⇧] is the next tab", `${one} > ${two}, ${await at()}`);
  await key("Meta+Shift+["); said(await front() === one, "⌘⇧[ goes back");
  await run(() => { const s = whole.get(); const tab = s.tabs.find((each) => each.tree.kind === "split" && each.project === 0); whole.set({ front: { ...s.front, [`0/${tab.ws}`]: tab.id }, ws: { ...s.ws, 0: tab.ws } }); }); await wait(300); await terminal();
  const was = await at(); await key("Alt+Meta+ArrowLeft"); const now = await at();
  said(was !== now && now.startsWith("terminal"), "⌥⌘ and an arrow go to the pane that way", `${was} > ${now}`);
  await page.screenshot({ path: `${shots}r5-edge.png` });
});
await step("views", async () => {
  await key("Meta+Shift+f"); said(/^search: input/.test(await at()), "⌘⇧F goes into Search", await at());
  await key("Meta+Shift+c"); said(/^chats: row/.test(await at()), "⌘⇧C goes into Chats", await at());
  await terminal(); await key("Control+Shift+g"); said(/^repos/.test(await at()), "⌃⇧G goes into Repos", await at());
  await key("Meta+j"); said((await at()).startsWith("terminal"), "folding it gives the keyboard back to the terminal", await at());
  await key("Meta+j"); said(!(await at()).startsWith("nothing"), "and opening it goes in", await at());
  await key("Meta+b"); said(!(await at()).startsWith("nothing"), "⌘B puts the left side away, and the keyboard is somewhere", await at()); await key("Meta+b");
});
await step("tree", async () => {
  await key("Meta+Shift+c");
  const before = await run(() => { const row = document.querySelector('[data-view="chats"] [role=row][aria-expanded=true]'); row?.focus(); return row?.getAttribute("aria-level"); });
  await key("ArrowRight");
  said(await run((level) => document.activeElement.matches("[role=row]") && Number(document.activeElement.getAttribute("aria-level")) === Number(level) + 1, before), "→ on an open row goes to its first child", await at());
  await key("Enter"); await wait(300); said((await at()) === `terminal ${await front()}`, "Enter on a row brings the keyboard into its chat", await at());
});
await step("walk", async () => {
  await run(() => { const s = whole.get(); const id = document.querySelector(".w-pane[data-front]").dataset.pane; const far = Object.values(s.chats).find((one) => one.project === 0 && one.ws !== s.ws[0]).id; const near = Object.values(s.chats).find((one) => one.project === 0 && one.ws === s.ws[0] && !document.querySelector(`[data-pane="${one.id}"]`)).id;
    notices.put({ asks: [notices.make("permission", id), notices.make("question", near), notices.make("reach", far)].map((one) => ({ ...one, until: undefined })), ended: [], scope: "chat" }); });
  await terminal(); const from = await at(); const seen = [];
  for (let n = 0; n < 5; n++) { await key("Meta+Shift+i"); const now = await at(); seen.push(`${now} (${await run(() => notices.q().scope)})`); if (now === from) break; }
  said(seen.length === 4 && seen.at(-1).startsWith("terminal") && /chat/.test(seen[0]) && /workspace/.test(seen[1]) && /project/.test(seen[2]), "⌘⇧I: this view, the workspace, the project, then back", seen.join(" > "));
  said(/In this (project|workspace)/.test(await run(() => document.querySelector('[role=status].sr-only')?.textContent + notices.q().said)), "and says which");
});
await step("stops", async () => {
  await run(() => { const id = notices.HIDDEN; notices.put({ asks: ["permission", "question", "ci6", "login", "reach"].map((card) => notices.make(card, id)), scope: "project" }); }); await wait(500);
  const stops = await run(() => [...document.querySelectorAll('.w-window :is(button, a, input, textarea, [tabindex])')].filter((one) => one.tabIndex >= 0 && one.getClientRects().length > 0 && !one.closest("[inert]") && !one.disabled).map((one) => `${one.closest(".w-view")?.dataset.view ?? one.closest(".w-pane")?.getAttribute("aria-label")?.slice(0, 12) ?? one.closest("nav, header, footer")?.className ?? ""}/${one.getAttribute("role") ?? one.tagName.toLowerCase()} ${(one.getAttribute("aria-label") ?? one.textContent).slice(0, 18)}`));
  said(stops.length <= 32, `${stops.length} Tab stops with three panes`, stops.join(" | "));
});
await step("words", async () => {
  const words = await run(() => ({ asks: document.querySelector('[data-view="asks"] h2').textContent, panes: [...document.querySelectorAll(".w-pane h2")].map((one) => one.textContent), under: [...document.querySelectorAll('[data-view="chats"] [role=row]')].map((one) => one.textContent).find((one) => /under it/.test(one)) }));
  said(/Asks, \d+ waiting/.test(words.asks) && words.panes.length === 3, "headings", JSON.stringify(words));
  await run(() => { notices.add({ ...notices.make("reach", notices.HIDDEN), until: Date.now() + 60_000 }); }); await wait(1000);
  const heard = await run(() => notices.q().said); said(/asked by .+runs out in \d+ seconds/.test(heard), "a new ask is said with who and its time", heard);
});
await step("Enter twice", async () => {
  await run(() => { window.typed = ""; window.log = []; addEventListener("keydown", (e) => window.log.push(`${e.key} on ${e.target.className || e.target.tagName} ${(e.target.textContent ?? "").slice(0, 12)} ${Math.round(e.timeStamp)}`), true); for (const one of notices.terms.values()) one.onData((data) => { window.typed += data; }); });
  let through = 0;
  for (let n = 0; n < 12; n++) {
    await run((card) => { const id = document.querySelector(".w-pane[data-front]").dataset.pane; notices.put({ asks: [notices.make(card, id)], ended: [], works: {}, scope: "chat" }); window.typed = ""; window.log = []; }, n % 2 ? "permission" : "question"); await wait(400);
    await terminal(); await page.keyboard.type("x"); await key("Meta+Shift+i", "Tab"); await wait(1600);
    await page.keyboard.press("Enter"); await wait([60, 150, 300, 500, 800, 1200][n % 6]); await page.keyboard.press("Enter"); await wait(300);
    if ((await run(() => window.typed)).includes("\r")) { through += 1; console.log("     through", n % 2 ? "permission" : "question", n % 6, await run(() => window.log.join(" | "))); }
  }
  said(through === 0, "Enter twice on an answer sends no line to a chat, 12 times", through);
});
await browser.close();
// Large text: 1440 by 900 at 200 %.
const big = await open({ query: "?bar=off", width: 720, height: 450, scale: 2 });
await big.page.locator(".w-pane[data-front] .n-term textarea").focus().catch(() => undefined);
await big.page.keyboard.press("Meta+Shift+i"); await big.page.waitForTimeout(700);
const seen = await big.page.evaluate(() => { const ask = document.activeElement.closest("[data-ask]"), list = ask?.closest(".n-asks"); return { sides: document.querySelectorAll(".w-side").length, top: ask && list ? Math.round(ask.getBoundingClientRect().top - list.getBoundingClientRect().top) : null, term: Math.round(document.querySelector(".w-pane")?.getBoundingClientRect().width ?? 0) }; });
said(seen.sides === 1 && seen.top !== null && seen.top >= -2, "at 200 % one side column, and the ask from its first line", JSON.stringify(seen));
await big.page.screenshot({ path: `${shots}r5-200.png` });
await big.browser.close();
const forced = await open({ query: "?bar=off&theme=light", forced: true });
await forced.page.waitForTimeout(400); await forced.page.screenshot({ path: `${shots}r5-forced.png` });
const lines = await forced.page.evaluate(() => [".w-ws[aria-current]", '[role="tab"][aria-selected="true"]', '.w-pick[aria-pressed="true"]'].map((css) => { const one = document.querySelector(css); return one ? `${css} ${css.includes("tab") && /underline/.test(getComputedStyle(one.querySelector(".w-tab-name") ?? one).textDecorationLine + [...one.querySelectorAll("*")].map((two) => getComputedStyle(two).textDecorationLine).join()) ? "solid 2px, its name underlined" : `${getComputedStyle(one).outlineStyle} ${getComputedStyle(one).outlineWidth}`}` : `${css} none there`; }));
said(lines.every((one) => /solid [23]px/.test(one)), "with the system's colours what is current has an outline", lines.join(", "));
await forced.browser.close();
said(errors.length === 0, "no errors", errors.slice(0, 2).join(" | "));
console.log(`${bad} not as it should be`);
process.exitCode = bad ? 1 : 0;
