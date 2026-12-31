// PROTOTYPE (#10909), throwaway: never merged. Attack 11 (146): what the window says about places one is not in, by real presses.
// `node one/eleven.mjs [theme] [width height]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440), height = Number(process.argv[4] ?? 900);
const { browser, page, errors } = await open({ query: `?theme=${theme}`, width, height, scale: 2 });
page.setDefaultTimeout(12000);
mkdirSync("shots/eleven", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : String(more).slice(0, 300)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const shot = (name) => page.screenshot({ path: `shots/eleven/${name}-${theme}-${width}.png` });
const tried = async (says) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: says, exact: true }).click(); await wait(900); };
const part = async (name, act) => { try { await act(); } catch (error) { check(name, false, error.message.split("\n").slice(0, 3).join(" ")); await shot(`fault-${name.slice(0, 2)}`); await run(() => window.whole.set({ dialog: null, allWs: false, palette: false })); } };
const root = () => run(() => Object.values(window.whole.get().chats).find((one) => one.project === 0 && /basket survive/.test(one.name)).id);
const keysAt = () => run(() => { const on = document.activeElement; return on?.closest(".w-pane[data-front]") ? "prompt" : on?.closest(".w-start") ? "start" : `${on?.tagName}.${on?.className}`; });
await wait(1200);

