// PROTOTYPE (#10909), throwaway: never merged. 160 M4 and M5: what a turn used, "4th time in this chat", and the menus that move work.
import { mkdirSync } from "node:fs";
import { open } from "./look.mjs";
mkdirSync("shots/look3", { recursive: true });
let bad = 0;
const check = (says, ok, more = "") => { if (!ok) bad += 1; console.log(ok ? "ok " : "BAD", says, ok ? "" : JSON.stringify(more)); };
const theme = process.argv[2] ?? "dark";
const { browser, page, errors } = await open({ query: `?waiting=0&theme=${theme}`, width: 1440, height: 900, scale: 2 });
page.setDefaultTimeout(8000);
const wait = (ms) => page.waitForTimeout(ms), run = (how, what) => page.evaluate(how, what), shot = (name) => page.screenshot({ path: `shots/look3/${name}-${theme}-1440.png` });
const step = async (name, act) => { try { await act(); } catch (error) { bad += 1; console.log("BAD", name, String(error).split("\n")[0]); await page.keyboard.press("Escape"); await wait(300); } };
const menu = () => page.locator('[role^="menuitem"]').allInnerTexts();
const pick = async (says) => { await page.locator('[role^="menuitem"]', { hasText: says }).first().click(); await wait(600); };
const front = () => run(() => { const id = document.querySelector(".w-pane[data-front]")?.dataset.pane ?? document.querySelector(".w-pane")?.dataset.pane; const chat = window.whole.get().chats[id]; return { id, name: chat?.name, who: chat?.who, at: chat?.at }; });
const branch = page.locator('[data-view="repos"] [data-row="storefront/search-shards"]');

await step("a branch", async () => {
  await branch.click({ button: "right" }); await wait(400);
  const rows = await menu();
  check("a right press on a branch opens its menu", ["Go to its chat", "Open in your editor", "Shell here", "Start a chat here…"].every((one) => rows.includes(one)) && rows.some((one) => /Discard|Remove/.test(one)), rows);
  check("no menu is longer than twelve lines", rows.length <= 12, rows.length);
  await shot("7-branch-menu"); await pick("Go to its chat");
  check("Go to its chat goes there", /search index/.test((await front()).name), await front());
  await branch.focus(); await page.keyboard.press("Shift+F10"); await wait(400);
  check("shift F10 opens the same menu", (await menu()).length === rows.length); await pick("Shell here");
  check("Shell here opens a shell of that branch", (await front()).id === "page:shell:search-shards", await front());
  await branch.click({ button: "right" }); await wait(400); await pick("Start a chat here…");
  check("Start a chat here starts from that branch", (await page.getByRole("dialog").getByRole("button", { name: /^New branch from search-shards, in storefront/ }).count()) === 1);
  await page.keyboard.press("Escape"); await wait(400);
  await branch.click({ button: "right" }); await wait(400); await pick("Merge…");
  check("Merge names the branch that was pressed", (await page.getByRole("dialog").or(page.getByRole("alertdialog")).first().innerText()).startsWith("Merge search-shards into main?"));
  await page.keyboard.press("Escape"); await wait(400);
  await branch.click({ button: "right" }); await wait(400); await pick("Open in your editor");
  check("Open in your editor is said", /open in your editor/.test(await run(() => document.body.innerText)));
});
await step("a repo and a file", async () => {
  await page.locator('[data-view="repos"] [data-row="storefront"]').click({ button: "right" }); await wait(400);
  check("a repo has its menu", (await menu()).includes("Shell here"), await menu()); await page.keyboard.press("Escape"); await wait(300);
  await page.keyboard.press("Meta+Shift+e"); await wait(600);
  await page.locator('[data-view="explorer"] [data-row="src/basket/keep.ts"]').click({ button: "right" }); await wait(400);
  check("a file has its menu, and its chat", await menu().then((rows) => ["Go to its chat", "Open in your editor"].every((one) => rows.includes(one))), await menu()); await page.keyboard.press("Escape"); await wait(300);
  await page.keyboard.press("Meta+Shift+c"); await wait(400);
});
await step("hand to", async () => {
  const row = page.locator('[data-view="chats"] [data-row="0:1"]'), first = await run(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')].find((one) => /Make the basket/.test(one.innerText)).dataset.row);
  await page.locator(`[data-view="chats"] [data-row="${first}"]`).click({ button: "right" }); await wait(400); await pick("Hand to…");
  const form = page.getByRole("dialog", { name: "Hand to another persona" });
  check("Hand to opens with a summary to read", /basket-survives-a-reload/.test(await form.getByRole("textbox", { name: "What it is told" }).inputValue())); await shot("8-hand");
  await form.getByRole("textbox", { name: "What it is told" }).fill("Finish the last test, and leave the rest."); await wait(1600); await page.keyboard.press("Meta+Enter"); await wait(900);
  const now = await front(), was = await run((id) => window.whole.get().chats[id].who, first);
  check("a chat of the other persona goes on, on the same branch", now.id !== first && now.who !== was && now.at?.from === "basket-survives-a-reload" && now.at?.own === false, { now, was, row: await row.count() }); await shot("9-handed");
});
await step("what a turn used", async () => {
  await page.getByRole("button", { name: "Find a chat" }).click(); await wait(300); await page.getByRole("button", { name: "Working", exact: true }).click(); await wait(500);
  const lines = () => run(() => [...document.querySelectorAll('[data-view="chats"] [data-row]')].map((one) => one.querySelector(".calm-line-2")?.textContent ?? ""));
  const says = await lines(); check("each row at work says how long and how much", says.length > 5 && says.every((one) => /\d+ min, \d+k? tokens|Same step again|Thinking/.test(one)), says); await shot("10-working");
  await page.getByRole("button", { name: "Longest first" }).click(); await wait(500);
  const mins = (await lines()).map((one) => Number(/^(\d+) min/.exec(one)?.[1] ?? NaN)).filter((one) => !Number.isNaN(one));
  check("longest first, by choice", mins.every((one, at) => at === 0 || one <= mins[at - 1]), mins);
  check("a circle has a sign of its own", (await lines()).some((one) => /Same step again/.test(one))); await shot("11-longest"); await page.keyboard.press("Escape"); await wait(400);
});
await step("fourth time", async () => {
  await page.getByRole("button", { name: "Try", exact: true }).click(); await wait(300); await page.getByRole("button", { name: "The same command, a fourth time" }).click(); await wait(900);
  // It came while others are read, so it waits on one line until it is asked for.
  const more = page.locator('[data-view="asks"]').getByRole("button", { name: /show/i }).or(page.getByRole("button", { name: /^(1 new, )?show$/i })).first();
  if (await more.count()) { await more.click(); await wait(700); }
  check("the ask says 4th time in this chat", (await page.getByText("4th time in this chat").count()) >= 1); await shot("12-fourth");
});
await step("cmd K", async () => {
  await page.evaluate(() => window.whole.openChat?.("0:1")); await page.keyboard.press("Meta+k"); await wait(400);
  for (const word of ["editor", "hand", "discard", "shell here"]) { await page.keyboard.press("Meta+a"); await page.keyboard.type(word); await wait(300); const found = await page.locator('.w-palette [role="option"]').allInnerTexts(); check(`cmd K finds "${word}"`, found.length > 0 && new RegExp(word, "i").test(found.join(" ")), found.slice(0, 4)); }
  await page.keyboard.press("Escape");
});
check("no error", errors.length === 0, errors); console.log(bad ? `FAIL ${bad}` : "PASS"); await browser.close();
