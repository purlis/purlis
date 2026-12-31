// PROTOTYPE (#10909), throwaway: never merged. 177: every dialog speaks of what was pressed, a folder without a repo works, and the
// refusal of a quick yes has a line of its own. `node one/mine.mjs repo|folder|many [theme] [w h]`.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
const [which = "repo", theme = "dark", w = "1440", h = "900"] = process.argv.slice(2);
const { browser, page, errors } = await open({ query: `?theme=${theme}&bar=off&way=welcome`, width: Number(w), height: Number(h), scale: 2 });
page.setDefaultTimeout(8000); mkdirSync("shots/real", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more).slice(0, 700)); };
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/real/${which}-${name}-${theme}-${w}.png` });
const until = async (what, ms = 15_000) => { for (const at = Date.now(); Date.now() - at < ms; await wait(100)) if (await what()) return true; return false; };
const step = async (says, act) => { try { await act(); } catch (error) { check(says, false, String(error.message).split("\n")[0]); await shot(`fault-${says.replaceAll(" ", "-")}`); await page.keyboard.press("Escape"); await wait(200); } };
const button = (name) => page.getByRole("button", { name }).first();
const chat = () => run(() => { const s = window.whole.get(); return s.order.map((id) => s.chats[id]).find((one) => !one.id.startsWith("page:")); });
/** The words the dialogs were written with: none of them is this person's. */
const HERE = /Make the basket|Move the search|rename.the.column|Address form|Plan the spring|Audit every|checkout-flow|search-rewrite|storefront|ledger-service|web-shop|basket-reload|checkout\.ts|#12|request 12|issue/i;
/** A repo the person chose here is theirs. */
const SAMPLE = { exec: (says) => HERE.exec(which === "many" ? says.replaceAll("storefront", "") : says), test: (says) => SAMPLE.exec(says) !== null };
const folder = { repo: /^lantern/, folder: /^notes/, many: /^work/ }[which], words = which === "folder" ? "Tighten the opening of my essay" : "Remember the login form";

await step("open", async () => {
  await button(/^Open a folder/).click(); await wait(300); await page.locator(".wi").getByRole("button", { name: folder }).click(); await wait(400);
  if (which === "repo") {
    await page.mouse.move(Number(w) / 2, Number(h) / 2); await page.mouse.wheel(0, 3000); await wait(250); await button("Open project").click(); await wait(80);
    const at = await run(() => { const box = document.querySelector(".n-told").getBoundingClientRect(), yes = [...document.querySelectorAll(".wi-step footer button")].at(-1).getBoundingClientRect(); return { says: document.querySelector(".n-told").textContent, over: box.top < yes.bottom && box.bottom > yes.top && box.left < yes.right && box.right > yes.left, far: Math.min(Math.abs(box.top - yes.bottom), Math.abs(yes.top - box.bottom)), side: Math.abs(box.right - yes.right) }; });
    check("a quick yes on the trust page is refused at its button", /Not counted/.test(at.says) && !at.over && at.far < 24 && at.side < 24, at); await shot("1-trust-refused");
  }
  await wait(2000); await button("Open project").click(); await wait(900); await shot("2-in");
});
if (which === "folder") await step("folder", async () => {
  check("it says where the chat works", (await page.getByText("It works in this folder itself.").count()) === 1 && (await page.getByText(/no code/).count()) === 0);
  check("Repos says it", (await page.getByText("No repo. Chats work in the folder itself.").count()) === 1);
  await page.keyboard.press("Meta+Shift+e"); await wait(500);
  check("Explorer shows its files", (await page.locator('[data-view="explorer"] [data-row="essay.md"]').count()) === 1 && (await page.locator('[data-view="explorer"] [data-row="src"]').count()) === 0); await shot("3-files");
  await page.keyboard.press("Meta+Shift+c"); await wait(300);
});
await step("words", async () => {
  await page.locator(".w-pane .xterm-screen").first().click(); await page.keyboard.type(words); await page.keyboard.press("Enter"); await wait(300);
  const files = await page.locator(".w-new-files").count(); check("no files are counted before an edit", files === 0, files);
  if (which === "many") {
    check("words are held until a repo is chosen", await run(() => /Held until/.test(window.notices.terms ? [...window.notices.terms.values()].map((one) => { const b = one.buffer.active; return Array.from({ length: b.length }, (_, at) => b.getLine(at)?.translateToString() ?? "").join("\n"); }).join("\n") : "")));
    await wait(1200); await shot("3-held"); await button(/^Add storefront/).click();
    check("and go by themselves once it is there", await until(async () => (await chat()).state === "working"), await chat());
  }
});
if (which === "folder") {
  await step("a change", async () => {
    check("it changes a file of the folder", await until(async () => (await chat()).edited === "essay.md" && (await chat()).state === "ended"), await chat()); await shot("4-done");
    await button("Keep versions").click(); await wait(500);
    const says = await page.getByRole("dialog").innerText(); check("Keep versions says first what it does", /Git repo in this folder/.test(says) && /Nothing leaves this Mac/.test(says), says); await shot("5-versions");
    await wait(1600); await page.getByRole("dialog").getByRole("button", { name: "Keep versions" }).click(); await wait(700);
    check("the project has a repo", await run(() => window.whole.get().first.code === "repo" && window.whole.get().first.repo === "notes")); await shot("6-kept");
    await page.keyboard.press("Meta+t"); await wait(500); await page.keyboard.type("List my sources"); await page.keyboard.press("Enter"); await wait(700);
    check("a new chat has a branch of its own at once", (await page.locator('[data-view="repos"] [data-row="notes/list-my-sources"]').count()) === 1); await shot("7-branch");
  });
} else {
  await step("an ask", async () => {
    check("it asks", await until(() => run(() => window.notices.q().asks.length > 0)));
    const card = page.locator('[data-ask]').filter({ has: page.locator(".w-answers") }).first(); await card.waitFor();
    const tall = (await card.boundingBox()).height; await card.getByRole("button", { name: "Allow once" }).click(); await wait(80);
    const at = await run(() => { const told = document.querySelector(".n-told"), box = told.getBoundingClientRect(), all = [...document.querySelectorAll("[data-ask] .w-answers button")].map((one) => one.getBoundingClientRect()), cards = [...document.querySelectorAll("[data-ask]")].map((one) => one.getBoundingClientRect()); return { says: told.textContent, over: all.some((one) => box.top < one.bottom && box.bottom > one.top && box.left < one.right && box.right > one.left), inside: cards.some((one) => box.top >= one.top && box.bottom <= one.bottom + 0.5) }; });
    check("a quick yes is refused on a line of its own", /Not counted/.test(at.says) && !at.over && at.inside, at); const now = (await card.boundingBox()).height; check("and the card keeps its height", now === tall, { tall, now }); await shot("4-refused");
    await wait(2200); await card.getByRole("button", { name: "Allow once" }).click(); check("then it counts, and the chat finishes", await until(async () => (await chat()).state === "ended"), await chat());
    check("its branch stands in Repos under its own name", (await page.locator('[data-view="repos"] [data-row$="/remember-the-login-form"]').count()) === 1);
  });
  await step("commit", async () => {
    await page.locator(".w-pane .xterm-screen").first().click(); await page.keyboard.type("also add a test for it"); await button(/^1 file/).click(); await wait(500); await button("Ask the chat to commit").click(); await wait(900);
    const line = await run(() => [...window.notices.terms.values()].map((one) => { const b = one.buffer.active; return Array.from({ length: b.length }, (_, at) => b.getLine(at)?.translateToString(true) ?? "").join("\n"); }).join("\n"));
    check("typed words stay, and the window's begin a new line", /also add a test for it\n\s+Commit this/.test(line), line.slice(-300)); await shot("5-commit"); await page.keyboard.press("Enter");
    check("it commits", await until(async () => (await chat()).committed === true), await chat()); await wait(500);
  });
}
await step("dialogs", async () => {
  const me = await chat(), slug = which === "folder" ? "" : "remember-the-login-form", ws = await run(() => { const s = window.whole.get(); return s.ws[s.project]; });
  const project = { repo: "lantern", folder: "notes", many: "work" }[which];
  const ways = [[2, {}], [17, { name: project }], [16, { name: project }], [25, { chat: me.id, name: me.name }], [27, { chat: me.id, name: me.name }], [36, { chat: me.id, name: me.name }], [37, { chat: me.id, name: me.name }], [38, { chat: me.id, name: me.name }], [41, { chat: me.id, name: me.name }], [42, { chat: me.id, name: me.name }], [64, { name: ws }], [67, { name: ws }], [76, {}],
    ...(slug ? [[70, { name: slug }], [73, { name: slug }], [74, { name: slug }], [71, { name: slug }], [55, { name: slug }], [69, { name: project }]] : [[70, { chat: me.id }], [73, { chat: me.id }]]), [32, { id: "essay.md", name: "essay.md" }], [50, { id: "essay.md", name: "essay.md" }], [51, { id: "essay.md", name: "essay.md" }]];
  for (const [row, on] of ways) {
    await run(([one, of]) => window.ways.way.go(one, of), [row, on]); await wait(350);
    const box = page.locator('[role="dialog"], [role="alertdialog"]').first(), here = (await box.count()) > 0;
    const says = here ? await box.innerText() : await run(() => document.querySelector(".w-pane[data-front], .w-pane")?.innerText ?? "");
    const found = SAMPLE.exec(says); check(`row ${row} names nothing that is not here`, !found, `${found?.[0]}: ${says.replaceAll("\n", " / ")}`);
    if ([17, 70, 73].includes(row)) { console.log("    ", says.replaceAll("\n", " / ").slice(0, 420)); await shot(`8-row-${row}`); }
    await page.keyboard.press("Escape"); await wait(250);
  }
});
await step("come back", async () => {
  await run(() => window.whole.set({ way: "reopen" })); await wait(500);
  const says = await run(() => document.querySelector(".wi-step").innerText); check("the return lists the chats of this hour", !SAMPLE.test(says) && says.includes(words), says); await shot("9-return");
});
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