await part("M1 end stops all", async () => {
  await tried("Stop a tree in three workspaces"); await page.keyboard.press("Escape"); await wait(300);
  const id = await root();
  await run((id) => window.whole.set({ dialog: { is: "end", id } }), id); await wait(300);
  await page.getByRole("radio", { name: /Stop them/ }).check({ force: true });
  const says = await run(() => { const box = document.querySelector('[role="alertdialog"]'); return { rows: box.querySelectorAll(".dg-places li").length, count: box.querySelector(".dg-theirs").textContent.match(/^\d+/)?.[0], heads: [...box.querySelectorAll("h3")].map((one) => one.textContent), on: /goes on|work on/.test(box.textContent) }; });
  await shot("m1-end");
  await wait(1700); await page.getByRole("button", { name: "End now" }).click(); await wait(500);
  const left = await run((id) => { const s = window.whole.get(), under = (at) => Object.values(s.chats).filter((one) => one.from === at).flatMap((one) => [one, ...under(one.id)]); return under(id).filter((one) => ["working", "needs", "stuck", "waiting"].includes(one.state)).map((one) => `${one.name}/${one.ws}/${one.state}`); }, id);
  check("M1 one list by workspace, one count, and none works on", String(says.rows) === says.count && says.heads.length === 3 && !says.on && left.length === 0, JSON.stringify({ says, left }));
  await run(() => location.reload()); await wait(1500);
});
await part("M2 the icon", async () => {
  const icon = page.locator(".w-project-now").first();
  const closed = await run(() => { const one = document.querySelector(".w-project-now"), hand = one.querySelector(".w-elsewhere"); return { hand: !!hand, number: /\d/.test(one.textContent), says: one.ariaLabel, own: hand && getComputedStyle(hand).backgroundColor !== getComputedStyle(one.querySelector(".w-own")).backgroundColor }; });
  check("M2 closed: a hand without a number, in another colour", closed.hand && !closed.number && closed.own, JSON.stringify(closed));
  await shot("m2-closed"); await icon.click(); await wait(500);
  check("M2 open: each its own number, no small square", await run(() => document.querySelectorAll(".w-elsewhere").length === 0 && document.querySelectorAll(".w-project-now > b").length > 1));
  await shot("m2-open"); await page.keyboard.press("Escape"); await wait(400);
});
await part("M3 the arrow", async () => {
  await page.locator(".w-ws-all").click(); await wait(300);
  await page.getByRole("button", { name: "Pin checkout-flow", exact: true }).click(); await wait(200);
  await page.locator(".w-all-go", { hasText: "mobile-onboarding" }).click(); await wait(700);
  const all = await run(() => { const one = document.querySelector(".w-ws-all"); return { hand: !!one.querySelector(".calm-shape"), says: one.ariaLabel }; });
  check("M3 the arrow has the hand and says it", all.hand && /wait.* in checkout-flow/.test(all.says), JSON.stringify(all));
  check("S5 after a choice in the list the keyboard is in the prompt", (await keysAt()) === "prompt", await keysAt());
  await shot("m3-arrow");
});
await part("M5 the place of an ask", async () => {
  await page.locator(".w-hand").first().click(); await wait(600);
  await page.getByRole("radio", { name: "Project" }).or(page.getByRole("button", { name: "Project", exact: true })).first().click({ force: true }).catch(() => run(() => window.notices.put({ scope: "project" }))); await wait(500);
  const miss = await run(() => { const s = window.whole.get(), all = window.notices.q().asks, here = s.ws[0]; return [...document.querySelectorAll('[data-view="asks"] [data-ask]')].filter((one) => { const ask = all.find((two) => two.id === one.dataset.ask), chat = ask && s.chats[ask.chat]; return chat && chat.ws !== here && !one.textContent.includes(`in ${chat.ws}`); }).map((one) => one.textContent.slice(0, 60)); });
  check("M5 each card and row of another workspace says which", miss.length === 0 && await run(() => document.querySelectorAll('[data-view="asks"] [data-ask]').length > 2), miss.join(" | "));
  await shot("m5-place");
  await run(() => window.notices.put({ scope: "chat" })); await wait(400);
  check("S9 an empty list says what it looked at", await run(() => !/Nothing here needs you/.test(document.querySelector('[data-view="asks"]').textContent)));
});
await part("M4 what was done", async () => {
  await run(() => location.reload()); await wait(1500);
  for (const [row, words] of [[68, "design-kit is removed from checkout-flow. Nothing is deleted"], [139, "Basket report is unpinned from checkout-flow. Pin it again on its own page"], [57, "Purlis could not open that link: storefront/releases"]]) {
    await tried("Every modal");
    await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === String(row)).click(), row);
    await page.getByRole("button", { name: "Show it where it belongs" }).click(); await wait(900);
    const is = await run((words) => { const all = [...document.querySelectorAll(".w-result")]; const one = all[0], text = one?.querySelector("span"); if (!one) return { none: true }; const box = text.getBoundingClientRect(), undo = one.querySelector("button")?.getBoundingClientRect(); return { n: all.length, where: one.closest(".w-status") ? "foot" : one.closest(".w-view") ? one.closest(".w-view").dataset.view : "head", whole: text.textContent === words && text.scrollWidth <= text.clientWidth + 1 && text.scrollHeight <= text.clientHeight + 2, undo: !undo || (undo.right <= innerWidth && undo.width > 30), box: box.height }; }, words);
    check(`M4 ${row} is whole, and not in a head`, is.n === 1 && is.where !== "head" && is.whole && is.undo, JSON.stringify(is));
    await shot(`m4-${row}`);
    if (row === 68) { await wait(9000); check("M4 it stays while it can be undone", await run(() => document.querySelector(".w-result") !== null)); }
    if (row === 139) { await wait(9000); check("M4 with no Undo it goes after 8 s", await run(() => document.querySelector(".w-result") === null)); }
  }
  await run(() => { const s = window.whole.get(); window.whole.set({ covered: false, right: { ...s.right, top: "updates" }, shut: { ...s.shut, right: false } }); }); await wait(500);
  check("M4 and then is one line in Log", await run(() => /unpinned from checkout-flow/.test(document.querySelector('[data-view="updates"]').textContent) && /design-kit is removed/.test(document.querySelector('[data-view="updates"]').textContent)));
});
await part("S1 a finish elsewhere", async () => {
  await tried("6. When it ends"); await wait(1800);
  const says = await run(() => document.querySelector('[data-view="updates"]').textContent);
  check("S1 one line in Log names both and the place", (says.match(/Finished in search-rewrite/g) ?? []).length === 1 && /for Make the basket/.test(says), says.slice(0, 200));
  await shot("s1-log");
});
await part("S2 whose files", async () => {
  await tried("3. What a press on it does (A or B, in the bar)"); await wait(1200);
  const is = await run(() => ({ whose: document.querySelector(".w-whose")?.textContent, forWhom: document.querySelector(".w-strip .w-space > .w-for-whom, .w-pane[data-front] :is(.w-for-whom, .w-asked-by)")?.textContent }));
  check("S2 Repos say whose they are", is.whose === "in checkout-flow", JSON.stringify(is));
  check("S3 the asker is in the head", /Make the basket/.test(is.forWhom ?? ""), JSON.stringify(is));
  await shot("s2-whose");
});
await part("S4 the sign and the buttons", async () => {
  await run(() => { const s = window.whole.get(), tab = s.tabs.find((one) => one.project === 0 && one.ws === "checkout-flow" && one.tree.kind === "split"); if (tab) window.whole.set({ front: { ...s.front, "0/checkout-flow": tab.id } }); }); await wait(600);
  const back = page.locator(".w-pane:not([data-front])").first(); await back.hover(); await wait(300);
  const over = await run(() => { const one = document.querySelector(".w-pane:not([data-front]):hover"), ring = one?.querySelector(".w-ring")?.getBoundingClientRect(), acts = one?.querySelector(".w-pane-buttons")?.getBoundingClientRect(); return ring && acts ? { ring: ring.right, acts: acts.left, end: acts.right, box: one.getBoundingClientRect().right } : null; });
  check("S4 the buttons do not cover the sign", over !== null && over.ring <= over.acts + 1 && over.end <= over.box, JSON.stringify(over)); await shot("s4-back");
});
await part("S6 a new workspace", async () => {
  await page.locator(".w-ws-all").click(); await wait(250); await page.getByRole("button", { name: "New workspace…" }).click(); await wait(400);
  await page.keyboard.type("Spring sale"); await page.keyboard.press("Enter"); await wait(900);
  await page.keyboard.press("Escape"); await wait(600);
  const is = await run(() => ({ on: document.querySelector('.w-ws[aria-current="true"]')?.textContent, empty: document.querySelector(".w-start")?.textContent, repos: document.querySelector('[data-view="repos"], [data-view="chats"]')?.textContent.slice(0, 80) }));
  check("S6 one is in it, and it is empty", /spring-sale/i.test(is.on ?? "") && /spring-sale/i.test(is.empty ?? ""), JSON.stringify(is));
  check("S6 the keyboard is on Start a chat", (await keysAt()) === "start", await keysAt()); await shot("s6-new");
  await page.locator(".w-ws-all").click(); await wait(250); check("S6 it is in the list", await run(() => /spring-sale/i.test(document.querySelector(".w-all-rows").textContent)));
  await page.locator(".w-all-go", { hasText: "search-rewrite" }).click(); await wait(500);
});
await part("S7 stop at the foot", async () => {
  await tried("2. In its own workspace"); await wait(300); await page.locator(".w-stop-all").click(); await wait(400);
  const box = await run(() => document.querySelector('[role="dialog"]')?.textContent ?? "");
  check("S7 it asks, and names the one that works for another", /works for a chat in another workspace/.test(box) && /for Make the basket/.test(box), box.slice(0, 200)); await shot("s7-stop");
  await wait(1700); await page.getByRole("dialog").getByRole("button", { name: /^Stop \d+ chats/ }).click(); await wait(400);
  check("S7 and Start again is there", await run(() => /Let chats start/.test(document.querySelector(".w-stop-all").textContent))); await page.locator(".w-stop-all").click(); await wait(300);
});
await part("M6 delete a workspace", async () => {
  await run(() => window.whole.set({ dialog: { is: "modal", row: 67, name: "search-rewrite" } })); await wait(400);
  const first = await run(() => { const box = document.querySelector('[role="alertdialog"]'); return { text: box.textContent, first: box.querySelector("li")?.textContent }; });
  check("M6 who works there is named, one for another first", /cannot be deleted while/.test(first.text) && /for Make the basket/.test(first.first), JSON.stringify(first).slice(0, 260)); await shot("m6-busy");
  await run(() => { for (const one of document.querySelectorAll('[role="alertdialog"] *')) if (one.scrollHeight > one.clientHeight + 2) one.scrollTop = 99999; }); await wait(1900);
  await page.getByRole("button", { name: "Stop them first" }).click(); await wait(600);
  check("M6 then what is in it", await run(() => /Delete workspace search-rewrite\?/.test(document.querySelector('[role="alertdialog"]')?.textContent ?? ""))); await wait(1900);
  await page.getByRole("button", { name: "Delete workspace", exact: true }).click(); await wait(1500);
  const second = await run(() => document.querySelector('[role="alertdialog"]')?.textContent ?? ""); await shot("m6-second");
  check("M6 no command-line words", second !== "" && !/--|Refusing/.test(second), second.slice(0, 200)); await wait(1900);
  await page.getByRole("button", { name: /^Delete it and the work/ }).click(); await wait(1600);
  check("M6 it is gone from the bar", await run(() => !/search-rewrite/.test(document.querySelector(".w-workspaces").textContent) && window.whole.get().dialog === null));
});
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
