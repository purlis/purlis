// PROTOTYPE (#10909), throwaway: never merged. The seven MUSTs of attacks 23 and 26. `node one/seven.mjs [dark|light] [width]`, pictures in
// shots/seven. The judge's own cases are one/judge.mjs.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440); mkdirSync("shots/seven", { recursive: true });
const { browser, page, errors } = await open({ query: `?bar=off&waiting=0&theme=${theme}`, width, height: width < 1200 ? 700 : 900 }); page.setDefaultTimeout(6000);
let bad = 0; const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 500)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/seven/${theme}-${width}-${name}.png` });
const part = async (name, act) => { try { await act(); } catch (error) { check(`${name}: could be pressed`, false, String(error).split("\n")[0]); await shot(`broke-${name.replace(/\W+/g, "-")}`); } };
const LIST = '[data-view="asks"]', fresh = async () => { await page.mouse.move(width / 2, 690); await run(() => document.querySelector(".w-pane[data-front] textarea, .w-pane[data-front] [tabindex]")?.focus()); await wait(1150); await run(() => window.notices.put({ asks: [], ended: [], ranOut: [], works: {}, troubles: {}, stops: {}, shows: null, turned: {}, opened: {}, seen: {} })); await wait(150); };
const front = await run(() => document.querySelector(".w-pane[data-front]").dataset.pane);
const command = async (line) => { await fresh(); await run(([line, id]) => window.notices.add({ ...window.notices.make("permission", id), command: line, short: `Run ${line}` }), [line, front]); await wait(1950); return page.locator(`${LIST} article[data-ask]`).first(); };
const press = async (on) => { await on.scrollIntoViewIfNeeded(); await wait(100); await on.click(); };
const ended = () => run(() => window.notices.q().ended.map((one) => `${one.how}: ${one.says}`));
await part("the judge", async () => {
  for (const [line, twice] of [["bash -c 'rm -rf src'", true], ["git push origin HEAD:refs/heads/main", true], ["env FOO=1 rm -rf data", true], ["cat config/production.json", false], ["git commit -m \"Never rm the key\"", false]]) {
    const card = await command(line), says = await card.innerText(); await press(card.locator("[data-yes]").first()); await wait(500);
    const got = await ended(); check(`${line}: ${twice ? "asks twice, warns and has no rule" : "one press, no warning"}`, twice ? got.length === 0 && /deletes|protected/.test(says) && !/Allow for/.test(says) : got.length === 1 && !/deletes|production,/.test(says), { got, says });
    if (line.startsWith("bash")) await shot("1-twice");
  }
});
await part("another project", async () => {
  await fresh(); const other = await run(() => Object.values(window.whole.get().chats).find((one) => one.project === 1).id), hops = await run(() => window.notices.q().hops);
  await run((id) => window.notices.add({ ...window.notices.make("reach", id, 1), until: Date.now() + 9000 }), other); await wait(1200);
  const now = await run(() => ({ hand: document.querySelector(".w-hand")?.innerText.trim(), name: document.querySelector(".w-hand")?.ariaLabel ?? document.querySelector(".w-hand button")?.ariaLabel, hops: window.notices.q().hops, foot: document.querySelector('[data-view="asks"]')?.innerText, said: window.notices.q().said }));
  check("an ask that runs out elsewhere: the hand counts it and hops, its line has the time, a voice hears it", now.hand === "1" && now.hops > hops && /s left/.test(now.foot) && /1 in /.test(now.foot) && / in /.test(now.said), now); await shot("2-away");
  await wait(9000); const over = await run(() => document.querySelector('[data-view="asks"]').innerText); check("and when it is over one line stays", /ran out/i.test(over) && /told no/.test(over), over); await shot("2-over");
});
await part("stopped", async () => {
  await fresh(); await run((id) => { window.notices.add(window.notices.make("permission", id)); window.whole.set({ stopped: Date.now(), stoppedHere: null, stoppedWs: null }); }, front); await wait(1950);
  const card = page.locator(`${LIST} article[data-ask]`).first(); await card.locator("[data-yes]").first().click(); await wait(400);
  check("while stopped a yes does not count, and says why", (await ended()).length === 0 && /Chats are stopped/.test(await run(() => document.querySelector(".n-told")?.textContent ?? "")), await ended()); await shot("3-stopped"); await wait(2700);
  await card.locator("[data-yes]").first().focus(); await page.keyboard.press("Enter"); await wait(300); check("nor by key", (await ended()).length === 0, await ended());
  await card.locator("[data-no]").first().click(); await wait(500); check("No does", (await ended()).some((one) => /Denied|Not/.test(one)), await ended()); await run(() => window.whole.set({ stopped: null })); await wait(300);
});
await part("the forge's no", async () => {
  await fresh(); await run((id) => window.notices.add({ ...window.notices.make("permission", id), refuses: "The forge refused it: `main` is protected" }), front); await wait(1950);
  const card = page.locator(`${LIST} article[data-ask]`).first(); await press(card.locator("[data-yes]").first()); await wait(1300); const at = await card.locator("[data-yes]").first().boundingBox(); await page.mouse.click(at.x + 12, at.y + 10); await wait(80);
  const over = await run(() => { const note = document.querySelector(".n-told"), a = note?.getBoundingClientRect(); return { says: note?.textContent, on: [...document.querySelectorAll('[data-view="asks"] :is(.n-trouble, .n-why, h3, .n-what, button)')].filter((one) => { const b = one.getBoundingClientRect(); return !one.closest(".n-asker") && a && a.width && a.bottom > b.top + 2 && a.top < b.bottom - 2 && a.right > b.left && a.left < b.right; }).map((one) => one.textContent) }; });
  check("a note never stands over the forge's no", !!over.says && over.on.length === 0 && /refused it/.test(await card.innerText()), over); await shot("4-forge");
});
await part("closing a tab", async () => {
  await fresh(); const now = () => run(() => document.querySelector(".w-tab[data-on]")?.dataset.tab ?? document.querySelector(".w-tab[data-on]")?.innerText), pane = () => run(() => document.querySelector(".w-pane[data-front]").dataset.pane);
  const was = await now(), id = await pane(); await page.locator(".w-pane[data-front]").locator("button").filter({ hasText: /^3 files$/ }).first().click(); await wait(600); check("a change opened", (await pane()) !== id, await pane());
  await page.locator("button[aria-label^=Close]:visible").evaluateAll((all) => all.filter((one) => one.getBoundingClientRect().top < 100).sort((a, b) => b.getBoundingClientRect().left - a.getBoundingClientRect().left)[0].getBoundingClientRect().toJSON()).then((at) => page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)); await wait(900); const key = await run(() => document.activeElement?.closest("[data-pane]")?.dataset.pane);
  check("closing it goes back where one came from, the keyboard too", (await now()) === was && (await pane()) === id && key === id, { was, now: await now(), key }); await shot("5-back");
});
await part("a receipt", async () => {
  await fresh(); await run((id) => { window.notices.add(window.notices.make("small", id)); window.notices.add(window.notices.make("question", id)); }, front); await page.mouse.move(700, 880); await wait(1950);
  const list = () => page.locator(LIST).innerText();
  for (const [kind, to] of [["small", "fix-login"], ["owners", "new-owners"]]) {
    await fresh(); await run(([kind, id]) => window.notices.add(window.notices.make(kind, id)), [kind, front]); await wait(1950);
    await page.locator(`${LIST} article[data-ask]`).first().getByRole("button", { name: "View changes" }).click(); await wait(900); await run(() => { const box = document.querySelector(".n-view-scroll"); if (box) box.scrollTop = 1e6; }); await wait(2300);
    const yes = page.locator(".n-view [data-yes], [data-view=asks] article [data-yes]").first(); await yes.click(); await wait(600); if (!(await ended()).length) { await page.mouse.move(700, 880); await wait(1900); if (await yes.count()) await yes.click(); } await page.mouse.move(700, 880); await wait(1800);
    check(`a push to ${to} leaves its receipt, with no dialog`, (await list()).includes(`Pushed 1 file to ${to}`) && await page.locator('[role="dialog"]').count() === 0, { list: await list(), ended: await ended() });
  } await shot("6-receipt");
});
await part("the four of 189", async () => {
  await fresh(); await run((id) => { const { make, add } = window.notices; add({ ...make("permission", id), id: "late", until: Date.now() + 2500 }); add({ ...make("reach", id), id: "held", until: Date.now() + 2500 }); }, front); await wait(3400);
  const late = page.locator(`${LIST} [data-ask="late"]`), list = await page.locator(LIST).innerText(); check("a permission out of time stays, a held connection ends", /Timed out\. Answer, and the chat is told to try again/.test(await late.innerText()) && /Ran out\. The chat was told no/.test(list) && await page.locator(`${LIST} [data-ask="held"]`).count() === 0, list); await shot("8-late");
  await wait(1600); await press(late.locator("[data-yes]").first()); await wait(500); check("its yes still counts, and says what the chat is told", (await ended()).some((one) => /Allowed once\. The chat was told to try again/.test(one)), await ended());
  await fresh(); await run((id) => { const { make, add, put } = window.notices, other = Object.values(window.whole.get().chats).find((one) => one.project === 0 && one.ws === window.whole.get().chats[id].ws && !document.querySelector(`[data-pane="${one.id}"]`)).id; add({ ...make("question", id), id: "mine" }); for (const n of [1, 2, 3]) add({ ...make("question", other), id: `ws-${n}` }); put({ scope: "chat" }); }, front); await wait(500);
  const walk = async () => { await page.keyboard.press("Meta+Shift+i"); await wait(350); return run(() => ({ scope: window.notices.q().scope, on: document.activeElement?.dataset.ask ?? document.activeElement?.innerText })); };
  const steps = [await walk(), await walk(), await walk()]; check("⌘⇧I stays in the chosen view, then the line at its end, then back", steps[0].on === "mine" && /^3 waiting in this workspace/.test(steps[1].on) && steps.every((one) => one.scope === "chat") && steps[2].on !== "mine", steps); await shot("8-walk");
  await page.locator(".w-hand").click(); await wait(400); check("the hand opens the narrowest view that holds all it counted", await run(() => window.notices.q().scope) === "workspace", await run(() => window.notices.q().scope));
  await fresh(); await run((id) => { const { make, add, put } = window.notices; put({ scope: "workspace" }); add({ ...make("permission", id), id: "a", since: Date.now() - 9000 }); add({ ...make("question", id), id: "c", since: Date.now() - 1000 }); add({ ...make("permission", id), id: "b", since: Date.now() - 5000, command: "rm -rf build", short: "Run rm -rf build" }); }, front); await wait(2100);
  await page.locator(`${LIST} [data-ask="a"]`).locator("[data-yes]").first().focus(); await wait(200); await page.keyboard.press("Enter"); await wait(900); const on = await run(() => document.activeElement?.dataset.ask); check("after an answer the keyboard passes over what asks twice", on === "c", { on, ended: await ended() });
});
await part("All files", async () => {
  await run(() => window.whole.set((s) => ({ branch: "a-branch-with-a-very-long-name-indeed-longer-than-its-side", left: { ...s.left, top: "explorer" }, shut: { ...s.shut, left: false } }))); await wait(500); await shot("7-all-files");
  const broke = await run(() => [...document.querySelectorAll(".w-window button, .w-window [role=tab]")].filter((one) => one.checkVisibility() && one.offsetWidth > 24 && !one.closest(".n-row, .w-row, [data-row], .w-tab, .n-chat, .w-strip")).flatMap((one) => [one, ...one.querySelectorAll("span, b")].flatMap((two) => [...two.childNodes].filter((three) => three.nodeType === 3 && three.nodeValue.trim().length > 1))).filter((text) => { const at = document.createRange(); at.selectNodeContents(text); return new Set([...at.getClientRects()].map((r) => Math.round(r.top / 6))).size > 1; }).map((text) => text.nodeValue)); check("no button's words break onto two lines", broke.length === 0, broke);
});
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
