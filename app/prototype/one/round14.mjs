// PROTOTYPE (#10909), throwaway: never merged. The first hour and what leaders lack (114, 116, 117). `node one/round14.mjs
// [first|names|lost|harness|resume|leaders|commands|axe]`.
import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { open } from "./look.mjs";

const OUT = process.env.OUT ?? new URL("../shots/r14", import.meta.url).pathname;
mkdirSync(OUT, { recursive: true });
const part = process.argv[2] ?? "all";
const does = (one) => part === "all" || part === one;
let bad = 0;
const check = (says, ok, saw = "") => { if (!ok) bad++; console.log(`${ok ? "ok " : "BAD"} ${says}${ok ? "" : ` (${String(saw).slice(0, 260)})`}`); };
const pageAt = async (query = "", more = {}) => {
  const { browser, page, errors } = await open({ query: `?bar=off${query}`, ...more });
  page.setDefaultTimeout(15_000);
  page.done = async () => { check("no error on the page", errors.length === 0, errors.join()); await browser.close(); };
  page.press_ = (name) => ((page.wi_ ??= page.locator(".wi, [role=dialog], .w-window:not([inert])")).getByRole("button", { name }).first()).click();
  page.take = (name) => page.screenshot({ path: `${OUT}/${name}.png` });
  page.on_ = () => page.evaluate(() => { const on = document.activeElement; return `${on.tagName} ${on.getAttribute("aria-label") ?? ""} ${on.closest(".n-term") ? "terminal" : on.closest("[data-view]")?.dataset.view ?? on.closest("[role=dialog]")?.getAttribute("aria-label") ?? ""} ${on.textContent.slice(0, 40)}`; });
  page.rests = (ms) => page.waitForTimeout(ms);
  return page;
};
const text = (page, css) => page.evaluate((one) => [...document.querySelectorAll(one)].map((two) => two.innerText).join(" | "), css);
const names = (page) => page.evaluate(() => { const s = window.whole.get(); return { ws: s.ws[s.project] ?? s.chats[s.first?.chat]?.ws, chat: s.chats[s.first?.chat]?.ws, code: s.first?.code, doing: s.chats[s.first?.chat]?.doing }; });
const trust = async (page, folder) => { await page.press_(/^Open a folder/); await page.press_(new RegExp(`^${folder}`)); };

