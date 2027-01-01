// PROTOTYPE (#10909), throwaway: never merged. "No warning gets lost": every fact of a loss is drawn in the real question, a fact that
// could not be read is said, and "nothing is lost" comes only from a whole and empty reading. `node one/warnings.mjs [theme]`
const { open } = await import(process.env.LOOK ?? "./look.mjs");
const theme = process.argv[2] ?? "dark", shots = process.env.TMPDIR;
let bad = 0;
const ok = (is, says, more = "") => { if (!is) bad += 1; console.log(`${is ? "ok " : "BAD"} ${says}`, is ? "" : JSON.stringify(more).slice(0, 420)); };
const start = async (query = "") => { const it = await open({ query: `?bar=off&theme=${theme}${query}`, width: 1440, height: 900 }); await it.page.waitForTimeout(900); const run = (act, arg) => it.page.evaluate(act, arg), wait = (ms) => it.page.waitForTimeout(ms);
  const dialog = async () => run(() => document.querySelector('[role="alertdialog"], [role="dialog"]')?.innerText.replace(/\s+/g, " ") ?? "");
  const modal = async (row, name) => { await run(([row, name]) => window.whole.set({ dialog: { is: "modal", row, name } }), [row, name]); await wait(450); return dialog(); };
  const shut = async () => { await run(() => window.whole.set({ dialog: null })); await wait(250); };
  return { ...it, run, wait, dialog, modal, shut }; };
const FACTS = [/not committed/, /2 paths git ignores/, /\.env\.local/, /1 repo inside it, with all history, goes too/, /2 commits on no branch are lost/, /What git keeps for this folder alone/, /A rebase that stopped half way/];
const branch = "basket-survives-a-reload";

const all = await start("&holds=everything");
let says = await all.modal(71, branch);
ok(FACTS.every((one) => one.test(says)), "1 Discard names every fact", { lacks: FACTS.filter((one) => !one.test(says)).map(String), says });
ok(!/nothing in it is lost/i.test(says), "1 and does not say that nothing is lost");
await all.page.screenshot({ path: `${shots}/warn-discard-${theme}.png` });
await all.run(() => window.whole.set({ holds: "unread" })); await all.shut(); says = await all.modal(71, branch);
ok(/could not read which files git ignores there and what git keeps/.test(says) && !/nothing in it is lost/i.test(says), "1 what could not be read is said", says);
await all.run(() => window.whole.set({ holds: "nothing" })); await all.shut(); says = await all.modal(71, "date-picker-trial");
ok(/Nothing in it is lost\./.test(says), "1 nothing is lost only from an empty, whole reading", says);
await all.run(() => window.whole.set({ holds: "sample" })); await all.shut();

