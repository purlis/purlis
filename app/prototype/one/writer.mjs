// PROTOTYPE (#10909), throwaway: never merged. 192: a writer's first hour in a folder without a repo, by a real pointer and real keys.
// Versions, one file before and after, a second chat, no push, no sample thing in any view, and the small ones (Help, a clone, no network).
// `node one/writer.mjs [theme] [w h]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const [theme = "dark", w = "1440", h = "900"] = process.argv.slice(2);
mkdirSync("shots/writer", { recursive: true });
const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off&way=welcome`, width: Number(w), height: Number(h), scale: 2 });
page.setDefaultTimeout(7000);
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : String(more).slice(0, 300)); };
const wait = (ms) => page.waitForTimeout(ms), run = (what, more) => page.evaluate(what, more);
const shot = (name) => page.screenshot({ path: `shots/writer/${name}-${theme}-${w}.png` });
const step = async (says, what) => { try { await what(); } catch (error) { check(says, false, String(error.message).replaceAll("\n", " ")); await shot(`fault-${says.replaceAll(" ", "-").slice(0, 24)}`); await page.keyboard.press("Escape"); await wait(300); } };
const until = async (what, ms = 14_000) => { for (const at = Date.now(); Date.now() - at < ms; await wait(150)) if (await what()) return true; return false; };
const button = (name) => page.getByRole("button", { name }).first();
const all = () => run(() => document.body.innerText);
const chat = (n) => run((n) => { const s = window.whole.get(), id = s.order[n]; return id && { ...s.chats[id], wrote: s.wrote[id]?.says }; }, n);
/** The words of the sample project, which a folder of one's own never shows. */
const SAMPLE = /src\/basket|Quarterly|checkout-flow|storefront|basket|theme\.ts|npm test|Lantern staging|lantern|tidepool/i;
const palette = async (words) => { await page.keyboard.press("Meta+k"); await wait(300); await page.keyboard.type(words); await wait(200); const found = await page.locator("#w-found").innerText().catch(() => ""); return found; };

await step("way in", async () => {
  check("Welcome says files, not code", !/your code/i.test(await all()) && /your files/i.test(await all()), await all());
  await button(/^Open a folder/).click(); await wait(300); await page.locator(".wi").getByRole("button", { name: /^notes/ }).click(); await wait(400); await shot("1-trust"); check("the trust page says what is kept", /Versions are kept on this Mac\. purlis sends them nowhere\./.test(await all()));
  await page.mouse.move(Number(w) / 2, Number(h) / 2); await page.mouse.wheel(0, 2000); await wait(1800); await button("Open project").click(); await wait(900);
  if (await run(() => window.whole.get().way !== null)) { const says = await page.locator(".wi").innerText(); await shot("fault-open"); console.log("--  the first press of Open project did not open it:", says.replace(/\s+/g, " ").slice(-160)); await wait(2200); await button("Open project").click(); await wait(900); }
  check("the folder is open", await run(() => window.whole.get().way === null && window.whole.get().first?.code === "folder"));
  check("the prompt says where it works, and asks nothing", /It works in this folder itself/.test(await all()) && (await page.getByRole("button", { name: /Keep versions/ }).count()) === 0);
  check("a version is there from the start", await run(() => window.whole.get().versions.length === 1)); await shot("2-prompt");
});
await step("first chat", async () => {
  await page.keyboard.type("Give my essay a better title"); await page.keyboard.press("Enter");
  check("it ends without npm or a branch", await until(async () => (await chat(0)).state === "ended" || (await chat(0)).state === "needs"), JSON.stringify(await chat(0)));
  const now = await chat(0); check("it works in the folder itself", now.here === true && now.edited === "essay.md", JSON.stringify(now));
  await wait(500); await shot("3-ended");
  check("the head says 1 file", (await button(/^1 file/).count()) === 1);
  await button(/^1 file/).click(); await wait(600); await shot("4-changes");
  const fw = page.locator(".fw").first(), says = await fw.innerText();
  check("before and after are both there", /Moving house/.test(says) && /Three boxes I never opened/.test(says), says);
  check("no push, no merge, no pull request", !/Push|Merge|pull request/i.test(await all()));
  await fw.getByRole("button", { name: "Versions", exact: true }).click(); await wait(500);
  const box = page.getByRole("dialog"); await shot("5-versions");
  check("a version stands before the turn", /Before "Give my essay a better title"/.test(await box.innerText()) && /1 file changed while “Give my essay a better title” worked/.test(await box.innerText()), await box.innerText());
  await box.getByRole("button", { name: /^Look at/ }).first().click(); await wait(300); await shot("6-look");
  check("Look shows the lines", /Three boxes I never opened/.test(await box.innerText()));
  await box.getByRole("button", { name: /^Go back to .*Before "Give/ }).click(); await wait(400); await shot("6b-back");
  check("the question lists the files", /1 file changes\. What is here now is kept first\./.test(await box.innerText()) && /essay\.md/.test(await box.innerText()), await box.innerText());
  await wait(1700); await box.getByRole("button", { name: "Go back", exact: true }).click(); await wait(500);
  check("going back puts the text back and keeps a version first", (await run(() => window.whole.get().texts["essay.md"].startsWith("# Moving house"))) && /Before you went back/.test(await box.innerText()), await box.innerText());
  await box.getByRole("button", { name: /^Go back to .*Before you went back/ }).click(); await wait(1900); await box.getByRole("button", { name: "Go back", exact: true }).click(); await wait(400);
  check("going back is undone the same way", await run(() => window.whole.get().texts["essay.md"].startsWith("# Three boxes")));
  await box.getByRole("button", { name: "Close", exact: true }).last().click(); await wait(400);
});
await step("later turn", async () => {
  await run(() => { const s = window.whole.get(), id = s.order[0]; window.whole.open(id); }); await wait(300);
  if (await page.getByRole("button", { name: "Terminal", exact: true }).count()) await page.getByRole("button", { name: "Terminal", exact: true }).first().click().catch(() => {});
  await wait(400); await page.locator(".xterm-helper-textarea").first().focus(); await page.keyboard.type("Make my essay shorter"); await page.keyboard.press("Enter");
  check("a later turn is counted too", await until(() => run(() => window.whole.get().edits.length === 2)));
  await until(async () => (await chat(0)).state === "ended"); await wait(400);
  check("the head says 1 file after the later turn", (await button(/^1 file/).count()) === 1); await shot("7-later");
});
await step("second chat", async () => {
  await page.keyboard.press("Meta+n"); await wait(600); await shot("8-start");
  const form = page.getByRole("dialog", { name: "Start a chat" }), says = await form.innerText();
  check("it asks only for words", !/Persona|Harness|New branch/.test(says.replace(/More:.*/, "")) && /In the folder itself/.test(says), says);
  await page.keyboard.type("Make my essay shorter still"); await wait(1700); await page.keyboard.press("Meta+Enter"); await wait(900);
  await page.keyboard.press("Meta+n"); await wait(500);
  check("two at once in one folder is said before it starts", /in this folder now\. Two at once can write over each other/.test(await form.innerText()), await form.innerText()); await shot("9-two");
  await page.keyboard.press("Escape"); await wait(300); await run(() => window.whole.set({ dialog: { is: "versions" } })); await wait(400);
  if ((await chat(0)).state === "working") { await page.getByRole("dialog").getByRole("button", { name: /^Go back to .*When you opened it/ }).click(); await wait(300); check("no going back while a chat works, and it is named", /“Make my essay shorter still” works in this folder now/.test(await page.getByRole("dialog").innerText()), await page.getByRole("dialog").innerText()); await shot("9b-busy"); await page.keyboard.press("Escape"); await wait(300); } else check("the chat still worked when going back was tried", false);
  await page.keyboard.press("Escape"); await wait(300); await until(async () => (await chat(0)).state === "ended");
  check("the second one worked in the folder too", (await chat(0)).here === true && (await chat(0)).edited === "essay.md", JSON.stringify(await chat(0)));
});
await step("views", async () => {
  for (const [view, side] of [["search", "left"], ["explorer", "left"], ["todos", "right"], ["repos", "left"], ["memory", "right"], ["personas", "right"], ["skills", "right"], ["vaults", "right"], ["updates", "right"], ["notices", "right"], ["sessions", "right"], ["chats", "left"]]) {
    await run(([view, side]) => { const s = window.whole.get(); window.whole.set({ [side]: { ...s[side], top: view }, shut: { ...s.shut, [side]: false } }); }, [view, side]); await wait(350);
    const says = await page.locator(`[data-view="${view}"]`).first().innerText().catch(() => null);
    if (says === null) { console.log("--", view, "is not drawn here"); continue; }
    check(`${view} holds nothing of the sample project`, !SAMPLE.test(says), says.replace(/\s+/g, " "));
    if (view === "search") { await page.getByRole("textbox", { name: "Search files" }).or(page.getByRole("searchbox", { name: "Search files" })).first().fill("boxes"); await wait(300); check("Search finds a word of the essay", /essay\.md/.test(await page.locator('[data-view="search"]').innerText())); await shot("10-search"); }
    if (view === "explorer") { await page.locator('[data-view="explorer"]').getByText("essay.md").first().click(); await wait(500); check("the essay opens with its words", /boxes/.test(await run(() => document.querySelector(".cm-content")?.textContent ?? ""))); check("its head says where it is", !SAMPLE.test(await page.locator('.w-tab[data-front], .w-tab[aria-selected="true"], [role="tab"][aria-selected="true"]').first().innerText())); await shot("11-file"); }
  }
  await page.keyboard.press("Meta+,"); await wait(900); const says = await all(); check("Settings names no sample project", !/lantern|checkout-flow/.test(says), (says.match(/.{30}(Project lantern|checkout-flow).{20}/s) ?? [""])[0]); await shot("12-settings");
  await page.getByRole("switch", { name: "Keep versions of files" }).scrollIntoViewIfNeeded(); await page.getByRole("button", { name: "Delete versions…" }).click(); await wait(500); await shot("12b-delete"); check("Delete versions asks", /There is no undo/.test(await page.getByRole("dialog").last().innerText())); await page.keyboard.press("Escape"); await wait(300);
  await page.keyboard.press("Escape"); await wait(400);
});
await step("help", async () => {
  for (const words of ["help", "keys", "shortcut"]) { const found = await palette(words); check(`⌘K finds Help by "${words}"`, /Help/.test(found.split("\n")[0]), found); await page.keyboard.press("Escape"); await wait(200); }
  const found = await palette("push"); check("⌘K offers no push without a remote", !/Push/.test(found), found); await page.keyboard.press("Escape"); await wait(200);
  await palette("help"); await page.keyboard.press("Enter"); await wait(400); check("Help opens", (await page.getByRole("dialog", { name: "Help" }).count()) === 1); await shot("13-help"); await page.keyboard.press("Escape");
});
check("no false word anywhere", await run(() => !/Nothing leaves this Mac|Every change is kept|Backup|this chat changed|makes a Git repo/i.test(document.body.innerText)));
check("no error in the console", errors.length === 0, errors.join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
