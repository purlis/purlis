// PROTOTYPE (#10909), throwaway: never merged. Attack 12 (150) and what the eye found on build 98 (151), pressed.
// `node one/twelve.mjs [theme] [width height]`
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const theme = process.argv[2] ?? "dark", width = Number(process.argv[3] ?? 1440), height = Number(process.argv[4] ?? 900);
const { browser, page, errors } = await open({ query: `?theme=${theme}`, width, height, scale: 2 });
page.setDefaultTimeout(8000);
mkdirSync("shots/twelve", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : String(more).slice(0, 300)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what);
const shot = (name) => page.screenshot({ path: `shots/twelve/${name}-${theme}-${width}.png` });
const part = async (name, act) => { try { await act(); } catch (error) { check(name, false, error.message.split("\n").slice(0, 4).join(" ")); await shot(`fault-${name.replaceAll(" ", "-")}`); } };
const LIST = '[data-view="asks"] .n-asks';
const put = async (cards, scope = "project") => {
  await page.mouse.move(width / 2, height / 2); await run(() => document.activeElement?.blur());
  await run(() => notices.put({ asks: [], ended: [], shows: null, works: {}, troubles: {}, stops: {}, writing: {}, drafts: {} })); await wait(1200);
  await run(([some, scope]) => {
    const s = window.whole.get(), mine = s.order.filter((id) => s.chats[id].project === s.project && !id.startsWith("page:"));
    const asks = some.map(([card, more], at) => ({ ...notices.make(card, mine[at % 5]), until: undefined, since: Date.now() - (90 - at) * 60_000, ...more }));
    notices.put({ asks, opened: {}, seen: {}, scope, turned: {} }); window.whole.showEnd("right", "asks");
  }, [cards, scope]);
  await wait(500);
};
const press = async (on) => { const b = await on.boundingBox(); await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2); await page.mouse.down(); await page.mouse.up(); };
const card = (n) => page.locator(`${LIST} [data-ask]`).nth(n);
const done = () => run(() => notices.q().ended.filter((one) => one.how === "answered").length);
const told = () => run(() => document.querySelector(".n-told")?.textContent ?? "");
const command = (text, more) => ["permission", { command: text, short: `Run ${text}`, q: `Run \`${text}\`?`, ...more }];
const home = async (row) => { await page.getByRole("button", { name: "Try", exact: true }).click(); await page.locator(".one-try").getByRole("button", { name: "Every modal", exact: true }).click(); await wait(500); await run((row) => [...document.querySelectorAll(".one-every-rows button")].find((one) => one.querySelector("b").textContent === String(row)).click(), row); await page.getByRole("button", { name: "Show it where it belongs" }).click(); await wait(900); };
await wait(1000);