says = await all.modal(73, branch);
ok(/at [0-9a-f]{7}\b/.test(says) && /Closes #12/.test(says), "6 Push names the commit and the issue it closes", says); await all.shut();
says = await all.modal(74, branch);
ok(/[0-9a-f]{40}/.test(says) && /no other commit/.test(says) && /Squash/.test(says), "6 Land names the whole commit, and can squash", says); await all.shut();
says = await all.modal(66, "checkout-flow");
ok(/Everyone\. That repo is public/.test(says), "6 Publish says who can read it", says); await all.shut();
await all.run(() => window.whole.set({ holds: "unread" })); says = await all.modal(66, "checkout-flow");
ok(/could not read who can/.test(says), "6 and that purlis does not know", says); await all.shut();
await all.run(() => window.whole.set({ holds: "sample" }));
says = await all.modal(55, branch);
ok(/purlis changes none of them/.test(says) && !/are lost/.test(says), "55 an undone turn says the refusal", says); await all.shut();

// 7. Deleting a branch goes only where nothing of it is lost.
const hidden = () => all.run(() => window.whole.get().hidden.length);
const before = await hidden(); await all.run((name) => window.ways.way.go(72, { name }), "parcel-map-flicker"); await all.wait(300);
ok(await hidden() === before, "7 a branch with commits of its own is not deleted"); await all.run((name) => window.ways.way.go(72, { name }), "date-picker-trial"); await all.wait(300);
ok(await hidden() === before + 1, "7 one whose commits are held elsewhere is");

// 4. A chat with a theme draft ends, or closes, only after Keep or Revert.
const id = await all.run(() => window.whole.get().order.find((one) => window.whole.get().chats[one].state === "working"));
await all.run((id) => { window.whole.set({ themes: { [id]: "Warm paper" } }); window.whole.ask({ is: "end", id }); }, id); await all.wait(1900);
await all.page.screenshot({ path: `${shots}/warn-theme-${theme}.png` });
await all.page.getByRole("button", { name: "Save a record, then end" }).click({ force: true }); await all.wait(300);
ok(await all.run((id) => window.whole.get().order.includes(id), id), "4 a chat does not end while its theme is unanswered");
await all.page.getByRole("radio", { name: "Keep it" }).click({ force: true }); await all.wait(300); await all.page.getByRole("button", { name: "Save a record, then end" }).click(); await all.wait(400);
ok(await all.run((id) => !window.whole.get().order.includes(id) && window.whole.get().themes[id] === undefined, id), "4 and ends once it is answered");

// 5. A workspace the person made: what is at risk by repo, what could not be read, and a second step.
const ws = await all.run(() => { const s = window.whole.get(), ws = s.ws[s.project], chats = Object.fromEntries(Object.entries(s.chats).map(([id, one]) => [id, { ...one, state: "ended", ...(/^Add a dark mode/.test(one.name) ? {} : { edited: undefined }) }])); const id = Object.keys(chats).find((id) => chats[id].ws === ws && chats[id].project === s.project); chats[id] = { ...chats[id], edited: "src/a.ts", committed: true }; window.whole.set({ chats, made: { [s.project]: [ws] }, holds: "unread" }); return ws; });
says = await all.modal(67, ws);
ok(/commit not pushed/.test(says) && /could not be read whole/.test(says) && !/found nothing/.test(says), "5 Delete workspace names commits not pushed and what was not read", says);
await all.wait(1600); await all.page.getByRole("alertdialog").getByRole("button").last().click(); await all.wait(2000); says = await all.dialog();
ok(/and the work in it\?/.test(says) && /commit not pushed/.test(says), "5 and asks a second time, with the same list", says);
await all.page.screenshot({ path: `${shots}/warn-ws-${theme}.png` }); await all.shut();

// 8. Saving says how far it goes.
// A save that was refused stands before it, so it is settled first.
await all.run(() => window.notices.put((was) => ({ asks: was.asks.filter((one) => one.kind !== "save") })));
await all.run(() => window.whole.set({ toSave: ["purlis.toml", "personas/builder/persona.md"] })); await all.wait(300);
const save = all.page.getByRole("button", { name: "Save and push" }); ok(await save.count() === 1, "8 the button says that it pushes"); await save.click(); await all.wait(300);
ok(/Saved 2 files and pushed to origin\/main/.test(await all.run(() => document.body.innerText)), "8 and after it how far it went");

// 2 and 3. Settings: every question before anything goes.
const gone = () => all.run(() => window.settings.now().removed.length), yes = (name) => all.page.getByRole("alertdialog").getByRole("button", { name, exact: true });
await all.run(() => window.settings.put({ open: true, page: "you.machine.pools", level: "you", inPool: true, pool: "harbour", tab: "settings" })); await all.wait(900);
const none = await gone(); await all.page.getByRole("button", { name: /^Remove pool… harbour/ }).click(); await all.wait(1900); await yes("Remove pool").click(); await all.wait(500);
says = await all.dialog(); ok(await gone() === none && /Delete the 2 conversations/.test(says) && /Nothing was removed yet/.test(says), "2 Remove pool asks about its conversations before it goes", says);
await all.page.screenshot({ path: `${shots}/warn-pool-${theme}.png` }); await all.page.keyboard.press("Escape"); await all.wait(300); ok(await gone() === none, "2 and Escape there removes nothing");
await all.run(() => window.settings.put({ tab: "profiles" })); await all.wait(500);
await all.page.locator('[data-setting="pool:harbour:profile-claude"], #sf-pool\\:harbour\\:profile-claude').first().locator("xpath=ancestor-or-self::*[.//button][1]").getByRole("button", { name: /More|menu/i }).first().click(); await all.wait(300);
await all.page.getByRole("menuitem", { name: /Remove from harbour/ }).click(); await all.wait(500); says = await all.dialog();
ok(await gone() === none && /Remove claude from pool harbour\?/.test(says) && /sign-in/.test(says), "3 a profile asks, and says what becomes of its sign-in", says);
ok(all.errors.length === 0, "no error on the page", all.errors); await all.browser.close();

const planted = await start("&holds=everything&plant=ignored"); says = await planted.modal(71, branch);
ok(!FACTS.every((one) => one.test(says)), "planted: a dropped fact is seen"); await planted.browser.close();
console.log(bad ? `${bad} not as it should be` : "PASS");
