// PROTOTYPE (#10909), throwaway: never merged. "Never looser than today's app" (180), points 1 to 8, by real presses.
import { open } from "./look.mjs";
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 400)); };
const { browser, page, errors } = await open({ query: `?bar=off&waiting=0&theme=${process.argv[2] ?? "dark"}`, width: 1440, height: 900, scale: 1 });
page.setDefaultTimeout(5000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const front = await run(() => { const s = window.whole.get(); return s.tabs.find((one) => one.id === s.front[`${s.project}/${s.ws[s.project]}`]).focus; });
const card = page.locator('[data-view="asks"] article[data-ask]').first();
const only = async (kind, more = {}, ended = []) => { await page.mouse.move(700, 880); await run(([id, kind, more, ended]) => { const { put, add, make } = window.notices; put({ asks: [], works: {}, writing: {}, opened: {}, seen: {}, ended: ended.map((command) => ({ ask: { ...make("permission", id), command, short: `Run ${command}` }, says: "Allowed once", how: "answered", at: Date.now() - 60_000 })) }); add({ ...make(kind, id), ...more }); }, [front, kind, more, ended]); await wait(400); const show = page.locator("[data-view=asks]").getByRole("button", { name: /\d+ new/ }); if (await show.count()) { await show.first().click(); await page.mouse.move(700, 880); await wait(400); } if (!(await card.count())) { const row = page.locator("[data-view=asks] .n-row").first(); if (await row.count()) { await row.click(); await page.mouse.move(700, 880); await wait(300); } } };
const says = () => card.locator("button").allInnerTexts();
// 1
await only("permission"); check("1 a command has no Always, and only this chat", !(await says()).some((one) => /Always/.test(one)), await says());
await wait(1700); await card.getByRole("button", { name: "Allow for…" }).click(); await wait(250);
const menu = await page.getByRole("menuitem").allInnerTexts(); check("1 its menu ends with this chat", menu.length === 1 && /this chat/i.test(menu[0]), menu); await page.keyboard.press("Escape");
// 2
const long = `node tools/report.mjs ${"--with-a-long-flag ".repeat(7)}`; await only("permission", { command: long, short: "Run node" });
check("2 the side menu waits with the yes", await card.getByRole("button", { name: "Allow for…" }).getAttribute("aria-disabled") === "true" || await card.getByRole("button", { name: "Allow for…" }).isDisabled(), await says());
// 3
await only("permission", { command: "npm run deploy", short: "Run npm run deploy" }, ["npm run test", "npm run test", "npm run test"]); check("3 a test allowed three times offers nothing on a deploy", await card.locator(".one-often").count() === 0);
await only("permission", { command: "npm run test", short: "Run npm run test" }, ["npm run test", "npm run test", "npm run test"]); check("3 and does on the same command", await card.locator(".one-often").count() === 1);
// 4, 5: every class asks a second time, offers no rule, and its first press lets nothing run.
for (const [name, kind, more] of [["a delete", "permission", "rm -rf ~/work"], ["a delete in a chain", "permission", "npm test && rm build.log"], ["a branch deleted", "permission", "git branch -D old"], ["a protected push", "permission", "git push origin main"], ["a production host", "permission", "curl https://api.prod.example.com/x"], ["production, reached", "reach", null], ["a login", "login", null]]) {
  await only(kind, more ? { command: more, short: `Run ${more}` } : kind === "reach" ? { q: "Reach `db.production.example.com`?", short: "Reach db.production.example.com" } : {});
  const rule = (await says()).some((one) => /Allow for|Always/.test(one)); await wait(1800);
  await card.locator("[data-yes]").first().click(); await wait(400);
  const now = await run(() => ({ ended: window.notices.q().ended.length, asks: document.querySelector('[data-view="asks"] .n-again')?.textContent ?? "", on: document.activeElement?.textContent }));
  check(`4 ${name} asks a second time and offers no rule`, !rule && now.ended === 0 && now.asks.endsWith("?") | /no undo/.test(now.asks) && now.on === "Cancel", { rule, ...now });
}
await only("permission", { command: "npm run build", short: "Run npm run build" }); await wait(1800); await card.locator("[data-yes]").first().click(); await wait(500); check("4 a harmless one takes one press", await run(() => window.notices.q().ended.length === 1));
await only("permission", { command: "echo a > ~/notes.txt", short: "Run echo a" }); check("4 a write outside is warned about, and takes one press as today", /outside|notes/.test(await card.innerText()), await card.innerText()); await wait(1800); await card.locator("[data-yes]").first().click(); await wait(500); check("4 and it does", await run(() => window.notices.q().ended.length === 1));
await only("run"); await wait(1800); await card.locator("[data-reads]").first().click(); await page.mouse.move(700, 880); await wait(2000); await card.locator("[data-yes]").first().scrollIntoViewIfNeeded(); await wait(2200); await card.locator("[data-yes]").first().click(); await wait(400); check("5 a key asks again, also after reading", await run(() => window.notices.q().ended.length === 0 && /API_KEY/.test(document.querySelector('[data-view="asks"] .n-again')?.textContent ?? "")), await card.innerText());
// 6
await run(() => window.notices.put({ asks: [] })); await page.keyboard.press("Meta+n"); await wait(500);
if (!(await page.getByRole("dialog").count())) { await page.getByRole("button", { name: /^(New chat|Start a chat)/ }).first().click(); await wait(500); const item = page.getByRole("menuitem", { name: /Start a chat|New chat/ }); if (await item.count()) { await item.first().click(); await wait(400); } }
const box = page.getByRole("dialog"); await box.getByRole("button", { name: /^More/ }).click(); await wait(300);
const tick = box.getByRole("checkbox", { name: /without the sandbox/ }); await box.getByText("Start without the sandbox", { exact: true }).first().click(); await box.getByRole("radio", { name: /runner-1/ }).check({ force: true }); await wait(250);
check("6 on a runner the sandbox stays on, and it says why", await tick.isDisabled() && /always runs in the sandbox/.test(await box.innerText()) && !/Start without the sandbox/.test(await box.locator("footer").innerText())); await page.keyboard.press("Escape"); await wait(400);
// 7, 8
await page.locator(".w-stop-all").click(); await wait(900); const dialog = page.getByRole("dialog");
check("8 the question holds Stop everything", await dialog.getByRole("button", { name: "Stop everything" }).count() === 1); await wait(900); await dialog.getByRole("button", { name: "Stop everything" }).click(); await wait(400);
const live = () => run(() => Object.values(window.whole.get().chats).filter((one) => one.state === "working").length), many = () => run(() => Object.keys(window.whole.get().chats).length);
check("8 it stops all, everywhere, with no other question", await live() === 0 && await page.getByRole("dialog").count() === 0, await live());
const had = await many(); await page.keyboard.press("Meta+t"); await wait(300); await page.locator(".w-pane[data-front] .xterm-helper-textarea").first().focus().catch(() => {}); await page.keyboard.type("go on"); await page.keyboard.press("Enter"); await wait(900);
check("7 while stopped no chat starts or works by words", await live() === 0, { live: await live(), had, now: await many() });
await run(() => { const s = window.whole.get(), id = Object.keys(s.chats)[0]; window.whole.set({ rest: { ...s.rest, [id]: "hibernated" } }); }); await wait(400);
for (const name of [/^Wake/, /^Resume/, /^Reopen/]) { const all = page.getByRole("button", { name }); if (await all.count()) { await all.first().click(); await wait(2600); } } check("7 nor by Wake, Resume or Reopen", await live() === 0, await live());
await page.getByRole("button", { name: /Let chats start/ }).first().click(); await wait(700); check("7 letting chats start starts none", await live() === 0 && await run(() => window.whole.get().stopped === null), await live());
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