if (does("first")) {
  const page = await pageAt("&way=welcome");
  await page.take("1-welcome");
  await page.press_(/^Open a folder/); await page.take("2-pick");
  await page.press_(/^lantern/);
  const facts = await text(page, ".wi-facts");
  check("Open lantern? says every host and command, and that it adds the repo", ["registry.example.com", "cdn.example.com", "api.example.com", "npm install", "Adds", "The repo lantern"].every((one) => facts.includes(one)) && !/more/.test(facts), facts);
  await page.take("3-trust");
  await page.press_("Open it"); await page.rests(1300);
  check("no name was asked for, and the keyboard is in the terminal", /terminal/.test(await page.on_()), await page.on_());
  const now = await names(page);
  check("the chat starts on a new branch in the opened repo", now.code === "repo" && now.doing === "New branch from main" && now.ws === "lantern", JSON.stringify(now));
  check("the prompt says where it works", /In lantern, on a new branch from main/.test(await text(page, ".w-at-prompt")), await text(page, ".w-at-prompt"));
  await page.take("4-first-chat");
  await page.keyboard.type("Make the basket survive a reload", { delay: 5 }); await page.keyboard.press("Enter"); await page.rests(900);
  check("with the first words its line goes, the workspace keeps its repo's name", (await page.locator(".w-at-prompt").count()) === 0 && (await names(page)).chat === "lantern", JSON.stringify(await names(page)));
  await page.take("5-at-work");
  await page.done();
  for (const [folder, says] of [["notes", /This chat has no code yet/], ["work", /The folder holds these repos/]]) {
    const two = await pageAt("&way=welcome");
    await trust(two, folder); await two.take(`6-${folder}-trust`); await two.press_("Open it"); await two.rests(1300);
    check(`${folder}: said at the prompt`, says.test(await text(two, ".w-at-prompt")), await text(two, ".w-at-prompt"));
    const box = await two.evaluate(() => { const one = document.querySelector(".w-at-prompt").getBoundingClientRect(), pane = document.querySelector(".n-term-box").getBoundingClientRect(); return [one.top > pane.top + 20, one.bottom <= pane.bottom, one.right <= pane.right]; });
    check(`${folder}: it stands under the prompt, whole`, box.every(Boolean), box);
    await two.take(`6-${folder}`);
    await two.keyboard.type("Sort out the invoice rounding", { delay: 5 }); await two.keyboard.press("Enter"); await two.rests(700);
    check(`${folder}: the workspace is named by the first words`, (await names(two)).chat === "sort-out-invoice", JSON.stringify(await names(two)));
    check(`${folder}: no code yet stays said`, says.test(await text(two, ".w-at-prompt")));
    if (folder === "work") await two.press_("Add ledger-service");
    else { await two.locator(".w-at-prompt").getByRole("button", { name: "Add a repo" }).click(); await two.rests(300); await two.take("7-add-a-repo"); await two.keyboard.type("ledger"); await two.rests(200); await two.getByRole("dialog").getByRole("button", { name: /^Add ledger/ }).click(); }
    await two.rests(600); check(`${folder}: adding is said`, /Adding ledger/.test(await text(two, ".w-at-prompt")), await text(two, ".w-at-prompt"));
    await two.rests(2000); check(`${folder}: then it is there, and nothing says "no code"`, (await names(two)).code === "added" && !says.test(await text(two, ".w-window")), JSON.stringify(await names(two)));
    await two.done();
  }
}
if (does("names")) {
  const page = await pageAt("&way=create");
  await page.keyboard.type("My Café, v2");
  check("a name is taken as typed, its folder shown", /My-Caf-v2/.test(await text(page, ".wi-step")), await text(page, ".wi-step"));
  await page.keyboard.press("Enter"); await page.rests(1200);
  check("made with one press", (await page.locator(".wi").count()) === 0 && /My Café, v2/.test(await page.title() + (await text(page, ".w-window")) + await page.evaluate(() => [...document.querySelectorAll("[aria-label]")].map((one) => one.getAttribute("aria-label")).join())));
  await page.evaluate(() => 0);
  await page.done();
}
if (does("lost")) {
  const page = await pageAt("&way=clone");
  await page.keyboard.type("example.com/me/private-shop"); await page.press_("Back"); await page.press_(/^Clone a project/);
  check("Back keeps the address", (await page.locator(".wi input").inputValue()) === "example.com/me/private-shop");
  await page.press_("Clone"); await page.press_("Open the browser"); await page.rests(3500);
  check("signed in, it goes on by itself with the same address", /Cloning example.com\/me\/private-shop/.test(await text(page, ".wi-step")), await text(page, ".wi-step"));
  await page.take("8-signed-in"); await page.rests(2600);
  check("then asks to open it by its own name", /Open private-shop\?/.test(await text(page, ".wi-step h1")), await text(page, ".wi-step h1"));
  await page.press_("Open it"); await page.rests(1200);
  await page.done();
  const two = await pageAt();
  const ask = async (is) => { await two.locator(".w-pane[data-front] .n-term textarea").focus(); await two.evaluate((one) => window.whole.set({ dialog: { is: one } }), is); await two.rests(400); };
  for (const [is, how] of [["start", "Escape"], ["start", "outside"], ["workspace", "Escape"], ["workspace", "outside"], ["repo", "Escape"]]) {
    await ask(is);
    const field = two.getByRole("dialog").locator("textarea, input[type=text], input:not([type])").first();
    await field.fill("words of mine");
    if (how === "Escape") await two.keyboard.press("Escape"); else await two.mouse.click(8, 450);
    await two.rests(500);
    if (await two.getByRole("dialog").count()) { check(`${is}, ${how}: it stays open with its words`, (await field.inputValue()) === "words of mine"); await two.keyboard.press("Escape"); await two.rests(400); }
    check(`${is}, ${how}: the keyboard is not lost`, !(await two.on_()).startsWith("BODY"), await two.on_());
    await ask(is);
    check(`${is}, ${how}: the words are there again`, (await two.getByRole("dialog").locator("textarea, input[type=text], input:not([type])").first().inputValue()) === "words of mine");
    if (is === "start" && how === "Escape") await two.take("9-start");
    await two.getByRole("dialog").locator("textarea, input[type=text], input:not([type])").first().fill(""); await two.keyboard.press("Escape"); await two.rests(300);
  }
  await two.done();
}
if (does("harness")) for (const is of ["missing", "out"]) {
  const page = await pageAt("&way=pick");
  await page.evaluate((one) => window.whole.harness(one), is);
  await page.press_(/^lantern/); await page.press_("Open it"); await page.rests(1300);
  const says = await text(page, ".w-at-prompt");
  check(`${is}: the first chat says so at its prompt`, is === "missing" ? /No program for chats is on this Mac/.test(says) : /Claude Code is signed out/.test(says), says);
  await page.take(`10-${is}`);
  await page.done();
}
if (does("resume")) {
  const page = await pageAt("&bar=on");
  const [id, ask] = await page.evaluate(() => window.whole.stops()); await page.rests(1200);
  const both = await page.evaluate(([one, two]) => [document.querySelector(`[data-pane="${one}"] .w-rests`)?.innerText, document.querySelector(`[data-ask="${two}"]`)?.innerText], [id, ask]);
  check("a chat that stopped has one face: the same words and Resume in the pane and in the ask", both.every((one) => /session host stopped/.test(one ?? "") && /Resume/.test(one ?? "")), JSON.stringify(both));
  await page.take("11-stopped"); await page.rests(1700);
  await page.locator(`[data-view="asks"] [data-ask="${ask}"]`).getByRole("button", { name: "Resume" }).click(); await page.rests(4200);
  check("Resume in the ask resumes the pane", (await page.locator(`[data-pane="${id}"] .w-rests`, { hasText: "session host stopped" }).count()) === 0);
  const other = await page.evaluate(() => window.notices.q().asks.filter((one) => one.kind === "stopped" && one.chat && !window.whole.get().rest[one.chat]).length);
  check("no ask says a chat stopped while its pane says nothing", other === 0, other);
  await page.done();
}
if (does("leaders")) {
  const page = await pageAt();
  // A pane alone in its tab has all that a head has.
  const lone = await page.evaluate(() => { const s = window.whole.get(); const one = Object.values(s.chats).find((one) => one.project === 0 && one.open && one.state === "ended" && one.from && one.ws === "checkout-flow"); window.whole.open(one.id); return one.id; }); await page.rests(700);
  const top = () => text(page, ".w-tabs");
  check("alone in its tab: No sandbox is said", /No sandbox/.test(await text(page, '.w-tab[data-on]')), await top());
  await page.take("12-lone"); await page.evaluate((one) => window.whole.stopChat(one), lone); await page.rests(400);
  check("alone in its tab: a stop has its Undo, and says at the prompt what stays", /Undo/.test(await top()) && /^Stopped\. /.test(await text(page, ".w-at-prompt")), `${await top()} ${await text(page, ".w-at-prompt")}`);
  check("the line stands whole in the pane, and the cursor is seen above it", await page.evaluate(() => { const line = document.querySelector(".w-at-prompt").getBoundingClientRect(), pane = document.querySelector(".w-pane[data-front] .n-term-box").getBoundingClientRect(); return line.bottom <= pane.bottom && line.top > pane.top + 16; }));
  await page.take("12-lone-stopped");
  await page.evaluate(() => window.one.openPage("file", "src/basket/keep.ts")); await page.rests(600);
  check("a page alone in its tab has its act", /See changes/.test(await top()), await top());
  const id = await page.evaluate(() => { const s = window.whole.get(); return Object.values(s.chats).find((one) => /basket survive/.test(one.name) && !one.from && one.project === 0)?.id; });
  await page.evaluate((one) => window.whole.open(one), id); await page.rests(800);
  const head = page.locator(`[data-pane="${id}"] .w-new-files, .w-one-act .w-new-files`);
  check("the head says what the chat changed", /^3 files$/.test(await head.innerText()), await head.innerText());
  await page.take("12-files");
  await head.click(); await page.rests(700);
  check("one press opens its changes, with the same number", /3 files, /.test(await top()), await top());
  await page.evaluate((one) => window.whole.open(one), id); await page.rests(600);
  check("looked at, it says nothing", (await head.count()) === 0);
  await page.evaluate(() => window.whole.showEnd("left", "repos")); await page.rests(400);
  check("Repos gives the same number", /basket-survives-a-reload\s*3 changed/.test(await text(page, '[data-view="repos"]')), (await text(page, '[data-view="repos"]')).slice(0, 200));
  await page.evaluate((one) => window.whole.stopChat(one), id); await page.rests(400);
  check("a stop says what stays done", /Stopped\. 3 files changed\. Pushed once, 09:12\./.test(await text(page, `[data-pane="${id}"] .w-at-prompt`)), await text(page, `[data-pane="${id}"]`));
  await page.take("13-stopped-by-you");
  await page.evaluate(() => { window.whole.comeBack(); window.whole.showEnd("right", "updates"); }); await page.rests(500);
  const line = page.locator(".one-away").getByRole("button", { name: /went wrong/ });
  const n = Number((await line.innerText()).split(" ")[0]);
  await line.click(); await page.rests(500);
  const rows = await page.locator('[data-view="chats"] [role="row"]').count();
  check("“went wrong” shows just those chats", rows === n, `${rows} of ${n}`);
  check("the card keeps its line", (await line.count()) === 1);
  check("the keyboard is on the way back", /Show all chats/.test(await page.on_()), await page.on_());
  await page.take("14-went-wrong");
  await page.press_("Show all chats"); await page.rests(400);
  check("the way back brings every chat", (await page.locator('[data-view="chats"] [role="row"]').count()) > n);
  await page.done();
}
if (does("commands")) {
  const page = await pageAt();
  const list = await page.evaluate(() => { window.whole.set({ palette: true }); return new Promise((go) => setTimeout(() => { const all = [...document.querySelectorAll("#w-found [role=option] > span:first-of-type")].map((one) => one.textContent); window.whole.set({ palette: false }); go(all); }, 400)); });
  const skip = /^(Stop everything|Stop |Go to )/; // the chats and places are one kind each
  const lost = [];
  let ran = 0;
  for (const name of [...new Set(list)].filter((one) => !skip.test(one)).slice(0, 48)) {
    await page.keyboard.press("Escape");
    await page.evaluate(() => window.whole.set({ dialog: null }));
    await page.locator(".w-pane[data-front]").first().focus();
    await page.keyboard.press("Meta+k"); await page.locator(".w-palette input").waitFor(); await page.rests(60);
    await page.keyboard.insertText(name); await page.rests(60); await page.keyboard.press("Enter"); await page.rests(420);
    const on = await page.on_(); ran++;
    if (!(await page.locator(".w-pane[data-front]").count())) { console.log(`     no pane after ${name}: ${on}`); await page.evaluate(() => { window.whole.set({ covered: false }); window.one.start(); }); await page.rests(500); }
    if (on.startsWith("BODY")) lost.push(name);
    if (name === "Show Search") check("Show Search puts the keyboard in its field", /^INPUT.*search/.test(on), on);
    if (/^Show (Chats|Repos|Asks|Explorer|Memory)$/.test(name)) check(`${name}: the keyboard is in it`, on.includes(` ${name.slice(5).toLowerCase()} `), on);
  }
  check(`after none of ${ran} commands the keyboard is lost`, lost.length === 0, lost.join(", "));
  await page.done();
}
if (does("axe")) {
  const source = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
  for (const theme of ["dark", "light", "high-contrast"]) {
    const page = await pageAt(`&way=welcome&theme=${theme}`);
    await page.evaluate(source);
    const run = async (where) => {
      const wrong = await page.evaluate(async () => (await window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"] })).violations.map((one) => `${one.id}: ${one.nodes.slice(0, 2).map((two) => two.target.join(" ")).join(", ")}`));
      check(`axe ${theme}: ${where}`, wrong.length === 0, wrong.join(" / "));
    };
    await run("welcome"); await page.press_(/^Open a folder/); await run("folders"); await page.press_(/^notes/); await run("the yes");
    await page.press_("Open it"); await page.rests(1200); await run("no code yet"); await page.take(`15-${theme}`);
    await page.locator(".w-at-prompt").getByRole("button", { name: "Add a repo" }).click(); await page.rests(500); await run("Add a repo"); await page.keyboard.press("Escape"); await page.rests(300);
    await page.evaluate(() => window.whole.set({ dialog: { is: "start" } })); await page.rests(500); await run("Start a chat");
    await page.done();
  }
}
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
process.exitCode = bad ? 1 : 0;