await part("6 not yet", async () => {
  await put([command("npm run build")]); const yes = card(0).locator("[data-yes]");
  const early = await yes.evaluate((el) => [el.hasAttribute("data-early"), getComputedStyle(el).backgroundColor]); await shot("early"); await wait(1900);
  const ready = await yes.evaluate((el) => [el.hasAttribute("data-early"), getComputedStyle(el).backgroundColor]);
  check("6 no ground until it counts, then the ground", early[0] && !ready[0] && /, 0\)|transparent/.test(early[1]) && early[1] !== ready[1], JSON.stringify([early, ready])); await shot("ready");
});
await part("7 the note by key", async () => { await card(0).focus(); await page.keyboard.press("Enter"); check("7 Tab, then the arrows", /Press Tab, then the arrows/.test(await told()), await told()); });
await part("5 it deletes", async () => {
  await put([command("npm test"), command("npm test && rm -rf ~/work"), command("git reset --hard")]);
  const all = await run((LIST) => [...document.querySelectorAll(`${LIST} [data-ask]`)].map((one) => one.textContent), LIST);
  check("5 a short command says what it deletes, and stands first", /It deletes: rm -rf ~\/work/.test(all[0]) && /It deletes: git reset --hard/.test(all[1]) && !/It deletes/.test(all[2]), all.join(" | ")); await shot("deletes");
});
await part("4 grave in every scope", async () => { await put([command("npm test"), ["policy", { chat: null }]], "workspace"); check("4 what loosens rules stands on top of the workspace's asks", (await card(0).getAttribute("data-kind")) === "policy", await card(0).getAttribute("data-kind")); });
await part("3 the next opens", async () => {
  await put(["npm test", "npm run lint", "npm run build", "cargo fmt", "npm ci", "git log"].map((one) => command(one))); await wait(1800);
  const before = await run((LIST) => [...document.querySelectorAll(`${LIST} [data-ask]`)].map((one) => [one.matches(".n-ask"), Math.round(one.getBoundingClientRect().top)]), LIST);
  await press(card(0).locator("[data-yes]")); await wait(900);
  const after = await run((LIST) => [...document.querySelectorAll(`${LIST} [data-ask]`)].map((one) => [one.matches(".n-ask"), Math.round(one.getBoundingClientRect().top)]), LIST);
  const open = before.filter(([is]) => is).length;
  check("3 the next row opened, and nothing above it moved", after.filter(([is]) => is).length === open && after.slice(0, open).every(([, top], at) => top === before[at + 1][1]), JSON.stringify([before, after])); await shot("next");
  check("3 the keyboard is on an ask, not on an answer", await run(() => document.activeElement?.matches("[data-rest]") === true));
  await page.mouse.move(width / 2, height / 2); await wait(1500);
  check("3 the holes close once the pointer has left", await run((LIST) => document.querySelectorAll(`${LIST} .n-ghost`).length === 0, LIST));
});
await part("8 the order said", async () => {
  await put([["merge"], ["stopped"], ...["npm test", "npm run lint", "npm run build", "cargo fmt", "npm ci", "git log", "git diff"].map((one) => command(one))]);
  const heads = await run(() => [...document.querySelectorAll(".n-head")].map((one) => one.textContent)); check("8 headings with nine waiting", heads[0] === "Grave" && heads.length >= 3, heads.join()); await shot("heads");
  await put([command("npm test"), ["stopped"]]); check("8 none with two", (await page.locator(".n-head").count()) === 0);
});
await part("1 read stays read", async () => {
  await put([["question", { q: `Which of these first, and why? ${"Say what you would do. ".repeat(8)}`, choices: ["Yes", "No"] }], command("npm test"), command("npm run lint")]);
  await wait(1900); await page.locator(LIST).hover(); await page.mouse.wheel(0, 60); await wait(1900);
  const yes = card(0).locator(".w-answers button").first(); const cut = await run((LIST) => { const box = document.querySelector(LIST).getBoundingClientRect(), one = document.querySelector(`${LIST} [data-ask] h3`).getBoundingClientRect(); return one.top < box.top; }, LIST);
  await press(yes); await wait(400); check("1 a line read, then scrolled away, stays read", cut && (await done()) === 1, `${cut} ${await told()}`);
});
await part("2 what is missing", async () => {
  await put([["question", { q: `First. ${"Which of these should I do first, and why? ".repeat(14)}`, choices: ["Yes", "No"] }]]);
  await page.addStyleTag({ content: `${LIST} { max-block-size: 220px !important; }` }); await wait(300);
  await put([["question", { q: `Second. ${"Which of these should I do first, and why? ".repeat(14)}`, choices: ["Yes", "No"] }]]);
  await run((LIST) => { const one = document.querySelector(LIST); one.scrollTop = one.scrollHeight; }, LIST); await wait(1900);
  await press(card(0).locator(".w-answers button").first()); await wait(200); const says = await told();
  check("2 the refusal says which lines", /Its first lines were not in sight yet|Some of its lines were/.test(says) && (await done()) === 0, says); await shot("missing");
  await run((LIST) => { window.was = document.querySelector(LIST).scrollTop; }, LIST); await page.locator(".n-told button").click(); await wait(400); check("2 a press on it goes there", await run((LIST) => document.querySelector(LIST).scrollTop < window.was - 40, LIST), await run((LIST) => document.querySelector(LIST).scrollTop, LIST));
});
await page.reload(); await wait(1800);
await part("151 a", async () => {
  await put([command("claude --model lantern-large", { short: "Approve claude-large" }), command("node tools/check.mjs --only one-very-long-name --and-another")]);
  const cut = await run((LIST) => [...document.querySelectorAll(`${LIST} .n-cmd > span`)].filter((one) => one.getClientRects().length > 1 || one.offsetHeight > 24).map((one) => one.textContent), LIST);
  check("a no command breaks inside a word", cut.length === 0 && (await page.locator(`${LIST} .n-what .n-cmd`).count()) === 2, cut.join()); await shot("command");
});
await part("151 b and what was allowed", async () => {
  await home(23); await run(() => { window.whole.showEnd("right", "asks"); window.notices.put({ scope: "project" }); }); await wait(2200);
  const grant = page.locator(`${LIST} [data-ask]`, { hasText: "claude-large" }).getByRole("button", { name: "Approve" }); await grant.scrollIntoViewIfNeeded(); await wait(2200); await grant.click(); await wait(600);
  await home(45); const is = await run(() => ({ head: document.querySelector(".sf-page h1").parentElement.textContent, page: document.querySelector(".sf-page").textContent }));
  check("b the head says the machine, each row its project", /On this machine\.$/.test(is.head) && !/in this project/.test(is.page) && /in lantern/.test(is.page), is.head);
  check("what was approved stands in Allowed", /claude-large/.test(is.page) && /--model lantern-large/.test(is.page)); await shot("allowed");
  await page.locator(".sf-levels").getByText("Project", { exact: true }).click({ force: true }); await wait(300); await page.locator(".sf-pages").getByText("Allowed", { exact: true }).click(); await wait(400);
  check("everyone's stands under Project", await run(() => /For everyone in this project/.test(document.querySelector(".sf-page").textContent))); await shot("allowed-project");
});
await part("151 c", async () => {
  await home(119); const is = await run(() => { const at = (el) => el.getBoundingClientRect(); const card = at(document.querySelector(".sf-rows")), add = at(document.querySelector(".sf-rows > .r2-add button")), word = document.createRange(); word.selectNodeContents(document.querySelector('[data-setting="extension:harbour"] .sf-target code')); const row = word.getBoundingClientRect(); const own = at(document.querySelector('[data-setting="own:Purlis Dark"] .sf-said')), other = document.querySelector('[data-setting="extension:harbour"] .r2-pair'); const range = document.createRange(); range.selectNodeContents(document.querySelector('[data-setting="own:Purlis Dark"] .sf-said')); return { left: Math.round(add.left - row.left), foot: Math.round(card.bottom - add.bottom), right: Math.round(at(other).right - range.getBoundingClientRect().right), own: Math.round(own.right) }; });
  check("c the button starts with the rows, off the edge, and one right edge", Math.abs(is.left) <= 1 && is.foot >= 8 && Math.abs(is.right) <= 1, JSON.stringify(is)); await shot("extensions");
});
await part("151 d and the pool's name", async () => {
  await home(98); check("d the way back is an arrow", (await page.getByRole("button", { name: "Back to the pools" }).textContent()) === ""); await shot("pool");
  const name = page.locator('[data-placed="98"]').getByRole("textbox", { name: "Name" }); await name.fill("build-box"); check("a name that stands is refused", /stands already/.test(await page.locator('[data-placed="98"] p[role=status]').textContent()));
  await name.fill("quay"); await page.getByRole("button", { name: "Add pool" }).scrollIntoViewIfNeeded(); await wait(2200); await page.getByRole("button", { name: "Add pool" }).click(); await wait(1200);
  check("the pool has the name that was typed", await run(() => /quay/.test(document.querySelector(".sf-page").textContent) && !/harbour/.test(document.querySelector(".sf-page").textContent))); await shot("pool-added");
});
await part("151 e", async () => { await home(142); await page.locator(".lp-list").getByText("Yesterday").click(); await wait(300); const is = await run(() => ({ row: document.querySelector(".lp-list").textContent, page: document.querySelector(".lp-page").textContent })); check("e the row and the page say one thing", is.row.includes("One row less than now, 2 other numbers") && is.page.includes("One row less than now, 2 other numbers"), JSON.stringify(is)); await shot("versions"); });
await part("151 f", async () => {
  await run(() => window.whole.set({ covered: false })); await home(139); const stood = await page.locator(".w-result").count(); await wait(900); await run(() => { const s = window.whole.get(); window.whole.open(s.order.find((id) => s.chats[id].project === s.project && !id.startsWith("page:"))); }); await wait(700);
  check("f a line with no Undo goes with the page", stood === 1 && (await page.locator(".w-result").count()) === 0, `${stood}`);
});
check("no error", errors.length === 0, errors.slice(0, 3).join(" | "));
console.log(bad === 0 ? "PASS" : `${bad} not as it should be`);
await browser.close();
